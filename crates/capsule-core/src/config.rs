//! TOML configuration (`$XDG_CONFIG_HOME/capsule/config.toml`), `CAPSULE_*`
//! environment overrides, and safe retention/pruning helpers.
//!
//! Precedence: CLI flags > `CAPSULE_*` env vars > `config.toml` > defaults.

use std::fs;
use std::io;
use std::path::PathBuf;

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::{Deserialize, Serialize};

use crate::paths::XdgPaths;
use crate::storage::{ExecutionIndex, ListFilter};

/// Persistent configuration stored under `$XDG_CONFIG_HOME/capsule/config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CapsuleConfig {
    pub default_format: String,
    pub sampling_interval_ms: u64,
    pub default_grace_ms: u64,
    pub max_output_bytes: Option<u64>,
    pub git_context: bool,
    pub workspace_snapshot: bool,
    pub workspace_ignores: Vec<String>,
    pub env_allowlist: Vec<String>,
    pub secret_patterns: Vec<String>,
    pub retention_days: Option<u64>,
}

impl Default for CapsuleConfig {
    fn default() -> Self {
        Self {
            default_format: "text".to_owned(),
            sampling_interval_ms: 250,
            default_grace_ms: 5_000,
            max_output_bytes: None,
            git_context: true,
            workspace_snapshot: true,
            workspace_ignores: Vec::new(),
            env_allowlist: Vec::new(),
            secret_patterns: Vec::new(),
            retention_days: None,
        }
    }
}

impl CapsuleConfig {
    /// Loads `config.toml` (falling back to defaults if absent) and applies
    /// documented `CAPSULE_*` environment overrides.
    pub fn load(paths: &XdgPaths) -> io::Result<Self> {
        let mut cfg = Self::default();
        let file_path = paths.config_file();
        if file_path.is_file() {
            let raw = fs::read_to_string(&file_path)?;
            cfg = toml::from_str(&raw).map_err(|e| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid config at {}: {e}", file_path.display()),
                )
            })?;
        }
        cfg.apply_env_overrides();
        Ok(cfg)
    }

    fn apply_env_overrides(&mut self) {
        if let Ok(v) = std::env::var("CAPSULE_FORMAT")
            && matches!(v.as_str(), "text" | "json" | "ndjson")
        {
            self.default_format = v;
        }
        if let Ok(v) = std::env::var("CAPSULE_SAMPLING_INTERVAL_MS")
            && let Ok(ms) = v.parse::<u64>()
        {
            self.sampling_interval_ms = ms;
        }
        if let Ok(v) = std::env::var("CAPSULE_GRACE_MS")
            && let Ok(ms) = v.parse::<u64>()
        {
            self.default_grace_ms = ms;
        }
        if let Ok(v) = std::env::var("CAPSULE_MAX_OUTPUT_BYTES")
            && let Ok(bytes) = v.parse::<u64>()
        {
            self.max_output_bytes = Some(bytes);
        }
        if let Ok(v) = std::env::var("CAPSULE_GIT_CONTEXT") {
            match v.to_ascii_lowercase().as_str() {
                "0" | "false" | "no" => self.git_context = false,
                "1" | "true" | "yes" => self.git_context = true,
                _ => {}
            }
        }
        if let Ok(v) = std::env::var("CAPSULE_ENV_ALLOWLIST") {
            let extra: Vec<String> = v
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            if !extra.is_empty() {
                self.env_allowlist = extra;
            }
        }
        if let Ok(v) = std::env::var("CAPSULE_RETENTION_DAYS")
            && let Ok(days) = v.parse::<u64>()
        {
            self.retention_days = Some(days);
        }
    }
}

/// Candidate artifact identified for deletion by `capsule prune`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PruneCandidate {
    pub id: String,
    pub started_at: String,
    pub path: PathBuf,
    pub command_display: String,
}

/// Computes which committed artifacts are older than `older_than_days` without deleting anything.
pub fn plan_prune(paths: &XdgPaths, older_than_days: u64) -> io::Result<Vec<PruneCandidate>> {
    let mut index = ExecutionIndex::open(paths)?;
    let _ = index.rebuild_from_disk(&paths.executions_dir())?;
    let entries = index.query(&ListFilter::default())?;
    let cutoff = Utc::now() - ChronoDuration::days(older_than_days as i64);

    let mut candidates = Vec::new();
    for entry in entries {
        if let Ok(ts) = DateTime::parse_from_rfc3339(&entry.started_at)
            && ts.with_timezone(&Utc) < cutoff
            && let Ok(id) = entry.id.parse()
        {
            candidates.push(PruneCandidate {
                id: entry.id,
                started_at: entry.started_at,
                path: paths.execution_dir(id),
                command_display: entry.command_display,
            });
        }
    }
    Ok(candidates)
}

/// Deletes the specified prune candidates and updates `capsule.db`.
pub fn execute_prune(paths: &XdgPaths, candidates: &[PruneCandidate]) -> io::Result<usize> {
    let index = ExecutionIndex::open(paths)?;
    let mut deleted = 0usize;
    for c in candidates {
        if c.path.is_dir() {
            fs::remove_dir_all(&c.path)?;
            index.delete_id(&c.id)?;
            deleted += 1;
        }
    }
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_defaults_when_config_file_missing() {
        let dir = tempfile::tempdir().unwrap();
        let paths = XdgPaths::from_bases(
            dir.path().join("cfg"),
            dir.path().join("data"),
            dir.path().join("cache"),
        );
        let cfg = CapsuleConfig::load(&paths).unwrap();
        assert_eq!(cfg.default_format, "text");
        assert_eq!(cfg.sampling_interval_ms, 250);
        assert!(cfg.git_context);
        assert!(cfg.retention_days.is_none());
    }

    #[test]
    fn loads_toml_config_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let paths = XdgPaths::from_bases(
            dir.path().join("cfg"),
            dir.path().join("data"),
            dir.path().join("cache"),
        );
        fs::create_dir_all(&paths.config_dir).unwrap();
        fs::write(
            paths.config_file(),
            "default_format = \"json\"\nsampling_interval_ms = 100\ngit_context = false\nretention_days = 14\n",
        )
        .unwrap();
        let cfg = CapsuleConfig::load(&paths).unwrap();
        assert_eq!(cfg.default_format, "json");
        assert_eq!(cfg.sampling_interval_ms, 100);
        assert!(!cfg.git_context);
        assert_eq!(cfg.retention_days, Some(14));
    }
}
