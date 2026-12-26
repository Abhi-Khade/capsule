//! Bounded before-and-after workspace mutation evidence (`workspace.json`).
//!
//! Honest attribution caveat: Capsule snapshots the working directory before
//! and after a command runs. Without syscall tracing, Capsule does NOT claim
//! which specific child process created, modified, or deleted a file.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::artifact::sha256_file;

/// Default directory/file names ignored during workspace snapshots.
pub const DEFAULT_WORKSPACE_IGNORES: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".venv",
    "__pycache__",
    ".cache",
    ".pytest_cache",
    ".mypy_cache",
];

/// Default maximum entries scanned per snapshot to bound overhead on huge trees.
pub const DEFAULT_MAX_WORKSPACE_ENTRIES: usize = 5_000;

/// Default maximum individual file size hashed with SHA-256 (16 MiB).
pub const DEFAULT_MAX_HASH_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// Metadata captured for one workspace entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceEntry {
    pub path: String,
    pub kind: String,
    pub size_bytes: u64,
    pub mode: u32,
    pub sha256: Option<String>,
    pub symlink_target: Option<String>,
}

/// Snapshot taken immediately before or after executing a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSnapshot {
    pub entries: BTreeMap<String, WorkspaceEntry>,
    pub truncated: bool,
    pub scan_errors: u64,
    pub ignored_names: Vec<String>,
}

/// Summary of workspace changes detected between pre- and post-execution snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceMutationSummary {
    pub root: String,
    pub created: Vec<WorkspaceEntry>,
    pub modified: Vec<WorkspaceModification>,
    pub deleted: Vec<WorkspaceEntry>,
    pub truncated: bool,
    pub scan_errors: u64,
    pub ignored_names: Vec<String>,
    pub attribution_note: String,
}

/// Details of one modified workspace entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceModification {
    pub path: String,
    pub before: WorkspaceEntry,
    pub after: WorkspaceEntry,
}

impl WorkspaceMutationSummary {
    /// Returns true if no created, modified, or deleted entries were detected.
    pub fn is_clean(&self) -> bool {
        self.created.is_empty() && self.modified.is_empty() && self.deleted.is_empty()
    }

    /// Total number of changed entries.
    pub fn change_count(&self) -> usize {
        self.created.len() + self.modified.len() + self.deleted.len()
    }
}

/// Takes a bounded snapshot of `root`, skipping ignored directory names and
/// avoiding symlink traversal outside the workspace.
pub fn snapshot_workspace(
    root: &Path,
    extra_ignores: &[String],
    max_entries: usize,
) -> WorkspaceSnapshot {
    let mut ignored: BTreeSet<String> = DEFAULT_WORKSPACE_IGNORES
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    for item in extra_ignores {
        ignored.insert(item.clone());
    }
    let ignored_names: Vec<String> = ignored.iter().cloned().collect();

    let mut entries = BTreeMap::new();
    let mut truncated = false;
    let mut scan_errors = 0u64;

    walk_dir(
        root,
        root,
        &ignored,
        max_entries,
        &mut entries,
        &mut truncated,
        &mut scan_errors,
    );

    WorkspaceSnapshot {
        entries,
        truncated,
        scan_errors,
        ignored_names,
    }
}

/// Compares pre- and post-execution workspace snapshots into a structured report.
pub fn diff_snapshots(
    root: &Path,
    before: &WorkspaceSnapshot,
    after: &WorkspaceSnapshot,
) -> WorkspaceMutationSummary {
    let mut created = Vec::new();
    let mut modified = Vec::new();
    let mut deleted = Vec::new();

    for (path, after_entry) in &after.entries {
        match before.entries.get(path) {
            None => created.push(after_entry.clone()),
            Some(before_entry) if before_entry != after_entry => {
                modified.push(WorkspaceModification {
                    path: path.clone(),
                    before: before_entry.clone(),
                    after: after_entry.clone(),
                });
            }
            Some(_) => {}
        }
    }

    for (path, before_entry) in &before.entries {
        if !after.entries.contains_key(path) {
            deleted.push(before_entry.clone());
        }
    }

    WorkspaceMutationSummary {
        root: root.to_string_lossy().into_owned(),
        created,
        modified,
        deleted,
        truncated: before.truncated || after.truncated,
        scan_errors: before.scan_errors + after.scan_errors,
        ignored_names: before.ignored_names.clone(),
        attribution_note:
            "Observed before/after workspace state; Capsule does not attribute which child process caused a change without syscall tracing."
                .to_owned(),
    }
}

