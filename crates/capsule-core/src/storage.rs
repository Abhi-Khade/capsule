//! Local artifact storage and rebuildable SQLite metadata index (`capsule.db`).
//!
//! Filesystem artifacts under `executions/<uuid>/` are ALWAYS the single
//! source of truth. If `capsule.db` is missing or corrupted, `rebuild_from_disk`
//! reconstructs it purely from valid `manifest.json` files.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::artifact::{
    ArtifactState, LoadedArtifact, Manifest, create_private_dir, load_artifact,
};
use crate::execution::{ExecutionId, ExecutionOutcome};
use crate::paths::{MANIFEST_FILENAME, XdgPaths};

/// Lightweight index row returned by `capsule list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    pub id: String,
    pub started_at: String,
    pub duration_ns: u64,
    pub outcome_kind: String,
    pub exit_code: Option<i32>,
    pub command_display: String,
    pub cwd: String,
    pub label: Option<String>,
    pub tags: BTreeMap<String, String>,
    pub artifact_state: String,
    pub stdout_bytes: u64,
    pub stderr_bytes: u64,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
    pub manifest_path: String,
}

/// Optional filters passed to `capsule list`.
#[derive(Debug, Clone, Default)]
pub struct ListFilter {
    pub status: Option<String>,
    pub command_contains: Option<String>,
    pub label: Option<String>,
    pub tag: Option<(String, String)>,
    pub since: Option<DateTime<Utc>>,
    pub limit: Option<usize>,
}

/// Local SQLite index backed by `$XDG_DATA_HOME/capsule/capsule.db`.
pub struct ExecutionIndex {
    conn: Connection,
    db_path: PathBuf,
}

impl ExecutionIndex {
    /// Opens (or creates) `capsule.db` with `0600` permissions and ensures schema exists.
    pub fn open(paths: &XdgPaths) -> io::Result<Self> {
        create_private_dir(&paths.data_dir)?;
        let db_path = paths.database_file();
        let conn = Connection::open(&db_path).map_err(sqlite_err)?;
        let _ = fs::set_permissions(&db_path, fs::Permissions::from_mode(0o600));
        let index = Self { conn, db_path };
        index.init_schema()?;
        Ok(index)
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    fn init_schema(&self) -> io::Result<()> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS executions (
                    id TEXT PRIMARY KEY,
                    started_at TEXT NOT NULL,
                    duration_ns INTEGER NOT NULL,
                    outcome_kind TEXT NOT NULL,
                    exit_code INTEGER,
                    command_display TEXT NOT NULL,
                    cwd TEXT NOT NULL,
                    label TEXT,
                    tags_json TEXT NOT NULL,
                    artifact_state TEXT NOT NULL,
                    stdout_bytes INTEGER NOT NULL,
                    stderr_bytes INTEGER NOT NULL,
                    stdout_truncated INTEGER NOT NULL,
                    stderr_truncated INTEGER NOT NULL,
                    manifest_path TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_executions_started_at
                    ON executions(started_at DESC);",
            )
            .map_err(sqlite_err)
    }

