//! Direct command construction (no shell) and spawn-error classification.

use std::ffi::OsStr;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use capsule_core::error::LaunchFailureKind;
use capsule_core::execution::{EnvironmentPolicy, ExecutionRequest};

/// Constructs a direct [`Command`] placed in its own process group.
///
/// Arguments are passed verbatim as OS strings with no shell interpretation.
pub fn build_command(request: &ExecutionRequest) -> Command {
    let mut cmd = Command::new(&request.program);
    cmd.args(&request.args);
    cmd.stdin(Stdio::inherit());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    if let Some(ref cwd) = request.working_directory {
        cmd.current_dir(cwd);
    }

    match &request.environment {
        EnvironmentPolicy::Inherit => {}
        EnvironmentPolicy::Clear => {
            cmd.env_clear();
        }
        EnvironmentPolicy::Overlay(vars) => {
            cmd.envs(vars);
        }
        EnvironmentPolicy::ClearWith(vars) => {
            cmd.env_clear();
            cmd.envs(vars);
        }
    }

    // Place child in a dedicated process group (pgid == child pid) so timeout
    // and forwarded signals target the supervised group.
    cmd.process_group(0);

    cmd
}

/// Classifies a `Command::spawn` `io::Error` into a stable [`LaunchFailureKind`].
pub fn classify_spawn_error(program: &OsStr, err: &io::Error) -> LaunchFailureKind {
    match err.kind() {
        io::ErrorKind::NotFound => LaunchFailureKind::NotFound,
        io::ErrorKind::PermissionDenied => LaunchFailureKind::PermissionDenied,
        io::ErrorKind::IsADirectory => LaunchFailureKind::IsDirectory,
        _ => match err.raw_os_error() {
            Some(libc::ENOENT) => LaunchFailureKind::NotFound,
            Some(libc::EACCES) => LaunchFailureKind::PermissionDenied,
            Some(libc::EISDIR) => LaunchFailureKind::IsDirectory,
            Some(libc::ENOEXEC) => LaunchFailureKind::InvalidExecutable,
            Some(libc::ENOTDIR) => {
                // ENOTDIR can happen if a path component of program is a file.
                let path = Path::new(program);
                if path.exists() {
                    LaunchFailureKind::InvalidExecutable
                } else {
                    LaunchFailureKind::NotFound
                }
            }
            _ => LaunchFailureKind::Io,
        },
    }
}
