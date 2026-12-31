//! A workspace made by `hoja export` is served and written like the one it
//! was copied from. The original stands in for the data directory hoja had as
//! a Tracon plugin, the way that data leaves Tracon: it holds the node's
//! `plugin.toml`, and a card that was raised in Tracon's queue.

use std::path::Path;
use std::process::Stdio;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

const BIN: &str = env!("CARGO_BIN_EXE_hoja");

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

struct Server {
    _child: Child,
    origin: String,
    http: reqwest::Client,
}

impl Server {
    async fn start(workspace: &Path) -> Self {
        let mut child = Command::new(BIN)
            .args(["serve", "--port", "0", "--workspace"])
            .arg(workspace)
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let said = lines.next_line().await.unwrap().unwrap();
        let port = said
            .split("localhost:")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .unwrap_or_else(|| panic!("no port in {said:?}"));
        Self {
            _child: child,
            origin: format!("http://127.0.0.1:{port}"),
            http: reqwest::Client::new(),
        }
    }

    async fn send(&self, agent: bool, method: &str, path: &str, body: Value) -> Value {
        let mut request = self
            .http
            .request(method.parse().unwrap(), format!("{}{path}", self.origin));
        request = if agent {
            request.header("x-hoja-agent", "claude")
        } else {
            request.header("origin", &self.origin)
        };
        if method != "GET" {
            request = request
                .header("content-type", "application/json")
                .body(body.to_string());
        }
        let response = request.send().await.unwrap();
        let status = response.status();
        let text = response.text().await.unwrap();
        assert!(status.is_success(), "{method} {path}: {status} {text}");
        serde_json::from_str(&text).unwrap()
    }

    async fn person(&self, method: &str, path: &str, body: Value) -> Value {
        self.send(false, method, path, body).await
    }

    async fn agent(&self, method: &str, path: &str, body: Value) -> Value {
        self.send(true, method, &format!("/api/agent{path}"), body)
            .await
    }
}

#[tokio::test]
async fn an_exported_workspace_serves_writable_with_its_history_types_and_cards() {
    let original = tempfile::tempdir().unwrap();
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/project"),
        original.path(),
    );
    std::fs::write(original.path().join("plugin.toml"), "").unwrap();
    let from = Server::start(original.path()).await;
    let state = from.person("GET", "/api/state", Value::Null).await;
    for name in ["status-report", "raid"] {
        let types = state["types"].as_array().unwrap();
        let hash = &types.iter().find(|t| t["name"] == name).unwrap()["file_hash"];
        from.person(
            "POST",
            &format!("/api/types/{name}/accept"),
            json!({"hash": hash}),
        )
        .await;
    }
    let item = json!({"type": "status-report", "kind": "item",
                      "fields": {"text": "Shipped", "status": "done", "refs": ["!1"]}});
    let item = from.agent("POST", "/records", item).await["result"].clone();
    let id = item["id"].as_str().unwrap();
    let edit = json!({"version": item["version"], "fields": {"text": "Shipped it"}});
    from.agent("POST", &format!("/records/{id}"), edit).await;
    let risk = json!({"type": "raid", "kind": "risk", "fields": {"title": "Vendor slips"}});
    let card = from.agent("POST", "/records", risk).await;
    assert_eq!(card["state"], "awaiting_person");
    let card = card["approval_id"].as_str().unwrap();
    rusqlite::Connection::open(original.path().join("hoja.sqlite3"))
        .unwrap()
        .execute(
            "INSERT INTO node_cards(card_id, approval_id, raised_at) VALUES (?1, 'n1', '')",
            [card],
        )
        .unwrap();
    std::fs::create_dir(original.path().join("out")).unwrap();

    // Taken while the original is served, with the flag Tracon's own runs used.
    let parent = tempfile::tempdir().unwrap();
    let copy = parent.path().join("hoja");
    let output = Command::new(BIN)
        .arg("export")
        .arg("--data")
        .arg(original.path())
        .arg("--out")
        .arg(&copy)
        .output()
        .await
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let mut names: Vec<String> = std::fs::read_dir(&copy)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["hoja.sqlite3", "hoja.toml", "samples", "templates", "types"]
    );

    let to = Server::start(&copy).await;
    let record = format!("/api/records/{id}");
    for path in ["/api/records", record.as_str(), "/api/approvals"] {
        assert_eq!(
            to.person("GET", path, Value::Null).await,
            from.person("GET", path, Value::Null).await,
            "{path}"
        );
    }
    let accepted = to.agent("GET", "/types", Value::Null).await;
    assert_eq!(accepted, from.agent("GET", "/types", Value::Null).await);

    // The card is decided in hoja's page, and new work lands.
    to.person(
        "POST",
        &format!("/api/approvals/{card}/decide"),
        json!({"decision": "accept"}),
    )
    .await;
    let risks = to
        .agent("GET", "/records?type=raid&kind=risk", Value::Null)
        .await;
    assert!(risks.to_string().contains("Vendor slips"), "{risks}");
    let edit = json!({"version": 2, "fields": {"text": "Shipped it all"}});
    let edited = to.agent("POST", &format!("/records/{id}"), edit).await;
    assert_eq!(edited["state"], "applied", "{edited}");
}

/// With no workspace named, `export` copies the one in the user's data
/// directory.
#[test]
fn export_defaults_to_the_data_directory() {
    let home = tempfile::tempdir().unwrap();
    let data = if cfg!(target_os = "macos") {
        home.path().join("Library/Application Support")
    } else {
        home.path().join("data")
    };
    let workspace = data.join("hoja");
    copy_tree(Path::new("examples/project"), &workspace);
    hoja::store::Store::init(&workspace.join("hoja.sqlite3")).unwrap();
    let out = home.path().join("copy");

    let status = std::process::Command::new(BIN)
        .args(["export", "--out"])
        .arg(&out)
        .env_remove("HOJA_WORKSPACE")
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", &data)
        .status()
        .unwrap();

    assert!(status.success());
    assert!(out.join("hoja.sqlite3").exists());
    assert!(out.join("types").is_dir());
}

/// With no workspace named, `serve` makes and opens the one in the user's
/// data directory.
#[tokio::test]
async fn serve_makes_the_default_workspace() {
    let home = tempfile::tempdir().unwrap();
    let data = if cfg!(target_os = "macos") {
        home.path().join("Library/Application Support")
    } else {
        home.path().join("data")
    };
    let mut child = Command::new(BIN)
        .args(["serve", "--port", "0"])
        .env_remove("HOJA_WORKSPACE")
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", &data)
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let said = lines.next_line().await.unwrap().unwrap();

    assert!(said.contains("localhost:"), "{said}");
    assert!(data.join("hoja/hoja.sqlite3").exists());
}
