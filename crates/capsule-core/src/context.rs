//! Host, environment, argument-redaction, and optional Git context types and
//! collectors.
//!
//! Privacy-first defaults (NOT a guarantee that artifacts never contain secrets):
//! - Environment values are NOT captured by default (keys and presence only).
//! - Explicitly allowlisted variables are still filtered through secret-name
//!   detection and redacted.
//! - Common secret-bearing command-line flags and user regex patterns are
//!   redacted without retaining original values in any side channel.
//! - Raw stdout/stderr may still contain sensitive text printed by the command.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::execution::{EnvironmentPolicy, ExecutionId};
use crate::os_bytes::EncodedOsBytes;

/// Placeholder replacing redacted values (original value is not persisted).
pub const REDACTED_MARKER: &str = "[REDACTED]";

/// Default case-insensitive substrings identifying likely secret env var names.
const DEFAULT_SECRET_ENV_SUBSTRINGS: &[&str] = &[
    "SECRET",
    "TOKEN",
    "PASSWORD",
    "PASSWD",
    "API_KEY",
    "APIKEY",
    "PRIVATE_KEY",
    "CREDENTIAL",
    "AUTH",
    "COOKIE",
    "SESSION",
    "ACCESS_KEY",
    "DATABASE_URL",
    "CONN_STR",
    "CONNECTION_STRING",
];

/// Default CLI flags whose attached/following values are redacted best-effort.
const DEFAULT_SECRET_FLAGS: &[&str] = &[
    "--token",
    "--api-token",
    "--api-key",
    "--apikey",
    "--password",
    "--passwd",
    "--secret",
    "--client-secret",
    "--access-token",
    "--auth-token",
    "--bearer",
    "--private-key",
];

/// Host platform summary (uses a generated pseudonymous `host_id` rather than
/// the machine hostname by default).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostContext {
    pub os: String,
    pub distribution: Option<String>,
    pub kernel_release: Option<String>,
    pub architecture: String,
    pub cpu_summary: Option<String>,
    pub libc_version: Option<String>,
    pub host_id: String,
}

/// Environment capture metadata recorded in `manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentMetadata {
    pub policy_kind: String,
    /// `complete`, `partial`, `redacted`, or `disabled`.
    pub capture_status: String,
    /// Sorted list of variable names present in the child environment.
    pub present_keys: Vec<String>,
    /// Values captured only for explicitly allowlisted, non-secret keys.
    pub allowed_values: BTreeMap<String, String>,
    /// Keys whose values were omitted/redacted by secret-detection rules.
    pub redacted_keys: Vec<String>,
    pub privacy_note: String,
}

/// Redacted command-line representation preserving exact bytes for non-redacted args.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedCommand {
    pub executable_requested: EncodedOsBytes,
    pub executable_resolved: Option<EncodedOsBytes>,
    pub argv: Vec<EncodedOsBytes>,
    pub redacted_arg_indices: Vec<usize>,
    pub working_directory: EncodedOsBytes,
}

/// Concise optional Git working-tree context (never stores full patches by default).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitContext {
    pub commit: Option<String>,
    pub branch: Option<String>,
    pub dirty: Option<bool>,
    pub staged_files: Option<u64>,
    pub unstaged_files: Option<u64>,
    pub untracked_files: Option<u64>,
    pub diff_summary: Option<String>,
}

/// Collects host metadata safely from `/etc/os-release`, `/proc`, and local `host-id`.
pub fn collect_host_context(data_dir: &Path) -> HostContext {
    let os = std::env::consts::OS.to_owned();
    let architecture = std::env::consts::ARCH.to_owned();
    let distribution = read_os_release_pretty();
    let kernel_release = read_kernel_release();
    let cpu_summary = read_cpu_model();
    let libc_version = detect_libc_version();
    let host_id = load_or_create_host_id(data_dir);

    HostContext {
        os,
        distribution,
        kernel_release,
        architecture,
        cpu_summary,
        libc_version,
        host_id,
    }
}

