//! Error types, failure classifications, and CLI exit-code mapping.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::execution::ExecutionOutcome;

/// Exit code used when a supervised command hits Capsule's timeout policy.
pub const EXIT_TIMEOUT: u8 = 124;

/// Exit code used for uncategorized command-launch failures (e.g., invalid cwd).
pub const EXIT_LAUNCH_ERROR: u8 = 125;

/// Exit code used when the executable exists but cannot be invoked (e.g., EACCES).
pub const EXIT_CANNOT_INVOKE: u8 = 126;

/// Exit code used when the requested executable cannot be found.
pub const EXIT_NOT_FOUND: u8 = 127;

/// Exit code used for internal Capsule supervisor/storage failures (`EX_SOFTWARE`).
pub const EXIT_INTERNAL_ERROR: u8 = 70;

/// Specific reason launching the target executable failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchFailureKind {
    NotFound,
    PermissionDenied,
    InvalidWorkingDirectory,
    IsDirectory,
    InvalidExecutable,
    Io,
}

/// Specific reason the supervisor failed while managing a running command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupervisorFailureKind {
    SignalSetup,
    PipeIo,
    OutputWrite,
    WaitFailed,
    Internal,
}

/// Top-level error type for core domain and configuration operations.
#[derive(Debug, Error)]
pub enum CapsuleError {
    #[error("invalid execution id: {0}")]
    InvalidExecutionId(String),

    #[error("invalid environment entry '{0}': expected KEY=VALUE with non-empty KEY")]
    InvalidEnvEntry(String),

    #[error("invalid tag entry '{0}': expected KEY=VALUE with non-empty KEY")]
    InvalidTagEntry(String),

    #[error("invalid duration '{0}': expected number with unit (ms, s, m, h)")]
    InvalidDuration(String),

    #[error("invalid size '{0}': expected non-negative integer with optional unit (B, K, KiB, M, MiB, G, GiB)")]
    InvalidSize(String),

    #[error("missing command after '--'")]
    MissingCommand,

    #[error("failed to generate random execution id: {0}")]
    Randomness(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Maps a structured [`ExecutionOutcome`] to a documented shell-compatible
/// process exit code.
///
/// NOTE: A single exit byte cannot preserve every distinction (e.g., normal
/// exit 124 vs timeout). Machine-readable reports always expose the full
/// [`ExecutionOutcome`] separately.
pub fn exit_code_for_outcome(outcome: &ExecutionOutcome) -> u8 {
    match outcome {
        ExecutionOutcome::Exited { code } => (*code).clamp(0, 255) as u8,
        ExecutionOutcome::Signaled { signal, .. } => signal_exit_code(*signal),
        ExecutionOutcome::TimedOut { .. } => EXIT_TIMEOUT,
        ExecutionOutcome::Interrupted { signal, .. } => signal_exit_code(*signal),
        ExecutionOutcome::LaunchFailed { reason, .. } => match reason {
            LaunchFailureKind::NotFound => EXIT_NOT_FOUND,
            LaunchFailureKind::PermissionDenied
            | LaunchFailureKind::IsDirectory
            | LaunchFailureKind::InvalidExecutable => EXIT_CANNOT_INVOKE,
            LaunchFailureKind::InvalidWorkingDirectory | LaunchFailureKind::Io => EXIT_LAUNCH_ERROR,
        },
        ExecutionOutcome::SupervisorFailed { .. } => EXIT_INTERNAL_ERROR,
    }
}

fn signal_exit_code(signal: i32) -> u8 {
    let mapped = 128i32.saturating_add(signal.max(0));
    mapped.min(255) as u8
}
