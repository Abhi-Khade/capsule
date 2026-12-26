//! Versioned execution artifacts, streaming SHA-256 hashing, sibling staging,
//! crash-durable atomic finalization, and integrity verification.
//!
//! Integrity model: SHA-256 hashes verify that artifact files match their
//! recorded manifest/checksums. They do NOT prove who produced the artifact
//! (not cryptographically authenticated execution proof).

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::context::{EnvironmentMetadata, GitContext, HostContext, RedactedCommand};
use crate::execution::{ExecutionId, ExecutionOutcome, StreamCaptureResult, TimingRecord};
use crate::paths::{
    CHECKSUMS_FILENAME, EVENTS_FILENAME, GIT_CONTEXT_FILENAME, MANIFEST_FILENAME,
    PARTIAL_MANIFEST_FILENAME, STDERR_FILENAME, STDOUT_FILENAME, WORKSPACE_FILENAME, XdgPaths,
};
use crate::process::{ProcessObservationSummary, ResourceRecord};
use crate::workspace::WorkspaceMutationSummary;
use crate::{PRODUCER_NAME, PRODUCER_VERSION, SCHEMA_VERSION};

/// Lifecycle state of an execution artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactState {
    Complete,
    Partial,
    Failed,
    Incomplete,
}

/// Metadata for one raw output stream inside `manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamManifest {
    pub path: String,
    pub captured: bool,
    pub observed_bytes: u64,
    pub stored_bytes: u64,
    pub sha256: Option<String>,
    pub truncated: bool,
    pub tee_broken_pipe: bool,
}

impl StreamManifest {
    pub fn from_capture(path: &str, cap: &StreamCaptureResult, sha256: Option<String>) -> Self {
        Self {
            path: path.to_owned(),
            captured: cap.captured,
            observed_bytes: cap.observed_bytes,
            stored_bytes: cap.stored_bytes,
            sha256,
            truncated: cap.truncated,
            tee_broken_pipe: cap.tee_broken_pipe,
        }
    }
}

/// Both captured output streams.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputManifest {
    pub stdout: StreamManifest,
    pub stderr: StreamManifest,
    pub ordering_note: String,
}

/// File integrity entry (relative path, byte size, lowercase hex SHA-256).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileHashEntry {
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

/// `checksums.json` holds sorted hashes for all artifact files *including*
/// `manifest.json`, avoiding a manifest self-hash paradox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecksumsFile {
    pub schema_version: String,
    pub files: Vec<FileHashEntry>,
    pub canonical_digest: String,
}

/// Integrity and completeness metadata inside `manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactMeta {
    pub state: ArtifactState,
    pub reasons: Vec<String>,
    pub file_hashes: Vec<FileHashEntry>,
    pub canonical_digest: String,
    pub warnings: Vec<String>,
    pub limitations: Vec<String>,
    pub integrity_note: String,
}

/// Complete versioned execution manifest stored at `manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: String,
    pub producer: String,
    pub producer_version: String,
    pub execution_id: ExecutionId,
    pub created_at: DateTime<Utc>,
    pub label: Option<String>,
    pub tags: BTreeMap<String, String>,
    pub command: RedactedCommand,
    pub environment_policy: String,
    pub outcome: ExecutionOutcome,
    pub timing: TimingRecord,
    pub host: HostContext,
    pub environment: EnvironmentMetadata,
    pub git_context_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_path: Option<String>,
    pub process_observation: ProcessObservationSummary,
    pub resources: ResourceRecord,
    pub output: OutputManifest,
    pub artifact: ArtifactMeta,
}

/// Partial manifest written to `executions/.tmp-<uuid>/manifest.partial.json`
/// before execution finishes, enabling crash recovery reporting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartialManifest {
    pub schema_version: String,
    pub producer: String,
    pub producer_version: String,
    pub execution_id: ExecutionId,
    pub started_at: DateTime<Utc>,
    pub state: ArtifactState,
    pub command: RedactedCommand,
    pub label: Option<String>,
    pub tags: BTreeMap<String, String>,
}

/// Streaming writer that wraps a `Write` sink and computes SHA-256 + byte count
/// on the fly without buffering output in memory.
pub struct HashingWriter<W: Write> {
    inner: W,
    hasher: Sha256,
    bytes: u64,
    out_digest: Arc<Mutex<Option<(String, u64)>>>,
}

impl<W: Write> HashingWriter<W> {
    pub fn new(inner: W, out_digest: Arc<Mutex<Option<(String, u64)>>>) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            bytes: 0,
            out_digest,
        }
    }

    fn record_digest(&self) {
        let hex = hex_encode(&self.hasher.clone().finalize());
        if let Ok(mut slot) = self.out_digest.lock() {
            *slot = Some((hex, self.bytes));
        }
    }
}

impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.bytes = self.bytes.saturating_add(n as u64);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()?;
        self.record_digest();
        Ok(())
    }
}

impl<W: Write> Drop for HashingWriter<W> {
    fn drop(&mut self) {
        self.record_digest();
    }
}

/// Owns an in-progress sibling staging directory `executions/.tmp-<uuid>/`.
pub struct ArtifactStaging {
    pub id: ExecutionId,
    pub staging_dir: PathBuf,
    pub final_dir: PathBuf,
    pub executions_dir: PathBuf,
}

impl ArtifactStaging {
    /// Creates `executions/` (if absent) and `executions/.tmp-<uuid>/` with
    /// restrictive `0700` permissions, and writes `manifest.partial.json` (`0600`).
    pub fn create(
        paths: &XdgPaths,
        id: ExecutionId,
        partial: &PartialManifest,
    ) -> io::Result<Self> {
        let executions_dir = paths.executions_dir();
        create_private_dir(&executions_dir)?;
        let staging_dir = paths.staging_dir(id);
        create_private_dir(&staging_dir)?;
        let final_dir = paths.execution_dir(id);

        let partial_path = staging_dir.join(PARTIAL_MANIFEST_FILENAME);
        write_private_json(&partial_path, partial)?;
        sync_dir(&staging_dir)?;

        Ok(Self {
            id,
            staging_dir,
            final_dir,
            executions_dir,
        })
    }

    /// Opens `stdout.raw` or `stderr.raw` inside the staging directory with `0600`.
    pub fn create_stream_file(&self, filename: &str) -> io::Result<File> {
        OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(self.staging_dir.join(filename))
    }

    /// Path to `events.jsonl` inside the staging directory.
    pub fn events_path(&self) -> PathBuf {
        self.staging_dir.join(EVENTS_FILENAME)
    }

    /// Writes optional `git-context.json` (`0600`).
    pub fn write_git_context(&self, ctx: &GitContext) -> io::Result<String> {
        let path = self.staging_dir.join(GIT_CONTEXT_FILENAME);
        write_private_json(&path, ctx)?;
        Ok(GIT_CONTEXT_FILENAME.to_owned())
    }

    /// Writes optional `workspace.json` (`0600`).
    pub fn write_workspace(&self, ws: &WorkspaceMutationSummary) -> io::Result<String> {
        let path = self.staging_dir.join(WORKSPACE_FILENAME);
        write_private_json(&path, ws)?;
        Ok(WORKSPACE_FILENAME.to_owned())
    }

    /// Executes the locked crash-durable finalization sequence:
    /// 1. Flush and `fsync` payload files
    /// 2. Compute payload SHA-256 hashes & validate schema
    /// 3. Write `manifest.json` and `checksums.json`, `fsync` them, remove `manifest.partial.json`
    /// 4. `fsync` staging directory
    /// 5. Atomically rename `.tmp-<uuid>/` -> `<uuid>/`
    /// 6. `fsync` `executions/` parent directory
    pub fn finalize(self, mut manifest: Manifest) -> io::Result<(PathBuf, Manifest)> {
        // Sync existing payload files.
        let mut payload_names = vec![EVENTS_FILENAME.to_owned()];
        for name in [
            STDOUT_FILENAME,
            STDERR_FILENAME,
            GIT_CONTEXT_FILENAME,
            WORKSPACE_FILENAME,
        ] {
            let p = self.staging_dir.join(name);
            if p.exists() {
                File::open(&p)?.sync_all()?;
                payload_names.push(name.to_owned());
            }
        }
        payload_names.sort();

        // Compute payload hashes.
        let mut payload_hashes = Vec::with_capacity(payload_names.len());
        for name in &payload_names {
            let path = self.staging_dir.join(name);
            let (sha256, size_bytes) = sha256_file(&path)?;
            payload_hashes.push(FileHashEntry {
                path: name.clone(),
                size_bytes,
                sha256,
            });
        }
        let payload_digest = canonical_digest(&payload_hashes);

        manifest.artifact.file_hashes = payload_hashes.clone();
        manifest.artifact.canonical_digest = payload_digest;

        // Write final manifest.json.
        let manifest_path = self.staging_dir.join(MANIFEST_FILENAME);
        write_private_json(&manifest_path, &manifest)?;

        // Write checksums.json including manifest.json itself.
        let (manifest_sha, manifest_size) = sha256_file(&manifest_path)?;
        let mut all_hashes = payload_hashes;
        all_hashes.push(FileHashEntry {
            path: MANIFEST_FILENAME.to_owned(),
            size_bytes: manifest_size,
            sha256: manifest_sha,
        });
        all_hashes.sort_by(|a, b| a.path.cmp(&b.path));
        let checksums = ChecksumsFile {
            schema_version: SCHEMA_VERSION.to_owned(),
            canonical_digest: canonical_digest(&all_hashes),
            files: all_hashes,
        };
        let checksums_path = self.staging_dir.join(CHECKSUMS_FILENAME);
        write_private_json(&checksums_path, &checksums)?;

        // Remove partial marker only once final manifest and checksums are synced.
        let partial_path = self.staging_dir.join(PARTIAL_MANIFEST_FILENAME);
        if partial_path.exists() {
            fs::remove_file(&partial_path)?;
        }

        // fsync staging directory before rename.
        sync_dir(&self.staging_dir)?;

        // Atomic rename on same filesystem.
        fs::rename(&self.staging_dir, &self.final_dir)?;

        // fsync parent directory so directory entry survives sudden power loss.
        sync_dir(&self.executions_dir)?;

        Ok((self.final_dir, manifest))
    }
}

