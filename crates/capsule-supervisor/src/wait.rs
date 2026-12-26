//! Single authoritative wait/reap mechanism using Linux `wait4(2)`.
//!
//! `Child::wait()` and `Child::try_wait()` must NEVER be called for a PID
//! managed by this module.

use std::io;
use std::mem::MaybeUninit;

use capsule_core::execution::RootResourceSummary;

/// Decoded process exit outcome returned by `wait4(2)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReapedOutcome {
    Exited(i32),
    Signaled {
        signal: i32,
        core_dumped: Option<bool>,
    },
}

/// Reaped child status plus root-child `rusage` metrics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReapedProcess {
    pub outcome: ReapedOutcome,
    pub resources: RootResourceSummary,
}

/// Non-blocking `wait4(pid, WNOHANG)` returning `Ok(None)` while still running.
pub fn try_wait4(pid: libc::pid_t) -> io::Result<Option<ReapedProcess>> {
    let mut status: libc::c_int = 0;
    let mut rusage = MaybeUninit::<libc::rusage>::zeroed();

    let rc = loop {
        // SAFETY: `status` and `rusage` are valid writable pointers for `wait4`.
        let r = unsafe { libc::wait4(pid, &mut status, libc::WNOHANG, rusage.as_mut_ptr()) };
        if r == -1 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        break r;
    };

    if rc == 0 {
        return Ok(None);
    }

    // SAFETY: `wait4` returned `pid` (> 0) and populated `rusage`.
    let rusage = unsafe { rusage.assume_init() };
    let outcome = if libc::WIFEXITED(status) {
        ReapedOutcome::Exited(libc::WEXITSTATUS(status))
    } else if libc::WIFSIGNALED(status) {
        ReapedOutcome::Signaled {
            signal: libc::WTERMSIG(status),
            core_dumped: Some(libc::WCOREDUMP(status)),
        }
    } else {
        // Unexpected non-terminal state (should not happen without WUNTRACED).
        return Ok(None);
    };

    let resources = RootResourceSummary {
        cpu_user_ns: timeval_to_ns(rusage.ru_utime),
        cpu_system_ns: timeval_to_ns(rusage.ru_stime),
        // On Linux, `ru_maxrss` is reported in KiB.
        peak_rss_bytes: (rusage.ru_maxrss >= 0).then(|| (rusage.ru_maxrss as u64).saturating_mul(1024)),
        source: "wait4(rusage)".to_owned(),
        coverage_note:
            "Measured for the waited root child process; does not guarantee whole-tree totals for all descendants."
                .to_owned(),
    };

    Ok(Some(ReapedProcess { outcome, resources }))
}

fn timeval_to_ns(tv: libc::timeval) -> Option<u64> {
    if tv.tv_sec < 0 || tv.tv_usec < 0 {
        return None;
    }
    let secs_ns = (tv.tv_sec as u64).checked_mul(1_000_000_000)?;
    let usec_ns = (tv.tv_usec as u64).checked_mul(1_000)?;
    secs_ns.checked_add(usec_ns)
}
