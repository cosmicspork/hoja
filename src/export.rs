//! `hoja export --data <dir> --out <dir>`: the copy of hoja's data a Tracon
//! node sends to the channel's other nodes when the plugin's data is
//! replicated (`replica = "snapshot"`, Tracon 0.69).
//!
//! The copy is a workspace of its own, so a node serves it with `--data`
//! alone: read-only on the nodes that hold a read copy, and as its own data
//! on a node the data moves to. It holds:
//!
//! - `hoja.sqlite3`, a consistent copy of the database taken with
//!   `VACUUM INTO` (safe while `serve` runs), migrated to this build's
//!   schema and left as one file with no `-wal` or `-shm` beside it. The
//!   accepted types and templates are in it, so it is the source of truth.
//! - `hoja.toml`, `types/`, `templates/`, `samples/` and `fonts/` as they
//!   are on disk: the owner's name for file names, the files the Types page
//!   compares with what was accepted, template previews' sample data, and
//!   the fonts Typst renders with.
//!
//! It leaves out `out/` (rendered exports, which a build makes again),
//! `plugin.toml` (the node's own settings: a workspace path, the Typst
//! binary and `agent_listen` belong to the machine, not the data), SQLite's
//! sidecar files, and anything else in the workspace, such as a `.git`.
//! Entries whose names start with `.` and symbolic links are skipped.
//!
//! The data copied is the effective workspace: `plugin.toml`'s `workspace`
//! when it names one, else the data directory itself.

use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::config::Workspace;
use crate::plugin::{CONTRACT, PluginConfig};
use crate::store::Store;

/// The most the node sends of one export, packed.
pub const MAX_EXPORT_BYTES: u64 = 64 << 20;

/// The workspace's files the copy carries, besides the database.
pub const FILES: &[&str] = &["hoja.toml"];
/// The workspace's directories the copy carries.
pub const DIRS: &[&str] = &["types", "templates", "samples", "fonts"];

/// What an export wrote.
#[derive(Debug)]
pub struct Exported {
    /// The data schema version: the copied database's `user_version`.
    pub schema: i64,
    /// The bytes written, before the node packs them.
    pub bytes: u64,
}

/// Copy the data behind `data` (its effective workspace) into `out`, which
/// must be empty or missing.
pub fn export(data: &Path, out: &Path) -> Result<Exported> {
    if let Some(contract) = std::env::var("TRACON_CONTRACT")
        .ok()
        .filter(|c| c != CONTRACT)
    {
        bail!("TRACON_CONTRACT is {contract}; this build serves contract {CONTRACT}");
    }
    std::fs::create_dir_all(out).with_context(|| format!("creating {}", out.display()))?;
    if std::fs::read_dir(out)?.next().is_some() {
        bail!(
            "{} is not empty; export writes into an empty directory",
            out.display()
        );
    }
    let config = PluginConfig::load(data)?;
    let workspace = Workspace::open(&config.workspace(data))?;
    let root = &workspace.root;
    let schema = Store::export(&workspace.database(), &out.join("hoja.sqlite3"))?;
    let mut bytes = std::fs::metadata(out.join("hoja.sqlite3"))?.len();
    for name in FILES {
        let from = root.join(name);
        if std::fs::symlink_metadata(&from).is_ok_and(|m| m.is_file()) {
            bytes +=
                std::fs::copy(&from, out.join(name)).with_context(|| format!("copying {name}"))?;
        }
    }
    for name in DIRS {
        let from = root.join(name);
        if std::fs::symlink_metadata(&from).is_ok_and(|m| m.is_dir()) {
            bytes += copy_tree(&from, &out.join(name), name)?;
        }
    }
    if bytes > MAX_EXPORT_BYTES {
        bail!(
            "the copy of hoja's data is {} MiB, more than the {} MiB a Tracon node sends; \
             fonts/ and templates/ are the usual cause",
            bytes >> 20,
            MAX_EXPORT_BYTES >> 20
        );
    }
    Ok(Exported { schema, bytes })
}

/// Copy the regular files and directories under `from` into `to`, skipping
/// dot entries and links. Returns the bytes copied.
fn copy_tree(from: &Path, to: &Path, shown: &str) -> Result<u64> {
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    let mut bytes = 0;
    for entry in std::fs::read_dir(from).with_context(|| format!("reading {shown}/"))? {
        let entry = entry?;
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        if name_text.starts_with('.') {
            continue;
        }
        let shown = format!("{shown}/{name_text}");
        let kind = entry.file_type()?;
        if kind.is_dir() {
            bytes += copy_tree(&entry.path(), &to.join(&name), &shown)?;
        } else if kind.is_file() {
            bytes += std::fs::copy(entry.path(), to.join(&name))
                .with_context(|| format!("copying {shown}"))?;
        } else {
            eprintln!("hoja: export skips {shown}, which is not a regular file or directory");
        }
    }
    Ok(bytes)
}