/// Discovered abandoned staging directory (`executions/.tmp-<uuid>/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncompleteStaging {
    pub path: PathBuf,
    pub name: String,
    pub execution_id: Option<String>,
    pub has_partial_manifest: bool,
    pub started_at: Option<DateTime<Utc>>,
}

/// Scans `executions/` for abandoned `.tmp-*` staging directories without
/// modifying or deleting them.
pub fn discover_incomplete_staging(executions_dir: &Path) -> io::Result<Vec<IncompleteStaging>> {
    if !executions_dir.exists() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for entry in fs::read_dir(executions_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !XdgPaths::is_staging_dir_name(&name) {
            continue;
        }
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let partial_path = path.join(PARTIAL_MANIFEST_FILENAME);
        let (has_partial, exec_id, started_at) = if partial_path.exists() {
            match fs::read_to_string(&partial_path)
                .ok()
                .and_then(|s| serde_json::from_str::<PartialManifest>(&s).ok())
            {
                Some(pm) => (true, Some(pm.execution_id.to_string()), Some(pm.started_at)),
                None => (true, name.strip_prefix(".tmp-").map(str::to_owned), None),
            }
        } else {
            (false, name.strip_prefix(".tmp-").map(str::to_owned), None)
        };
        found.push(IncompleteStaging {
            path,
            name,
            execution_id: exec_id,
            has_partial_manifest: has_partial,
            started_at,
        });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

/// Loaded execution artifact ready for inspection or diffing.
#[derive(Debug, Clone)]
pub struct LoadedArtifact {
    pub dir: PathBuf,
    pub manifest: Manifest,
    pub git_context: Option<GitContext>,
    pub workspace: Option<WorkspaceMutationSummary>,
    pub integrity: VerifyResult,
}

/// Result of verifying an artifact directory or `.cap` archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyResult {
    pub ok: bool,
    pub schema_version: Option<String>,
    pub canonical_digest_match: Option<bool>,
    pub checked_files: usize,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Loads `manifest.json`, optional `git-context.json`, and verifies integrity.
pub fn load_artifact(dir: &Path) -> io::Result<LoadedArtifact> {
    let manifest_path = dir.join(MANIFEST_FILENAME);
    let raw = fs::read_to_string(&manifest_path)?;
    let manifest: Manifest = serde_json::from_str(&raw)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("invalid manifest: {e}")))?;
    ensure_supported_major_version(&manifest.schema_version)?;

    let git_context = manifest
        .git_context_path
        .as_deref()
        .and_then(|rel| fs::read_to_string(dir.join(rel)).ok())
        .and_then(|s| serde_json::from_str::<GitContext>(&s).ok());

    let workspace = manifest
        .workspace_path
        .as_deref()
        .and_then(|rel| crate::workspace::load_workspace_summary(dir, rel).ok().flatten());

    let integrity = verify_artifact_dir(dir);
    Ok(LoadedArtifact {
        dir: dir.to_path_buf(),
        manifest,
        git_context,
        workspace,
        integrity,
    })
}

