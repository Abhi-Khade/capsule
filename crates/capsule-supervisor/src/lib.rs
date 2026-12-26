//! Linux-native command execution supervisor for Capsule.
//!
//! Responsibilities:
//! - Direct executable launch without shell interpretation.
//! - Dedicated process group (`CommandExt::process_group(0)`).
//! - Concurrent fixed-chunk draining of `stdout` and `stderr` pipes.
//! - Timeout escalation (`SIGTERM` -> grace -> `SIGKILL`) and signal forwarding.
//! - Single authoritative reap via `wait4(2)` with `rusage` for the root child.
//!
//! Explicit limitations:
//! - Descendants that detach into another session or process group may escape
//!   process-group termination.
//! - `wait4(rusage)` measures the waited root child and does not guarantee
//!   whole-tree totals for all descendants.
//! - Does not provide PTY recording for interactive full-screen programs.

pub mod launcher;
pub mod proc_observer;
pub mod signals;
pub mod streams;
pub mod wait;

use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use capsule_core::error::{LaunchFailureKind, SupervisorFailureKind};
use capsule_core::events::{EventEmitter, EventKind};
use capsule_core::execution::{
    ExecutionOutcome, ExecutionRequest, ExecutionResult, OutputLimit, RootResourceSummary,
    StreamCaptureResult, TimingRecord,
};
use capsule_core::process::ProcessObservationSummary;
use chrono::Utc;

use crate::proc_observer::{ObserverOutput, ProcObserver};
use crate::signals::{SignalGuard, send_process_group_signal};
use crate::streams::{StreamError, StreamKind, spawn_stream_drainer};
use crate::wait::{ReapedOutcome, try_wait4};

/// Optional observation options passed to [`run_supervised_full`].
#[derive(Clone, Default)]
pub struct ObserveOptions {
    /// `/proc` sampling interval (`None` disables process sampling).
    pub sampling_interval: Option<Duration>,
    /// Optional bounded event emitter writing into `events.jsonl`.
    pub events: Option<EventEmitter>,
}

/// Combined supervision output including best-effort `/proc` observations.
#[derive(Debug, Clone)]
pub struct SupervisedRun {
    pub result: ExecutionResult,
    pub process_observation: ProcessObservationSummary,
    pub sampled_total_rss_peak_bytes: Option<u64>,
    pub sampled_process_count_max: Option<usize>,
}

/// Optional byte sinks receiving raw captured output streams.
pub struct StreamSinks {
    pub stdout: Option<Box<dyn Write + Send>>,
    pub stderr: Option<Box<dyn Write + Send>>,
}

impl StreamSinks {
    /// No persistence sinks (used when capture is disabled).
    pub fn none() -> Self {
        Self {
            stdout: None,
            stderr: None,
        }
    }
}

/// Returns true if stdin or stdout is attached to an interactive TTY.
pub fn is_interactive_tty() -> bool {
    // SAFETY: `isatty` only queries file descriptors 0 and 1.
    unsafe { libc::isatty(libc::STDIN_FILENO) == 1 && libc::isatty(libc::STDOUT_FILENO) == 1 }
}

/// Supervises a single command execution from launch through final reap.
///
/// The caller owns any artifact finalization, hashing, and exit-code mapping.
pub fn run_supervised(request: &ExecutionRequest, sinks: StreamSinks) -> ExecutionResult {
    run_supervised_full(request, sinks, ObserveOptions::default()).result
}

