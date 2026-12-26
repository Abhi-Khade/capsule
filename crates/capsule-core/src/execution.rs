//! Core execution request, outcome, timing, stream, and resource types.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{CapsuleError, LaunchFailureKind, SupervisorFailureKind};

/// Default grace period between `SIGTERM` and `SIGKILL` escalation.
pub const DEFAULT_GRACE_PERIOD: Duration = Duration::from_secs(5);

/// Lowercase hyphenated RFC 4122 UUID v4 identifying one execution.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExecutionId([u8; 16]);

impl ExecutionId {
    /// Generates a new random UUID v4 using OS randomness.
    pub fn new_v4() -> Result<Self, CapsuleError> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|e| CapsuleError::Randomness(e.to_string()))?;
        // Set version (4) and RFC 4122 variant (10xx).
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        Ok(Self(bytes))
    }

    /// Constructs an [`ExecutionId`] directly from 16 raw bytes.
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// Returns the raw 16-byte representation.
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

impl fmt::Display for ExecutionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = &self.0;
        write!(
            f,
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            b[0], b[1], b[2], b[3],
            b[4], b[5],
            b[6], b[7],
            b[8], b[9],
            b[10], b[11], b[12], b[13], b[14], b[15]
        )
    }
}

impl fmt::Debug for ExecutionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ExecutionId({self})")
    }
}

impl FromStr for ExecutionId {
    type Err = CapsuleError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bytes_str = s.as_bytes();
        if bytes_str.len() != 36
            || bytes_str[8] != b'-'
            || bytes_str[13] != b'-'
            || bytes_str[18] != b'-'
            || bytes_str[23] != b'-'
        {
            return Err(CapsuleError::InvalidExecutionId(s.to_owned()));
        }
        let mut hex = [0u8; 32];
        let mut hi = 0usize;
        for (i, &ch) in bytes_str.iter().enumerate() {
            if matches!(i, 8 | 13 | 18 | 23) {
                continue;
            }
            hex[hi] = ch;
            hi += 1;
        }
        let mut out = [0u8; 16];
        for i in 0..16 {
            let high = hex_nibble(hex[i * 2])
                .ok_or_else(|| CapsuleError::InvalidExecutionId(s.to_owned()))?;
            let low = hex_nibble(hex[i * 2 + 1])
                .ok_or_else(|| CapsuleError::InvalidExecutionId(s.to_owned()))?;
            out[i] = (high << 4) | low;
        }
        Ok(Self(out))
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

impl Serialize for ExecutionId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for ExecutionId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// How the child process environment is constructed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvironmentPolicy {
    /// Inherit the parent environment unchanged.
    Inherit,
    /// Start with an empty environment.
    Clear,
    /// Inherit the parent environment and overlay explicit entries.
    Overlay(BTreeMap<OsString, OsString>),
    /// Start with an empty environment and set only explicit entries.
    ClearWith(BTreeMap<OsString, OsString>),
}

impl EnvironmentPolicy {
    /// Builds the policy from CLI `--clear-env` and `--env` overrides.
    pub fn from_overrides(clear: bool, overrides: BTreeMap<OsString, OsString>) -> Self {
        match (clear, overrides.is_empty()) {
            (false, true) => Self::Inherit,
            (true, true) => Self::Clear,
            (false, false) => Self::Overlay(overrides),
            (true, false) => Self::ClearWith(overrides),
        }
    }

    /// Short machine-readable policy label (never leaks values).
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Inherit => "inherit",
            Self::Clear => "clear",
            Self::Overlay(_) => "overlay",
            Self::ClearWith(_) => "clear_with_overrides",
        }
    }
}

/// Storage limit applied to captured output streams.
///
/// When a limit is reached, Capsule continues draining the child pipe so the
/// child does not deadlock on a full pipe, stops storing excess bytes, and
/// sets `truncated = true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", content = "bytes", rename_all = "snake_case")]
pub enum OutputLimit {
    Unlimited,
    PerStreamBytes(u64),
    CombinedBytes(u64),
}