/// Resolves an executable path via `PATH` when not already absolute/relative with `/`.
pub fn resolve_executable(program: &OsStr) -> Option<PathBuf> {
    let p = Path::new(program);
    if p.components().count() > 1 {
        return std::fs::canonicalize(p).ok().or_else(|| Some(p.to_path_buf()));
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(p);
        if is_executable_file(&candidate) {
            return std::fs::canonicalize(&candidate).ok().or(Some(candidate));
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::metadata(path) {
        Ok(m) => m.is_file() && (m.permissions().mode() & 0o111 != 0),
        Err(_) => false,
    }
}

/// Returns true if an environment variable name matches secret-name heuristics.
pub fn is_secret_env_name(name: &str, extra_patterns: &[Regex]) -> bool {
    let upper = name.to_ascii_uppercase();
    if DEFAULT_SECRET_ENV_SUBSTRINGS
        .iter()
        .any(|pat| upper.contains(pat))
    {
        return true;
    }
    extra_patterns.iter().any(|re| re.is_match(name))
}

/// Builds privacy-first environment metadata reflecting the child's effective policy.
pub fn collect_environment_metadata(
    policy: &EnvironmentPolicy,
    allowlist: &[String],
    extra_secret_patterns: &[Regex],
) -> EnvironmentMetadata {
    let mut effective: BTreeMap<String, String> = BTreeMap::new();
    match policy {
        EnvironmentPolicy::Inherit => {
            for (k, v) in std::env::vars_os() {
                effective.insert(
                    k.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                );
            }
        }
        EnvironmentPolicy::Clear => {}
        EnvironmentPolicy::Overlay(overrides) => {
            for (k, v) in std::env::vars_os() {
                effective.insert(
                    k.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                );
            }
            for (k, v) in overrides {
                effective.insert(
                    k.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                );
            }
        }
        EnvironmentPolicy::ClearWith(overrides) => {
            for (k, v) in overrides {
                effective.insert(
                    k.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                );
            }
        }
    }

    let present_keys: Vec<String> = effective.keys().cloned().collect();
    let mut allowed_values = BTreeMap::new();
    let mut redacted_keys = Vec::new();

    for (key, value) in &effective {
        let is_secret = is_secret_env_name(key, extra_secret_patterns);
        let is_allowed = allowlist.iter().any(|a| a == key);
        if is_secret && (is_allowed || !allowlist.is_empty()) {
            redacted_keys.push(key.clone());
        } else if is_secret {
            redacted_keys.push(key.clone());
        } else if is_allowed {
            allowed_values.insert(key.clone(), value.clone());
        }
    }

    let capture_status = if !redacted_keys.is_empty() {
        "redacted"
    } else if allowlist.is_empty() {
        "partial"
    } else {
        "complete"
    };

    EnvironmentMetadata {
        policy_kind: policy.kind_name().to_owned(),
        capture_status: capture_status.to_owned(),
        present_keys,
        allowed_values,
        redacted_keys,
        privacy_note: "Environment values are excluded unless explicitly allowlisted; secret-name detection is best-effort."
            .to_owned(),
    }
}

/// Redacts common secret-bearing CLI flags and custom regex matches best-effort.
///
/// Original secret values are discarded immediately and never stored.
pub fn redact_arguments(
    args: &[std::ffi::OsString],
    extra_patterns: &[Regex],
) -> (Vec<EncodedOsBytes>, Vec<usize>) {
    let mut encoded = Vec::with_capacity(args.len());
    let mut redacted_indices = Vec::new();
    let mut redact_next = false;

    for (idx, arg) in args.iter().enumerate() {
        if redact_next {
            encoded.push(EncodedOsBytes::Utf8(REDACTED_MARKER.to_owned()));
            redacted_indices.push(idx);
            redact_next = false;
            continue;
        }

        let bytes = arg.as_bytes();
        if let Ok(s) = std::str::from_utf8(bytes) {
            // Check `--flag=value`.
            if let Some((flag, _val)) = s.split_once('=') {
                let flag_lower = flag.to_ascii_lowercase();
                if DEFAULT_SECRET_FLAGS.iter().any(|f| *f == flag_lower)
                    || flag_lower.contains("token")
                    || flag_lower.contains("password")
                    || flag_lower.contains("secret")
                    || flag_lower.contains("api-key")
                    || flag_lower.contains("api_key")
                {
                    encoded.push(EncodedOsBytes::Utf8(format!("{flag}={REDACTED_MARKER}")));
                    redacted_indices.push(idx);
                    continue;
                }
            }

            // Check `--flag value`.
            let s_lower = s.to_ascii_lowercase();
            if DEFAULT_SECRET_FLAGS.iter().any(|f| *f == s_lower) {
                encoded.push(EncodedOsBytes::from_bytes(bytes));
                redact_next = true;
                continue;
            }

            // Check custom user regex patterns.
            if extra_patterns.iter().any(|re| re.is_match(s)) {
                let mut replaced = s.to_owned();
                for re in extra_patterns {
                    replaced = re.replace_all(&replaced, REDACTED_MARKER).into_owned();
                }
                encoded.push(EncodedOsBytes::Utf8(replaced));
                redacted_indices.push(idx);
                continue;
            }
        }

        encoded.push(EncodedOsBytes::from_bytes(bytes));
    }

    (encoded, redacted_indices)
}

/// Collects concise optional Git working-tree context. Never fails execution.
pub fn collect_git_context(working_dir: &Path) -> Option<GitContext> {
    let inside = git_stdout(working_dir, &["rev-parse", "--is-inside-work-tree"])?;
    if inside.trim() != "true" {
        return None;
    }

    let commit = git_stdout(working_dir, &["rev-parse", "HEAD"]).map(|s| s.trim().to_owned());
    let branch = git_stdout(working_dir, &["rev-parse", "--abbrev-ref", "HEAD"])
        .map(|s| s.trim().to_owned());

    let mut staged = 0u64;
    let mut unstaged = 0u64;
    let mut untracked = 0u64;
    let dirty = git_stdout(working_dir, &["status", "--porcelain=v1"]).map(|status| {
        for line in status.lines() {
            if line.starts_with("??") {
                untracked += 1;
            } else if line.len() >= 2 {
                let bytes = line.as_bytes();
                if bytes[0] != b' ' {
                    staged += 1;
                }
                if bytes[1] != b' ' {
                    unstaged += 1;
                }
            }
        }
        staged > 0 || unstaged > 0 || untracked > 0
    });

    let diff_summary = git_stdout(working_dir, &["diff", "--shortstat"])
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    Some(GitContext {
        commit,
        branch,
        dirty,
        staged_files: dirty.map(|_| staged),
        unstaged_files: dirty.map(|_| unstaged),
        untracked_files: dirty.map(|_| untracked),
        diff_summary,
    })
}

fn git_stdout(cwd: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

fn read_os_release_pretty() -> Option<String> {
    let content = std::fs::read_to_string("/etc/os-release").ok()?;
    let mut pretty = None;
    let mut name = None;
    for line in content.lines() {
        if let Some(val) = line.strip_prefix("PRETTY_NAME=") {
            pretty = Some(val.trim_matches('"').to_owned());
        } else if let Some(val) = line.strip_prefix("NAME=") {
            name = Some(val.trim_matches('"').to_owned());
        }
    }
    pretty.or(name)
}

fn read_kernel_release() -> Option<String> {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn read_cpu_model() -> Option<String> {
    let content = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    for line in content.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            if key == "model name" || key == "Hardware" {
                let val = v.trim();
                if !val.is_empty() {
                    return Some(val.to_owned());
                }
            }
        }
    }
    None
}

fn detect_libc_version() -> Option<String> {
    let out = Command::new("ldd").arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|l| l.trim().to_owned()).filter(|s| !s.is_empty())
}

fn load_or_create_host_id(data_dir: &Path) -> String {
    let path = data_dir.join("host-id");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    let id = ExecutionId::new_v4()
        .map(|u| u.to_string())
        .unwrap_or_else(|_| "unknown-host".to_owned());
    let _ = create_private_dir(data_dir);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(&path)
    {
        use std::io::Write;
        let _ = writeln!(f, "{id}");
        let _ = f.sync_all();
    }
    id
}

fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn env_metadata_excludes_values_by_default_and_redacts_secrets() {
        let mut overrides = BTreeMap::new();
        overrides.insert(OsString::from("SAFE_FLAG"), OsString::from("enabled"));
        overrides.insert(OsString::from("MY_API_TOKEN"), OsString::from("supersecret"));
        let policy = EnvironmentPolicy::ClearWith(overrides);

        // Default: no allowlist -> zero values stored.
        let meta = collect_environment_metadata(&policy, &[], &[]);
        assert!(meta.allowed_values.is_empty());
        assert!(meta.present_keys.contains(&"SAFE_FLAG".to_owned()));
        assert!(meta.redacted_keys.contains(&"MY_API_TOKEN".to_owned()));

        // Broad allowlist still redacts secret-like names.
        let meta2 = collect_environment_metadata(
            &policy,
            &["SAFE_FLAG".to_owned(), "MY_API_TOKEN".to_owned()],
            &[],
        );
        assert_eq!(meta2.allowed_values.get("SAFE_FLAG").map(String::as_str), Some("enabled"));
        assert!(!meta2.allowed_values.contains_key("MY_API_TOKEN"));
        assert!(meta2.redacted_keys.contains(&"MY_API_TOKEN".to_owned()));
    }

    #[test]
    fn redacts_secret_flags_and_custom_patterns() {
        let args = vec![
            OsString::from("deploy"),
            OsString::from("--api-token=SECRET123"),
            OsString::from("--password"),
            OsString::from("hunter2"),
            OsString::from("ok"),
            OsString::from("key=ABCD-9999"),
        ];
        let custom = vec![Regex::new(r"ABCD-\d+").unwrap()];
        let (encoded, indices) = redact_arguments(&args, &custom);

        assert_eq!(encoded[0].display_lossy(), "deploy");
        assert_eq!(encoded[1].display_lossy(), "--api-token=[REDACTED]");
        assert_eq!(encoded[2].display_lossy(), "--password");
        assert_eq!(encoded[3].display_lossy(), "[REDACTED]");
        assert_eq!(encoded[4].display_lossy(), "ok");
        assert_eq!(encoded[5].display_lossy(), "key=[REDACTED]");
        assert_eq!(indices, vec![1, 3, 5]);
    }
}