/// Supervises a command with optional `/proc` sampling and structured event emission.
pub fn run_supervised_full(
    request: &ExecutionRequest,
    sinks: StreamSinks,
    observe: ObserveOptions,
) -> SupervisedRun {
    let started_at = Utc::now();
    let started_mono = Instant::now();
    let mut warnings = Vec::new();
    let events = observe.events;

    if let Some(ref ev) = events {
        ev.emit(EventKind::ExecutionStarted {
            execution_id: request.id.to_string(),
        });
    }

    // 1. Validate working directory before spawning so invalid cwd is distinct
    //    from ENOENT on the executable.
    if let Some(ref cwd) = request.working_directory {
        match std::fs::metadata(cwd) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => {
                let result = failed_launch(
                    request,
                    started_at,
                    started_mono,
                    LaunchFailureKind::InvalidWorkingDirectory,
                    format!("working directory is not a directory: {}", cwd.display()),
                    warnings,
                );
                return no_obs_run(result, "process did not start");
            }
            Err(err) => {
                let result = failed_launch(
                    request,
                    started_at,
                    started_mono,
                    LaunchFailureKind::InvalidWorkingDirectory,
                    format!("invalid working directory '{}': {err}", cwd.display()),
                    warnings,
                );
                return no_obs_run(result, "process did not start");
            }
        }
    }

    // 2. Install signal forwarders (SIGINT/SIGTERM) before spawning child so
    //    an early Ctrl-C is not missed.
    let signal_guard = if request.forward_signals {
        match SignalGuard::install() {
            Ok(guard) => Some(guard),
            Err(err) => {
                let result = failed_supervisor(
                    request,
                    started_at,
                    started_mono,
                    None,
                    SupervisorFailureKind::SignalSetup,
                    format!("failed to install signal handlers: {err}"),
                    warnings,
                );
                return no_obs_run(result, "supervisor failed before launch");
            }
        }
    } else {
        None
    };

    // 3. Build and spawn command directly in its own process group.
    let mut cmd = launcher::build_command(request);
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(err) => {
            let kind = launcher::classify_spawn_error(&request.program, &err);
            let result = failed_launch(
                request,
                started_at,
                started_mono,
                kind,
                err.to_string(),
                warnings,
            );
            return no_obs_run(result, "process did not start");
        }
    };

    let pid = child.id() as libc::pid_t;
    let pgid = pid; // Created with CommandExt::process_group(0).

    if let Some(ref ev) = events {
        ev.emit(EventKind::ProcessStarted {
            pid: pid as u32,
            pgid: pgid as u32,
        });
    }

    let (stdout_pipe, stderr_pipe) = match (child.stdout.take(), child.stderr.take()) {
        (Some(out), Some(err)) => (out, err),
        _ => {
            let _ = send_process_group_signal(pgid, libc::SIGKILL);
            let _ = wait_until_reaped(pid);
            let result = failed_supervisor(
                request,
                started_at,
                started_mono,
                Some(pid as u32),
                SupervisorFailureKind::PipeIo,
                "spawned child did not expose stdout/stderr pipes".to_owned(),
                warnings,
            );
            return no_obs_run(result, "supervisor failed before observing");
        }
    };

    // Drop `Child` handle now that we own its pipes and PID. Rust's `Child`
    // `Drop` does not wait or kill; `wait4` below is the single reap path.
    drop(child);

    // 3b. Start optional best-effort /proc descendant observer.
    let proc_observer = observe
        .sampling_interval
        .and_then(|interval| ProcObserver::start(pid as u32, interval, started_mono, events.clone()));

    // 4. Start concurrent fixed-chunk drainers for stdout and stderr.
    let (err_tx, err_rx) = mpsc::channel::<StreamError>();
    let combined_budget = match request.output.limit {
        OutputLimit::CombinedBytes(max) => Some(Arc::new(AtomicU64::new(max))),
        _ => None,
    };

    let stdout_handle = spawn_stream_drainer(
        StreamKind::Stdout,
        stdout_pipe,
        sinks.stdout,
        request.output,
        combined_budget.clone(),
        err_tx.clone(),
    );
    let stderr_handle = spawn_stream_drainer(
        StreamKind::Stderr,
        stderr_pipe,
        sinks.stderr,
        request.output,
        combined_budget,
        err_tx,
    );

    // 5. Coordinator loop: poll wait4(WNOHANG), timeout, forwarded signals, and
    //    stream errors on one thread so `kill(-pgid, ...)` can never race past
    //    reaping `pid`.
    let mut termination = TerminationState::Running;
    let mut stream_failure: Option<StreamError> = None;
    let mut poll_interval = Duration::from_millis(1);
    let max_poll = Duration::from_millis(10);

    let reaped = loop {
        // Always check for stream I/O failure first (non-blocking).
        if stream_failure.is_none()
            && let Ok(serr) = err_rx.try_recv()
        {
            stream_failure = Some(serr);
            if matches!(termination, TerminationState::Running) {
                let _ = send_process_group_signal(pgid, libc::SIGTERM);
                termination = TerminationState::Stopping {
                    reason: StopReason::StreamError,
                    signal_sent: libc::SIGTERM,
                    grace_deadline: Instant::now() + request.grace_period,
                    escalated_to_kill: false,
                };
            }
        }

        // Check for forwarded external signals (SIGINT / SIGTERM).
        if let Some(ref guard) = signal_guard
            && let Some(sig) = guard.try_recv()
        {
            match termination {
                TerminationState::Running => {
                    let _ = send_process_group_signal(pgid, sig);
                    termination = TerminationState::Stopping {
                        reason: StopReason::Interrupted { signal: sig },
                        signal_sent: sig,
                        grace_deadline: Instant::now() + request.grace_period,
                        escalated_to_kill: false,
                    };
                }
                TerminationState::Stopping {
                    escalated_to_kill: false,
                    ..
                } => {
                    // Second termination signal escalates immediately to SIGKILL.
                    let _ = send_process_group_signal(pgid, libc::SIGKILL);
                    termination.mark_escalated();
                }
                TerminationState::Stopping {
                    escalated_to_kill: true,
                    ..
                } => {}
            }
        }

        // Check timeout policy if still running normally.
        if matches!(termination, TerminationState::Running)
            && let Some(timeout) = request.timeout
            && started_mono.elapsed() >= timeout
        {
            let _ = send_process_group_signal(pgid, libc::SIGTERM);
            termination = TerminationState::Stopping {
                reason: StopReason::TimedOut,
                signal_sent: libc::SIGTERM,
                grace_deadline: Instant::now() + request.grace_period,
                escalated_to_kill: false,
            };
        }

        // Single authoritative wait/reap call.
        match try_wait4(pid) {
            Ok(Some(reaped)) => break Ok(reaped),
            Ok(None) => {}
            Err(err) => break Err(err),
        }

        // Escalate to SIGKILL once grace period expires (only while unreaped).
        if let TerminationState::Stopping {
            grace_deadline,
            escalated_to_kill,
            ..
        } = &mut termination
            && !*escalated_to_kill
            && Instant::now() >= *grace_deadline
        {
            let _ = send_process_group_signal(pgid, libc::SIGKILL);
            *escalated_to_kill = true;
        }

        std::thread::sleep(poll_interval);
        poll_interval = (poll_interval * 2).min(max_poll);
    };

    // Stop /proc observer cleanly right after child is reaped.
    let observer_output: ObserverOutput = match proc_observer {
        Some(obs) => obs.finish(),
        None => ObserverOutput {
            summary: ProcessObservationSummary::unavailable(
                Some(pid as u32),
                if observe.sampling_interval.is_none() {
                    "process sampling disabled"
                } else {
                    "/proc unavailable"
                },
            ),
            sampled_total_rss_peak_bytes: None,
            sampled_process_count_max: None,
        },
    };

    // Wait for both pipe drainers to finish flushing.
    let stdout_res = join_drainer(stdout_handle, StreamKind::Stdout, &mut warnings);
    let stderr_res = join_drainer(stderr_handle, StreamKind::Stderr, &mut warnings);

    let ended_at = Utc::now();
    let duration_ns = elapsed_ns(started_mono);

    if matches!(
        termination,
        TerminationState::Stopping {
            escalated_to_kill: true,
            ..
        }
    ) {
        warnings.push(
            "process group did not exit within grace period; escalated to SIGKILL (detached sessions/groups may escape cleanup)"
                .to_owned(),
        );
    }

    if stdout_res.tee_broken_pipe {
        warnings.push("stdout terminal tee stopped after BrokenPipe; capture continued".to_owned());
    }
    if stderr_res.tee_broken_pipe {
        warnings.push("stderr terminal tee stopped after BrokenPipe; capture continued".to_owned());
    }

    let (outcome, root_resources) = match (reaped, stream_failure, termination) {
        (Err(wait_err), _, _) => (
            ExecutionOutcome::SupervisorFailed {
                reason: SupervisorFailureKind::WaitFailed,
                message: format!("wait4 failed for pid {pid}: {wait_err}"),
            },
            RootResourceSummary::unavailable("wait4 failed"),
        ),
        (Ok(r), Some(serr), _) => (
            ExecutionOutcome::SupervisorFailed {
                reason: serr.kind,
                message: serr.message,
            },
            r.resources,
        ),
        (
            Ok(r),
            None,
            TerminationState::Stopping {
                reason: StopReason::TimedOut,
                signal_sent,
                escalated_to_kill,
                ..
            },
        ) => (
            ExecutionOutcome::TimedOut {
                signal_sent,
                escalated_to_kill,
            },
            r.resources,
        ),
        (
            Ok(r),
            None,
            TerminationState::Stopping {
                reason: StopReason::Interrupted { signal },
                escalated_to_kill,
                ..
            },
        ) => (
            ExecutionOutcome::Interrupted {
                signal,
                escalated_to_kill,
            },
            r.resources,
        ),
        (Ok(r), None, _) => {
            let outcome = match r.outcome {
                ReapedOutcome::Exited(code) => ExecutionOutcome::Exited { code },
                ReapedOutcome::Signaled {
                    signal,
                    core_dumped,
                } => ExecutionOutcome::Signaled {
                    signal,
                    core_dumped,
                },
            };
            (outcome, r.resources)
        }
    };

    if let Some(ref ev) = events {
        match &outcome {
            ExecutionOutcome::Exited { code } => ev.emit(EventKind::ProcessExited {
                pid: pid as u32,
                exit_code: Some(*code),
                signal: None,
            }),
            ExecutionOutcome::Signaled { signal, .. } => ev.emit(EventKind::ProcessExited {
                pid: pid as u32,
                exit_code: None,
                signal: Some(*signal),
            }),
            ExecutionOutcome::TimedOut {
                signal_sent,
                escalated_to_kill,
            } => ev.emit(EventKind::ExecutionTimedOut {
                signal_sent: *signal_sent,
                escalated_to_kill: *escalated_to_kill,
            }),
            ExecutionOutcome::Interrupted {
                signal,
                escalated_to_kill,
            } => ev.emit(EventKind::SignalForwarded {
                signal: *signal,
                pgid: pgid as u32,
                escalated_to_kill: *escalated_to_kill,
            }),
            ExecutionOutcome::LaunchFailed { message, .. }
            | ExecutionOutcome::SupervisorFailed { message, .. } => {
                ev.emit(EventKind::CaptureFailed {
                    message: message.clone(),
                });
            }
        }
    }

    drop(signal_guard);

    let result = ExecutionResult {
        id: request.id,
        outcome,
        timing: TimingRecord {
            started_at,
            ended_at,
            duration_ns,
        },
        root_pid: Some(pid as u32),
        stdout: stdout_res,
        stderr: stderr_res,
        root_resources,
        warnings,
    };

    SupervisedRun {
        result,
        process_observation: observer_output.summary,
        sampled_total_rss_peak_bytes: observer_output.sampled_total_rss_peak_bytes,
        sampled_process_count_max: observer_output.sampled_process_count_max,
    }
}