/// Policy controlling stdout/stderr capture and terminal mirroring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputPolicy {
    /// Whether raw output bytes are persisted to the sink/artifact.
    pub capture: bool,
    /// Whether stdout/stderr are mirrored live to Capsule's own stdout/stderr.
    pub tee_stdout: bool,
    pub tee_stderr: bool,
    /// Maximum stored bytes when `capture` is true.
    pub limit: OutputLimit,
}

impl Default for OutputPolicy {
    fn default() -> Self {
        Self {
            capture: true,
            tee_stdout: true,
            tee_stderr: true,
            limit: OutputLimit::Unlimited,
        }
    }
}

/// Fully typed request describing a command execution to supervise.
#[derive(Debug, Clone)]
pub struct ExecutionRequest {
    pub id: ExecutionId,
    pub program: OsString,
    pub args: Vec<OsString>,
    /// Explicit working directory; `None` inherits Capsule's current directory.
    pub working_directory: Option<PathBuf>,
    pub environment: EnvironmentPolicy,
    pub timeout: Option<Duration>,
    pub grace_period: Duration,
    pub output: OutputPolicy,
    pub label: Option<String>,
    pub tags: BTreeMap<String, String>,
    /// Whether to install process-wide `SIGINT`/`SIGTERM` forwarders.
    pub forward_signals: bool,
}

/// Terminal outcome of the supervised execution.
///
/// Keeps normal exit, signal termination, timeout, interruption, launch
/// failure, and internal supervisor failure strictly distinct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExecutionOutcome {
    Exited {
        code: i32,
    },
    Signaled {
        signal: i32,
        core_dumped: Option<bool>,
    },
    TimedOut {
        signal_sent: i32,
        escalated_to_kill: bool,
    },
    Interrupted {
        signal: i32,
        escalated_to_kill: bool,
    },
    LaunchFailed {
        reason: LaunchFailureKind,
        message: String,
    },
    SupervisorFailed {
        reason: SupervisorFailureKind,
        message: String,
    },
}

impl ExecutionOutcome {
    /// Returns true only for a normal exit with status 0.
    pub fn is_success(&self) -> bool {
        matches!(self, Self::Exited { code: 0 })
    }
}

/// Wall-clock timestamps and monotonic elapsed duration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimingRecord {
    pub started_at: DateTime<Utc>,
    pub ended_at: DateTime<Utc>,
    pub duration_ns: u64,
}

/// Summary of one captured output stream (`stdout.raw` or `stderr.raw`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamCaptureResult {
    pub captured: bool,
    pub observed_bytes: u64,
    pub stored_bytes: u64,
    pub truncated: bool,
    /// True if terminal tee hit `BrokenPipe` while draining continued normally.
    pub tee_broken_pipe: bool,
}

/// Resource measurements returned by `wait4(rusage)` for the waited root child.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootResourceSummary {
    pub cpu_user_ns: Option<u64>,
    pub cpu_system_ns: Option<u64>,
    pub peak_rss_bytes: Option<u64>,
    pub source: String,
    pub coverage_note: String,
}

impl RootResourceSummary {
    /// Honest unavailable placeholder when `wait4` did not run or failed.
    pub fn unavailable(reason: &str) -> Self {
        Self {
            cpu_user_ns: None,
            cpu_system_ns: None,
            peak_rss_bytes: None,
            source: "unavailable".to_owned(),
            coverage_note: reason.to_owned(),
        }
    }
}

/// Complete supervised execution result produced by `capsule-supervisor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionResult {
    pub id: ExecutionId,
    pub outcome: ExecutionOutcome,
    pub timing: TimingRecord,
    pub root_pid: Option<u32>,
    pub stdout: StreamCaptureResult,
    pub stderr: StreamCaptureResult,
    pub root_resources: RootResourceSummary,
    pub warnings: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_id_uuid_v4_round_trip() {
        let id = ExecutionId::new_v4().unwrap();
        let s = id.to_string();
        assert_eq!(s.len(), 36);
        assert_eq!(&s[14..15], "4");
        let parsed: ExecutionId = s.parse().unwrap();
        assert_eq!(id, parsed);
        assert!(matches!(
            "not-a-uuid".parse::<ExecutionId>(),
            Err(CapsuleError::InvalidExecutionId(_))
        ));
    }
}