    /// Inserts or updates an execution row from a committed manifest.
    pub fn upsert_manifest(&self, manifest: &Manifest, execution_dir: &Path) -> io::Result<()> {
        let (outcome_kind, exit_code) = match &manifest.outcome {
            ExecutionOutcome::Exited { code } => ("exited", Some(*code)),
            ExecutionOutcome::Signaled { .. } => ("signaled", None),
            ExecutionOutcome::TimedOut { .. } => ("timed_out", None),
            ExecutionOutcome::Interrupted { .. } => ("interrupted", None),
            ExecutionOutcome::LaunchFailed { .. } => ("launch_failed", None),
            ExecutionOutcome::SupervisorFailed { .. } => ("supervisor_failed", None),
        };
        let mut cmd_parts = vec![manifest.command.executable_requested.display_lossy()];
        for arg in &manifest.command.argv {
            cmd_parts.push(arg.display_lossy());
        }
        let command_display = cmd_parts.join(" ");
        let cwd = manifest.command.working_directory.display_lossy();
        let tags_json = serde_json::to_string(&manifest.tags).map_err(io::Error::other)?;
        let state = state_str(manifest.artifact.state);
        let manifest_path = execution_dir.join(MANIFEST_FILENAME);

        self.conn
            .execute(
                "INSERT OR REPLACE INTO executions (
                    id, started_at, duration_ns, outcome_kind, exit_code,
                    command_display, cwd, label, tags_json, artifact_state,
                    stdout_bytes, stderr_bytes, stdout_truncated, stderr_truncated,
                    manifest_path
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    manifest.execution_id.to_string(),
                    manifest.timing.started_at.to_rfc3339(),
                    manifest.timing.duration_ns as i64,
                    outcome_kind,
                    exit_code,
                    command_display,
                    cwd,
                    manifest.label,
                    tags_json,
                    state,
                    manifest.output.stdout.stored_bytes as i64,
                    manifest.output.stderr.stored_bytes as i64,
                    manifest.output.stdout.truncated as i64,
                    manifest.output.stderr.truncated as i64,
                    manifest_path.to_string_lossy().into_owned(),
                ],
            )
            .map_err(sqlite_err)?;
        Ok(())
    }

    /// Queries executions ordered newest-first.
    pub fn query(&self, filter: &ListFilter) -> io::Result<Vec<IndexEntry>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, started_at, duration_ns, outcome_kind, exit_code,
                        command_display, cwd, label, tags_json, artifact_state,
                        stdout_bytes, stderr_bytes, stdout_truncated, stderr_truncated,
                        manifest_path
                 FROM executions
                 ORDER BY started_at DESC",
            )
            .map_err(sqlite_err)?;

        let rows = stmt
            .query_map([], |row| {
                let tags_raw: String = row.get(8)?;
                let tags: BTreeMap<String, String> =
                    serde_json::from_str(&tags_raw).unwrap_or_default();
                Ok(IndexEntry {
                    id: row.get(0)?,
                    started_at: row.get(1)?,
                    duration_ns: row.get::<_, i64>(2)?.max(0) as u64,
                    outcome_kind: row.get(3)?,
                    exit_code: row.get(4)?,
                    command_display: row.get(5)?,
                    cwd: row.get(6)?,
                    label: row.get(7)?,
                    tags,
                    artifact_state: row.get(9)?,
                    stdout_bytes: row.get::<_, i64>(10)?.max(0) as u64,
                    stderr_bytes: row.get::<_, i64>(11)?.max(0) as u64,
                    stdout_truncated: row.get::<_, i64>(12)? != 0,
                    stderr_truncated: row.get::<_, i64>(13)? != 0,
                    manifest_path: row.get(14)?,
                })
            })
            .map_err(sqlite_err)?;

        let mut results = Vec::new();
        for item in rows {
            let entry = item.map_err(sqlite_err)?;
            if !matches_filter(&entry, filter) {
                continue;
            }
            results.push(entry);
            if let Some(limit) = filter.limit
                && results.len() >= limit
            {
                break;
            }
        }
        Ok(results)
    }

    /// Returns the most recent committed execution ID, if any.
    pub fn latest_id(&self) -> io::Result<Option<ExecutionId>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM executions ORDER BY started_at DESC LIMIT 1")
            .map_err(sqlite_err)?;
        let mut rows = stmt.query([]).map_err(sqlite_err)?;
        if let Some(row) = rows.next().map_err(sqlite_err)? {
            let id_str: String = row.get(0).map_err(sqlite_err)?;
            let id = id_str
                .parse::<ExecutionId>()
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
            Ok(Some(id))
        } else {
            Ok(None)
        }
    }

    /// Deletes an execution row from the index (used by `prune`).
    pub fn delete_id(&self, id: &str) -> io::Result<()> {
        self.conn
            .execute("DELETE FROM executions WHERE id = ?1", params![id])
            .map_err(sqlite_err)?;
        Ok(())
    }

    /// Rebuilds the entire SQLite index from committed manifests under `executions_dir`.
    pub fn rebuild_from_disk(&mut self, executions_dir: &Path) -> io::Result<(usize, usize)> {
        let tx = self.conn.transaction().map_err(sqlite_err)?;
        tx.execute("DELETE FROM executions", [])
            .map_err(sqlite_err)?;
        tx.commit().map_err(sqlite_err)?;

        let mut indexed = 0usize;
        let mut skipped = 0usize;
        if !executions_dir.exists() {
            return Ok((0, 0));
        }

        for entry in fs::read_dir(executions_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if XdgPaths::is_staging_dir_name(&name) {
                continue;
            }
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let manifest_path = dir.join(MANIFEST_FILENAME);
            if !manifest_path.is_file() {
                skipped += 1;
                continue;
            }
            match fs::read_to_string(&manifest_path)
                .ok()
                .and_then(|s| serde_json::from_str::<Manifest>(&s).ok())
            {
                Some(manifest) => {
                    self.upsert_manifest(&manifest, &dir)?;
                    indexed += 1;
                }
                None => skipped += 1,
            }
        }
        Ok((indexed, skipped))
    }

    /// Runs SQLite `PRAGMA integrity_check`.
    pub fn integrity_check(&self) -> io::Result<bool> {
        let result: String = self
            .conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .map_err(sqlite_err)?;
        Ok(result.eq_ignore_ascii_case("ok"))
    }
}