fn no_obs_run(result: ExecutionResult, reason: &str) -> SupervisedRun {
    let root_pid = result.root_pid;
    SupervisedRun {
        result,
        process_observation: ProcessObservationSummary::unavailable(root_pid, reason),
        sampled_total_rss_peak_bytes: None,
        sampled_process_count_max: None,
    }
}

enum TerminationState {
    Running,
    Stopping {
        reason: StopReason,
        signal_sent: i32,
        grace_deadline: Instant,
        escalated_to_kill: bool,
    },
}

impl TerminationState {
    fn mark_escalated(&mut self) {
        if let Self::Stopping {
            escalated_to_kill, ..
        } = self
        {
            *escalated_to_kill = true;
        }
    }
}

enum StopReason {
    TimedOut,
    Interrupted { signal: i32 },
    StreamError,
}

fn wait_until_reaped(pid: libc::pid_t) -> io::Result<()> {
    loop {
        match try_wait4(pid)? {
            Some(_) => return Ok(()),
            None => std::thread::sleep(Duration::from_millis(2)),
        }
    }
}

fn join_drainer(
    handle: std::thread::JoinHandle<StreamCaptureResult>,
    kind: StreamKind,
    warnings: &mut Vec<String>,
) -> StreamCaptureResult {
    match handle.join() {
        Ok(res) => res,
        Err(_) => {
            warnings.push(format!("{kind} drainer thread panicked"));
            StreamCaptureResult {
                captured: false,
                observed_bytes: 0,
                stored_bytes: 0,
                truncated: false,
                tee_broken_pipe: false,
            }
        }
    }
}