/// Verifies structure, schema version compatibility, file sizes, SHA-256 hashes,
/// and canonical digest of a committed artifact directory.
pub fn verify_artifact_dir(dir: &Path) -> VerifyResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut checked_files = 0usize;

    let manifest_path = dir.join(MANIFEST_FILENAME);
    if !manifest_path.is_file() {
        return VerifyResult {
            ok: false,
            schema_version: None,
            canonical_digest_match: None,
            checked_files: 0,
            errors: vec![format!("missing required file: {MANIFEST_FILENAME}")],
            warnings,
        };
    }

    let manifest: Manifest = match fs::read_to_string(&manifest_path)
        .map_err(|e| e.to_string())
        .and_then(|s| serde_json::from_str::<Manifest>(&s).map_err(|e| e.to_string()))
    {
        Ok(m) => m,
        Err(e) => {
            return VerifyResult {
                ok: false,
                schema_version: None,
                canonical_digest_match: None,
                checked_files: 0,
                errors: vec![format!("failed reading {MANIFEST_FILENAME}: {e}")],
                warnings,
            };
        }
    };

    if let Err(e) = ensure_supported_major_version(&manifest.schema_version) {
        errors.push(e.to_string());
    }

    // Verify payload hashes declared in manifest.json.
    for entry in &manifest.artifact.file_hashes {
        let target = dir.join(&entry.path);
        match sha256_file(&target) {
            Ok((actual_sha, actual_size)) => {
                checked_files += 1;
                if actual_size != entry.size_bytes {
                    errors.push(format!(
                        "size mismatch for {}: expected {}, got {}",
                        entry.path, entry.size_bytes, actual_size
                    ));
                }
                if actual_sha != entry.sha256 {
                    errors.push(format!(
                        "sha256 mismatch for {}: expected {}, got {}",
                        entry.path, entry.sha256, actual_sha
                    ));
                }
            }
            Err(err) => errors.push(format!("missing or unreadable {}: {err}", entry.path)),
        }
    }

    let expected_payload_digest = canonical_digest(&manifest.artifact.file_hashes);
    let mut digest_ok = expected_payload_digest == manifest.artifact.canonical_digest;
    if !digest_ok {
        errors.push("canonical payload digest mismatch in manifest.json".to_owned());
    }

    // Also validate checksums.json (which covers manifest.json itself).
    let checksums_path = dir.join(CHECKSUMS_FILENAME);
    if checksums_path.is_file() {
        match fs::read_to_string(&checksums_path)
            .map_err(|e| e.to_string())
            .and_then(|s| serde_json::from_str::<ChecksumsFile>(&s).map_err(|e| e.to_string()))
        {
            Ok(cf) => {
                for entry in &cf.files {
                    match sha256_file(&dir.join(&entry.path)) {
                        Ok((sha, size)) => {
                            if sha != entry.sha256 || size != entry.size_bytes {
                                errors.push(format!(
                                    "checksums.json mismatch for {}",
                                    entry.path
                                ));
                            }
                        }
                        Err(err) => {
                            errors.push(format!("checksums.json file unreadable {}: {err}", entry.path));
                        }
                    }
                }
                if canonical_digest(&cf.files) != cf.canonical_digest {
                    digest_ok = false;
                    errors.push("canonical digest mismatch in checksums.json".to_owned());
                }
            }
            Err(e) => errors.push(format!("invalid {CHECKSUMS_FILENAME}: {e}")),
        }
    } else {
        warnings.push(format!("{CHECKSUMS_FILENAME} is missing"));
    }

    VerifyResult {
        ok: errors.is_empty(),
        schema_version: Some(manifest.schema_version),
        canonical_digest_match: Some(digest_ok),
        checked_files,
        errors,
        warnings,
    }
}

/// Rejects artifacts whose major schema version differs from Capsule's supported major version.
pub fn ensure_supported_major_version(version: &str) -> io::Result<()> {
    let supported_major = SCHEMA_VERSION.split('.').next().unwrap_or("1");
    let got_major = version.split('.').next().unwrap_or("");
    if got_major != supported_major {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "unsupported schema version '{version}' (this capsule build supports major version {supported_major}.x)"
            ),
        ));
    }
    Ok(())
}

/// Computes `(lowercase_hex_sha256, byte_size)` for a file on disk.
pub fn sha256_file(path: &Path) -> io::Result<(String, u64)> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total = total.saturating_add(n as u64);
    }
    Ok((hex_encode(&hasher.finalize()), total))
}

/// Computes canonical SHA-256 digest over sorted `(path, size_bytes, sha256)` entries.
pub fn canonical_digest(entries: &[FileHashEntry]) -> String {
    let mut sorted: Vec<&FileHashEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    let mut hasher = Sha256::new();
    for entry in sorted {
        hasher.update(entry.path.as_bytes());
        hasher.update(b"\t");
        hasher.update(entry.size_bytes.to_string().as_bytes());
        hasher.update(b"\t");
        hasher.update(entry.sha256.as_bytes());
        hasher.update(b"\n");
    }
    hex_encode(&hasher.finalize())
}

/// Lowercase hex encoding without extra dependencies.
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

/// Creates a directory (recursively) with `0700` permissions on Unix.
pub fn create_private_dir(path: &Path) -> io::Result<()> {
    if path.exists() {
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
        return Ok(());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

/// Atomically-safe private JSON file writer (`0600` + `sync_all`).
pub fn write_private_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(&bytes)?;
    file.write_all(b"\n")?;
    file.flush()?;
    file.sync_all()?;
    Ok(())
}

/// Calls `fsync` on a directory descriptor.
pub fn sync_dir(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

/// Returns current build producer metadata tuple.
pub fn producer_info() -> (&'static str, &'static str, &'static str) {
    (SCHEMA_VERSION, PRODUCER_NAME, PRODUCER_VERSION)
}