/// Resolves either `latest`, a full execution UUID, or a direct artifact directory path.
pub fn resolve_artifact_ref(paths: &XdgPaths, reference: &str) -> io::Result<LoadedArtifact> {
    let as_path = Path::new(reference);
    if as_path.is_dir() && as_path.join(MANIFEST_FILENAME).is_file() {
        return load_artifact(as_path);
    }

    if reference == "latest" {
        if let Ok(index) = ExecutionIndex::open(paths)
            && let Ok(Some(id)) = index.latest_id()
        {
            return load_artifact(&paths.execution_dir(id));
        }
        // Fallback directly to filesystem if DB is missing or empty.
        let id = latest_id_from_disk(&paths.executions_dir())?
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no executions found"))?;
        return load_artifact(&paths.execution_dir(id));
    }

    // Exact UUID match.
    if let Ok(id) = reference.parse::<ExecutionId>() {
        let dir = paths.execution_dir(id);
        if dir.is_dir() {
            return load_artifact(&dir);
        }
    }

    // Unique prefix match (convenient for short IDs like `capsule diff abc1 def2`).
    let exec_dir = paths.executions_dir();
    if exec_dir.is_dir() {
        let mut matches = Vec::new();
        for entry in fs::read_dir(&exec_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !XdgPaths::is_staging_dir_name(&name) && name.starts_with(reference) {
                matches.push(entry.path());
            }
        }
        if matches.len() == 1 {
            return load_artifact(&matches[0]);
        }
        if matches.len() > 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("ambiguous execution id prefix '{reference}' matches {} runs", matches.len()),
            ));
        }
    }

    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("execution not found: {reference}"),
    ))
}

fn latest_id_from_disk(executions_dir: &Path) -> io::Result<Option<ExecutionId>> {
    if !executions_dir.exists() {
        return Ok(None);
    }
    let mut best: Option<(DateTime<Utc>, ExecutionId)> = None;
    for entry in fs::read_dir(executions_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if XdgPaths::is_staging_dir_name(&name) {
            continue;
        }
        let manifest_path = entry.path().join(MANIFEST_FILENAME);
        if let Ok(raw) = fs::read_to_string(&manifest_path)
            && let Ok(m) = serde_json::from_str::<Manifest>(&raw)
        {
            match best {
                Some((ts, _)) if m.timing.started_at <= ts => {}
                _ => best = Some((m.timing.started_at, m.execution_id)),
            }
        }
    }
    Ok(best.map(|(_, id)| id))
}

fn matches_filter(entry: &IndexEntry, filter: &ListFilter) -> bool {
    if let Some(ref status) = filter.status {
        let want = status.to_ascii_lowercase();
        let ok = entry.outcome_kind == want
            || (want == "ok" && entry.outcome_kind == "exited" && entry.exit_code == Some(0))
            || (want == "failed"
                && (entry.outcome_kind != "exited" || entry.exit_code != Some(0)));
        if !ok {
            return false;
        }
    }
    if let Some(ref needle) = filter.command_contains
        && !entry
            .command_display
            .to_ascii_lowercase()
            .contains(&needle.to_ascii_lowercase())
    {
        return false;
    }
    if let Some(ref label) = filter.label
        && entry.label.as_deref() != Some(label.as_str())
    {
        return false;
    }
    if let Some((ref k, ref v)) = filter.tag
        && entry.tags.get(k).map(String::as_str) != Some(v.as_str())
    {
        return false;
    }
    if let Some(since) = filter.since
        && let Ok(ts) = DateTime::parse_from_rfc3339(&entry.started_at)
        && ts.with_timezone(&Utc) < since
    {
        return false;
    }
    true
}

fn state_str(state: ArtifactState) -> &'static str {
    match state {
        ArtifactState::Complete => "complete",
        ArtifactState::Partial => "partial",
        ArtifactState::Failed => "failed",
        ArtifactState::Incomplete => "incomplete",
    }
}

fn sqlite_err(e: rusqlite::Error) -> io::Error {
    io::Error::other(format!("sqlite error: {e}"))
}