fn failed_launch(
    request: &ExecutionRequest,
    started_at: chrono::DateTime<Utc>,
    started_mono: Instant,
    kind: LaunchFailureKind,
    message: String,
    warnings: Vec<String>,
) -> ExecutionResult {
    ExecutionResult {
        id: request.id,
        outcome: ExecutionOutcome::LaunchFailed { reason: kind, message },
        timing: TimingRecord {
            started_at,
            ended_at: Utc::now(),
            duration_ns: elapsed_ns(started_mono),
        },
        root_pid: None,
        stdout: empty_stream_result(request.output.capture),
        stderr: empty_stream_result(request.output.capture),
        root_resources: RootResourceSummary::unavailable("process did not start"),
        warnings,
    }
}

fn failed_supervisor(
    request: &ExecutionRequest,
    started_at: chrono::DateTime<Utc>,
    started_mono: Instant,
    root_pid: Option<u32>,
    kind: SupervisorFailureKind,
    message: String,
    warnings: Vec<String>,
) -> ExecutionResult {
    ExecutionResult {
        id: request.id,
        outcome: ExecutionOutcome::SupervisorFailed { reason: kind, message },
        timing: TimingRecord {
            started_at,
            ended_at: Utc::now(),
            duration_ns: elapsed_ns(started_mono),
        },
        root_pid,
        stdout: empty_stream_result(request.output.capture),
        stderr: empty_stream_result(request.output.capture),
        root_resources: RootResourceSummary::unavailable("supervisor failed before reap"),
        warnings,
    }
}

fn empty_stream_result(captured: bool) -> StreamCaptureResult {
    StreamCaptureResult {
        captured,
        observed_bytes: 0,
        stored_bytes: 0,
        truncated: false,
        tee_broken_pipe: false,
    }
}

fn elapsed_ns(started_mono: Instant) -> u64 {
    started_mono.elapsed().as_nanos().min(u64::MAX as u128) as u64
}