fn walk_dir(
    root: &Path,
    dir: &Path,
    ignored: &BTreeSet<String>,
    max_entries: usize,
    entries: &mut BTreeMap<String, WorkspaceEntry>,
    truncated: &mut bool,
    scan_errors: &mut u64,
) {
    if entries.len() >= max_entries {
        *truncated = true;
        return;
    }

    let read = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => {
            *scan_errors += 1;
            return;
        }
    };

    for item in read {
        if entries.len() >= max_entries {
            *truncated = true;
            return;
        }
        let entry = match item {
            Ok(e) => e,
            Err(_) => {
                *scan_errors += 1;
                continue;
            }
        };
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if ignored.contains(&file_name) {
            continue;
        }

        let path = entry.path();
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => {
                *scan_errors += 1;
                continue;
            }
        };

        let rel = match path.strip_prefix(root) {
            Ok(r) => r.to_string_lossy().into_owned(),
            Err(_) => continue,
        };

        let mode = meta.permissions().mode() & 0o7777;
        let ft = meta.file_type();

        if ft.is_symlink() {
            let target = fs::read_link(&path)
                .ok()
                .map(|p| p.to_string_lossy().into_owned());
            entries.insert(
                rel.clone(),
                WorkspaceEntry {
                    path: rel,
                    kind: "symlink".to_owned(),
                    size_bytes: meta.len(),
                    mode,
                    sha256: None,
                    symlink_target: target,
                },
            );
        } else if ft.is_dir() {
            walk_dir(root, &path, ignored, max_entries, entries, truncated, scan_errors);
        } else if ft.is_file() {
            let sha256 = if meta.len() <= DEFAULT_MAX_HASH_FILE_BYTES {
                sha256_file(&path).ok().map(|(h, _)| h)
            } else {
                None
            };
            entries.insert(
                rel.clone(),
                WorkspaceEntry {
                    path: rel,
                    kind: "file".to_owned(),
                    size_bytes: meta.len(),
                    mode,
                    sha256,
                    symlink_target: None,
                },
            );
        }
    }
}

/// Loads `workspace.json` from an artifact directory if present.
pub fn load_workspace_summary(dir: &Path, rel: &str) -> io::Result<Option<WorkspaceMutationSummary>> {
    let path = dir.join(rel);
    if !path.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)?;
    let parsed: WorkspaceMutationSummary = serde_json::from_str(&raw)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("invalid {rel}: {e}")))?;
    Ok(Some(parsed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_created_modified_deleted_and_ignores_target() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("keep.txt"), b"same").unwrap();
        fs::write(dir.path().join("mod.txt"), b"old").unwrap();
        fs::write(dir.path().join("del.txt"), b"gone").unwrap();
        fs::create_dir_all(dir.path().join("target")).unwrap();
        fs::write(dir.path().join("target/ignored.bin"), b"skip").unwrap();

        let before = snapshot_workspace(dir.path(), &[], 1000);

        fs::write(dir.path().join("mod.txt"), b"new-content").unwrap();
        fs::remove_file(dir.path().join("del.txt")).unwrap();
        fs::write(dir.path().join("added.txt"), b"hello").unwrap();
        fs::write(dir.path().join("target/ignored2.bin"), b"skip").unwrap();

        let after = snapshot_workspace(dir.path(), &[], 1000);
        let diff = diff_snapshots(dir.path(), &before, &after);

        assert_eq!(diff.created.len(), 1);
        assert_eq!(diff.created[0].path, "added.txt");
        assert_eq!(diff.modified.len(), 1);
        assert_eq!(diff.modified[0].path, "mod.txt");
        assert_eq!(diff.deleted.len(), 1);
        assert_eq!(diff.deleted[0].path, "del.txt");
        assert!(!diff.truncated);
    }
}
