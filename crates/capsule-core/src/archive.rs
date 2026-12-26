//! Portable `.cap` archive export (tar + zstd) and hardened verification.
//!
//! Security guarantees for `verify_archive`:
//! - Never executes embedded content.
//! - Rejects path traversal (`..`), absolute paths, duplicate entries, symlinks,
//!   hardlinks, devices, and FIFOs.
//! - Enforces entry count, single-file size, and total uncompressed size limits
//!   (decompression-bomb protection).
//! - Rejects unknown major schema versions.
//! - Validates exact file sizes, SHA-256 hashes, and canonical digest.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::artifact::{
    ChecksumsFile, FileHashEntry, Manifest, VerifyResult, canonical_digest,
    ensure_supported_major_version, hex_encode, sha256_file,
};
use crate::paths::{
    CHECKSUMS_FILENAME, EVENTS_FILENAME, GIT_CONTEXT_FILENAME, MANIFEST_FILENAME,
    STDERR_FILENAME, STDOUT_FILENAME,
};

/// Default limits protecting `capsule verify` against malformed/bomb archives.
#[derive(Debug, Clone, Copy)]
pub struct ArchiveLimits {
    pub max_entries: usize,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self {
            max_entries: 64,
            max_file_bytes: 512 * 1024 * 1024,   // 512 MiB
            max_total_bytes: 1024 * 1024 * 1024, // 1 GiB
        }
    }
}

/// Options controlling what is included in an exported `.cap` archive.
#[derive(Debug, Clone, Copy, Default)]
pub struct ExportOptions {
    pub omit_stdout: bool,
    pub omit_stderr: bool,
    pub omit_git_context: bool,
}

/// Summary returned after exporting a `.cap` archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportSummary {
    pub output_path: PathBuf,
    pub included_files: Vec<String>,
    pub omitted_files: Vec<String>,
    pub archive_bytes: u64,
}

/// Exports an artifact directory to a portable `.cap` archive (tar + zstd).
pub fn export_artifact(
    artifact_dir: &Path,
    output_path: &Path,
    opts: ExportOptions,
) -> io::Result<ExportSummary> {
    let manifest_path = artifact_dir.join(MANIFEST_FILENAME);
    let mut manifest: Manifest =
        serde_json::from_str(&fs::read_to_string(&manifest_path)?).map_err(|e| {
            io::Error::new(io::ErrorKind::InvalidData, format!("invalid manifest: {e}"))
        })?;
    ensure_supported_major_version(&manifest.schema_version)?;

    let mut included = Vec::new();
    let mut omitted = Vec::new();

    for name in [STDOUT_FILENAME, STDERR_FILENAME, EVENTS_FILENAME, GIT_CONTEXT_FILENAME] {
        let full = artifact_dir.join(name);
        if !full.is_file() {
            continue;
        }
        let skip = (name == STDOUT_FILENAME && opts.omit_stdout)
            || (name == STDERR_FILENAME && opts.omit_stderr)
            || (name == GIT_CONTEXT_FILENAME && opts.omit_git_context);
        if skip {
            omitted.push(name.to_owned());
        } else {
            included.push(name.to_owned());
        }
    }

    // If files were omitted, update exported manifest copy cleanly so the
    // archive remains internally consistent without mutating the source artifact.
    if !omitted.is_empty() {
        manifest
            .artifact
            .warnings
            .push(format!("omitted on export: {}", omitted.join(", ")));
        manifest
            .artifact
            .file_hashes
            .retain(|entry| included.contains(&entry.path));
        if opts.omit_stdout {
            manifest.output.stdout.captured = false;
            manifest.output.stdout.stored_bytes = 0;
            manifest.output.stdout.sha256 = None;
        }
        if opts.omit_stderr {
            manifest.output.stderr.captured = false;
            manifest.output.stderr.stored_bytes = 0;
            manifest.output.stderr.sha256 = None;
        }
        if opts.omit_git_context {
            manifest.git_context_path = None;
        }
        manifest.artifact.canonical_digest = canonical_digest(&manifest.artifact.file_hashes);
    }

    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(io::Error::other)?;
    let mut all_hashes = Vec::new();
    for name in &included {
        let (sha256, size_bytes) = sha256_file(&artifact_dir.join(name))?;
        all_hashes.push(FileHashEntry {
            path: name.clone(),
            size_bytes,
            sha256,
        });
    }
    let manifest_sha = hex_encode(&Sha256::digest(&manifest_bytes));
    all_hashes.push(FileHashEntry {
        path: MANIFEST_FILENAME.to_owned(),
        size_bytes: manifest_bytes.len() as u64,
        sha256: manifest_sha,
    });
    all_hashes.sort_by(|a, b| a.path.cmp(&b.path));
    let checksums = ChecksumsFile {
        schema_version: manifest.schema_version.clone(),
        canonical_digest: canonical_digest(&all_hashes),
        files: all_hashes,
    };
    let checksums_bytes = serde_json::to_vec_pretty(&checksums).map_err(io::Error::other)?;

    // Write atomically via sibling temp file.
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = output_path.with_extension("cap.tmp");
    let file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(&tmp_path)?;
    let encoder = zstd::Encoder::new(file, 3)?;
    let mut tar = tar::Builder::new(encoder);

    for name in &included {
        let mut src = File::open(artifact_dir.join(name))?;
        let mut header = tar::Header::new_gnu();
        header.set_size(src.metadata()?.len());
        header.set_mode(0o600);
        header.set_cksum();
        tar.append_data(&mut header, name, &mut src)?;
    }
    append_bytes(&mut tar, MANIFEST_FILENAME, &manifest_bytes)?;
    append_bytes(&mut tar, CHECKSUMS_FILENAME, &checksums_bytes)?;

    let encoder = tar.into_inner()?;
    let mut out_file = encoder.finish()?;
    out_file.flush()?;
    out_file.sync_all()?;
    drop(out_file);

    fs::rename(&tmp_path, output_path)?;
    let archive_bytes = fs::metadata(output_path)?.len();

    let mut included_all = included;
    included_all.push(MANIFEST_FILENAME.to_owned());
    included_all.push(CHECKSUMS_FILENAME.to_owned());
    included_all.sort();

    Ok(ExportSummary {
        output_path: output_path.to_path_buf(),
        included_files: included_all,
        omitted_files: omitted,
        archive_bytes,
    })
}

