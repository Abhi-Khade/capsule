//! XDG directory layout and artifact filename constants for Capsule.
//!
//! Layout:
//! - `$XDG_CONFIG_HOME/capsule/config.toml`
//! - `$XDG_DATA_HOME/capsule/capsule.db`
//! - `$XDG_DATA_HOME/capsule/executions/.tmp-<uuid>/` (staging)
//! - `$XDG_DATA_HOME/capsule/executions/<uuid>/` (committed)
//! - `$XDG_CACHE_HOME/capsule/temporary/` (disposable cache only)

use std::path::{Path, PathBuf};

use crate::execution::ExecutionId;

/// XDG namespace directory name.
pub const APP_NAMESPACE: &str = "capsule";

/// Committed manifest filename inside an execution directory.
pub const MANIFEST_FILENAME: &str = "manifest.json";

/// In-progress manifest filename inside a staging directory.
pub const PARTIAL_MANIFEST_FILENAME: &str = "manifest.partial.json";

/// Raw captured stdout byte-stream filename.
pub const STDOUT_FILENAME: &str = "stdout.raw";

/// Raw captured stderr byte-stream filename.
pub const STDERR_FILENAME: &str = "stderr.raw";

/// Append-only event stream filename.
pub const EVENTS_FILENAME: &str = "events.jsonl";

/// Checksums manifest filename.
pub const CHECKSUMS_FILENAME: &str = "checksums.json";

/// Optional Git context filename.
pub const GIT_CONTEXT_FILENAME: &str = "git-context.json";

/// Optional before/after workspace mutation summary filename.
pub const WORKSPACE_FILENAME: &str = "workspace.json";

/// Prefix for sibling staging directories inside `executions/`.
pub const STAGING_PREFIX: &str = ".tmp-";

/// Resolved XDG paths for Capsule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XdgPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl XdgPaths {
    /// Resolves Capsule directories using standard XDG environment variables
    /// with home-directory fallbacks when unset, empty, or relative.
    pub fn from_env() -> Option<Self> {
        let home = dirs::home_dir()?;
        let config_base = xdg_env_dir("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let data_base = xdg_env_dir("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
        let cache_base = xdg_env_dir("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache"));
        Some(Self::from_bases(config_base, data_base, cache_base))
    }

    /// Constructs Capsule paths from explicit XDG base directories.
    pub fn from_bases(config_base: PathBuf, data_base: PathBuf, cache_base: PathBuf) -> Self {
        Self {
            config_dir: config_base.join(APP_NAMESPACE),
            data_dir: data_base.join(APP_NAMESPACE),
            cache_dir: cache_base.join(APP_NAMESPACE),
        }
    }

    /// `$XDG_CONFIG_HOME/capsule/config.toml`
    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    /// `$XDG_DATA_HOME/capsule/capsule.db` (rebuildable index)
    pub fn database_file(&self) -> PathBuf {
        self.data_dir.join("capsule.db")
    }

    /// `$XDG_DATA_HOME/capsule/executions`
    pub fn executions_dir(&self) -> PathBuf {
        self.data_dir.join("executions")
    }

    /// `$XDG_CACHE_HOME/capsule/temporary`
    pub fn cache_temp_dir(&self) -> PathBuf {
        self.cache_dir.join("temporary")
    }

    /// Sibling staging directory `executions/.tmp-<uuid>` (same filesystem as final dir).
    pub fn staging_dir(&self, id: ExecutionId) -> PathBuf {
        self.executions_dir().join(format!("{STAGING_PREFIX}{id}"))
    }

    /// Committed execution directory `executions/<uuid>`.
    pub fn execution_dir(&self, id: ExecutionId) -> PathBuf {
        self.executions_dir().join(id.to_string())
    }

    /// Returns true if the given directory name matches Capsule's staging prefix.
    pub fn is_staging_dir_name(name: &str) -> bool {
        name.starts_with(STAGING_PREFIX)
    }

    /// Helper to join `stdout.raw` inside an execution or staging directory.
    pub fn stdout_path(dir: &Path) -> PathBuf {
        dir.join(STDOUT_FILENAME)
    }

    /// Helper to join `stderr.raw` inside an execution or staging directory.
    pub fn stderr_path(dir: &Path) -> PathBuf {
        dir.join(STDERR_FILENAME)
    }
}

fn xdg_env_dir(var: &str) -> Option<PathBuf> {
    let val = std::env::var_os(var)?;
    if val.is_empty() {
        return None;
    }
    let path = PathBuf::from(val);
    if path.is_absolute() {
        Some(path)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_and_final_share_parent_dir() {
        let paths = XdgPaths::from_bases(
            PathBuf::from("/cfg"),
            PathBuf::from("/data"),
            PathBuf::from("/cache"),
        );
        let id = ExecutionId::from_bytes([1; 16]);
        let staging = paths.staging_dir(id);
        let final_dir = paths.execution_dir(id);

        assert_eq!(staging.parent(), final_dir.parent());
        assert_eq!(staging.parent(), Some(paths.executions_dir().as_path()));
        assert_eq!(paths.database_file(), PathBuf::from("/data/capsule/capsule.db"));
        assert_eq!(paths.config_file(), PathBuf::from("/cfg/capsule/config.toml"));
        assert_eq!(paths.cache_temp_dir(), PathBuf::from("/cache/capsule/temporary"));
        assert!(XdgPaths::is_staging_dir_name(
            staging.file_name().unwrap().to_str().unwrap()
        ));
    }
}
