//! `tracon-plugin.toml` against the contract and this build.

const MANIFEST: &str = include_str!("../tracon-plugin.toml");

#[test]
fn the_manifest_matches_the_crate_and_the_contract() {
    let manifest: toml::Table = toml::from_str(MANIFEST).unwrap();
    let mut keys: Vec<&str> = manifest.keys().map(String::as_str).collect();
    keys.sort();
    // A key written after `[ui]` or a `[[tool]]` would land inside it, and
    // the node refuses unknown keys, so the set is exact.
    assert_eq!(
        keys,
        [
            "contract",
            "data_schema",
            "exec",
            "export",
            "name",
            "node_methods",
            "replica",
            "tool",
            "ui",
            "version"
        ]
    );
    assert_eq!(manifest["name"].as_str(), Some(hoja::contract::PLUGIN));
    assert_eq!(
        manifest["version"].as_str(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(manifest["contract"].as_integer(), Some(1));
    assert_eq!(
        manifest["exec"],
        toml::Value::Array(vec!["bin/hoja".into(), "serve".into()])
    );
    // The methods hoja calls the node back with, and no others: the node
    // answers only these, and an update's card shows any change to them.
    let methods: Vec<&str> = manifest["node_methods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap())
        .collect();
    assert_eq!(methods, hoja::node_cards::NODE_METHODS);
    // Replicated data: one owner per channel, read copies elsewhere. The
    // export command is the binary's own, and the schema it declares is the
    // one `hoja export` prints, so a migration bumps both.
    assert_eq!(manifest["replica"].as_str(), Some("snapshot"));
    assert_eq!(
        manifest["export"],
        toml::Value::Array(vec!["bin/hoja".into(), "export".into()])
    );
    assert_eq!(
        manifest["data_schema"].as_integer(),
        Some(hoja::store::SCHEMA)
    );
    let ui = manifest["ui"].as_table().unwrap();
    let mut ui_keys: Vec<&str> = ui.keys().map(String::as_str).collect();
    ui_keys.sort();
    assert_eq!(ui_keys, ["entry", "icon", "title"]);
    assert_eq!(ui["entry"].as_str(), Some("ui/index.html"));
    assert_eq!(ui["title"].as_str(), Some("hoja"));
    // The archive ships spa/dist as ui/, and Vite copies spa/public into
    // dist as is, so the navigation icon is spa/public's file of that name.
    assert_eq!(ui["icon"].as_str(), Some("ui/plugin-icon.svg"));
    let icon = concat!(env!("CARGO_MANIFEST_DIR"), "/spa/public/plugin-icon.svg");
    assert!(std::path::Path::new(icon).is_file(), "{icon}");
}

/// The node stops a start whose `tools/list` disagrees with the manifest, so
/// the manifest's `[[tool]]`s are exactly the tools, in order, with their
/// hints, and none is consequential: hoja's gates hold an agent's write as a
/// card where the person must decide it.
#[test]
fn the_manifest_tools_are_the_ones_serve_lists() {
    let manifest: toml::Table = toml::from_str(MANIFEST).unwrap();
    let declared: Vec<(String, String, String)> = manifest["tool"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            let t = t.as_table().unwrap();
            let mut keys: Vec<&str> = t.keys().map(String::as_str).collect();
            keys.sort();
            assert_eq!(
                keys,
                ["description", "hint", "input_schema", "name", "replica"],
                "{t:?}"
            );
            (
                t["name"].as_str().unwrap().to_string(),
                t["hint"].as_str().unwrap().to_string(),
                t["replica"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let listed: Vec<(String, String, String)> = hoja::ops::tools()
        .iter()
        .map(|t| {
            let read = t["annotations"]["readOnlyHint"] == true;
            let name = t["name"].as_str().unwrap();
            (
                name.to_string(),
                if read { "read" } else { "write" }.to_string(),
                hoja::ops::find(name).unwrap().replica.to_string(),
            )
        })
        .collect();
    assert_eq!(declared, listed);
}

/// Every tool says how a node holding only a read copy answers it, and the
/// node refuses a write answered from the copy. hoja refuses every write on
/// a read copy itself (`serve --read-only`), so a write declared "read"
/// would only ever fail.
#[test]
fn every_tool_says_how_a_read_copy_answers_it() {
    for op in hoja::ops::OPS {
        assert!(
            ["read", "queue", "owner"].contains(&op.replica),
            "{}: {}",
            op.name,
            op.replica
        );
        if op.writes {
            assert_ne!(op.replica, "read", "{} writes", op.name);
        }
    }
    let replica = |name: &str| hoja::ops::find(name).unwrap().replica;
    // The writes the agent acts on at once, and the cards decided on the
    // owner, go to the owner; a new record may wait for it.
    assert_eq!(replica("record_create"), "queue");
    for name in [
        "record_edit",
        "document_create",
        "document_edit",
        "document_select",
        "document_build",
        "card_status",
    ] {
        assert_eq!(replica(name), "owner", "{name}");
    }
}