fn append_bytes<W: Write>(tar: &mut tar::Builder<W>, name: &str, bytes: &[u8]) -> io::Result<()> {
    let mut header = tar::Header::new_gnu();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o600);
    header.set_cksum();
    tar.append_data(&mut header, name, bytes)
}

/// Hardened streaming verification of a `.cap` archive without extracting to disk.
pub fn verify_archive(archive_path: &Path, limits: ArchiveLimits) -> VerifyResult {
    let mut errors = Vec::new();
    let warnings = Vec::new();

    let file = match File::open(archive_path) {
        Ok(f) => f,
        Err(e) => {
            return VerifyResult {
                ok: false,
                schema_version: None,
                canonical_digest_match: None,
                checked_files: 0,
                errors: vec![format!("failed opening archive: {e}")],
                warnings,
            };
        }
    };
    let decoder = match zstd::Decoder::new(file) {
        Ok(d) => d,
        Err(e) => {
            return VerifyResult {
                ok: false,
                schema_version: None,
                canonical_digest_match: None,
                checked_files: 0,
                errors: vec![format!("invalid zstd stream: {e}")],
                warnings,
            };
        }
    };

    let mut tar = tar::Archive::new(decoder);
    let mut seen = BTreeSet::new();
    let mut hashes: BTreeMap<String, (String, u64)> = BTreeMap::new();
    let mut manifest_bytes: Option<Vec<u8>> = None;
    let mut checksums_bytes: Option<Vec<u8>> = None;
    let mut total_bytes: u64 = 0;

    let entries = match tar.entries() {
        Ok(e) => e,
        Err(e) => {
            return VerifyResult {
                ok: false,
                schema_version: None,
                canonical_digest_match: None,
                checked_files: 0,
                errors: vec![format!("invalid tar archive: {e}")],
                warnings,
            };
        }
    };

    for entry_res in entries {
        if seen.len() >= limits.max_entries {
            errors.push(format!("archive exceeds max entry limit ({})", limits.max_entries));
            break;
        }
        let mut entry = match entry_res {
            Ok(e) => e,
            Err(e) => {
                errors.push(format!("corrupt tar entry: {e}"));
                break;
            }
        };

        let entry_type = entry.header().entry_type();
        if !entry_type.is_file() {
            errors.push(format!("disallowed archive entry type: {entry_type:?}"));
            continue;
        }

        let path = match entry.path() {
            Ok(p) => p.into_owned(),
            Err(e) => {
                errors.push(format!("invalid entry path: {e}"));
                continue;
            }
        };
        let Some(rel_name) = validate_safe_rel_path(&path) else {
            errors.push(format!("unsafe archive path rejected: {}", path.display()));
            continue;
        };

        if !seen.insert(rel_name.clone()) {
            errors.push(format!("duplicate archive entry: {rel_name}"));
            continue;
        }

        let declared_size = entry.header().size().unwrap_or(u64::MAX);
        if declared_size > limits.max_file_bytes {
            errors.push(format!(
                "entry {rel_name} exceeds max file size ({declared_size} > {})",
                limits.max_file_bytes
            ));
            continue;
        }

        // Stream entry with hard cap (prevents lying-header compression bombs).
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 65_536];
        let mut read_total: u64 = 0;
        let is_meta = rel_name == MANIFEST_FILENAME || rel_name == CHECKSUMS_FILENAME;
        let mut meta_buf = if is_meta { Vec::new() } else { Vec::new() };

        loop {
            let n = match entry.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) => {
                    errors.push(format!("failed reading {rel_name}: {e}"));
                    break;
                }
            };
            read_total = read_total.saturating_add(n as u64);
            total_bytes = total_bytes.saturating_add(n as u64);
            if read_total > limits.max_file_bytes || total_bytes > limits.max_total_bytes {
                errors.push(format!("archive exceeds decompression size limit while reading {rel_name}"));
                break;
            }
            hasher.update(&buf[..n]);
            if is_meta {
                meta_buf.extend_from_slice(&buf[..n]);
            }
        }

        let sha = hex_encode(&hasher.finalize());
        hashes.insert(rel_name.clone(), (sha, read_total));
        if rel_name == MANIFEST_FILENAME {
            manifest_bytes = Some(meta_buf);
        } else if rel_name == CHECKSUMS_FILENAME {
            checksums_bytes = Some(meta_buf);
        }
    }

    if !errors.is_empty() {
        return VerifyResult {
            ok: false,
            schema_version: None,
            canonical_digest_match: None,
            checked_files: hashes.len(),
            errors,
            warnings,
        };
    }

    let Some(m_bytes) = manifest_bytes else {
        errors.push(format!("missing required entry: {MANIFEST_FILENAME}"));
        return VerifyResult {
            ok: false,
            schema_version: None,
            canonical_digest_match: None,
            checked_files: hashes.len(),
            errors,
            warnings,
        };
    };

    let manifest: Manifest = match serde_json::from_slice(&m_bytes) {
        Ok(m) => m,
        Err(e) => {
            errors.push(format!("invalid {MANIFEST_FILENAME}: {e}"));
            return VerifyResult {
                ok: false,
                schema_version: None,
                canonical_digest_match: None,
                checked_files: hashes.len(),
                errors,
                warnings,
            };
        }
    };

    if let Err(e) = ensure_supported_major_version(&manifest.schema_version) {
        errors.push(e.to_string());
    }

    for entry in &manifest.artifact.file_hashes {
        match hashes.get(&entry.path) {
            Some((actual_sha, actual_size)) => {
                if *actual_size != entry.size_bytes {
                    errors.push(format!("size mismatch for {}", entry.path));
                }
                if actual_sha != &entry.sha256 {
                    errors.push(format!("sha256 mismatch for {}", entry.path));
                }
            }
            None => errors.push(format!("missing entry referenced by manifest: {}", entry.path)),
        }
    }

    let mut digest_ok = canonical_digest(&manifest.artifact.file_hashes) == manifest.artifact.canonical_digest;
    if !digest_ok {
        errors.push("canonical payload digest mismatch in manifest.json".to_owned());
    }

    if let Some(c_bytes) = checksums_bytes {
        match serde_json::from_slice::<ChecksumsFile>(&c_bytes) {
            Ok(cf) => {
                for entry in &cf.files {
                    match hashes.get(&entry.path) {
                        Some((sha, size)) if sha == &entry.sha256 && *size == entry.size_bytes => {}
                        _ => errors.push(format!("checksums.json mismatch for {}", entry.path)),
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
        errors.push(format!("missing required entry: {CHECKSUMS_FILENAME}"));
    }

    VerifyResult {
        ok: errors.is_empty(),
        schema_version: Some(manifest.schema_version),
        canonical_digest_match: Some(digest_ok),
        checked_files: hashes.len(),
        errors,
        warnings,
    }
}

/// Validates that an archive entry path is a clean single-level relative filename
/// (no `/`, no `..`, no absolute paths, no prefixes).
fn validate_safe_rel_path(path: &Path) -> Option<String> {
    let mut comps = path.components();
    let first = comps.next()?;
    if comps.next().is_some() {
        return None;
    }
    match first {
        Component::Normal(s) => s.to_str().map(str::to_owned),
        _ => None,
    }
}
