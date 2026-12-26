use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, Write};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use capsule_core::error::{LaunchFailureKind, SupervisorFailureKind, exit_code_for_outcome};
use capsule_core::execution::{
    EnvironmentPolicy, ExecutionId, ExecutionOutcome, ExecutionRequest, OutputLimit, OutputPolicy,
};
use capsule_supervisor::{StreamSinks, run_supervised};

#[derive(Clone, Default)]
struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

impl SharedBuffer {
    fn bytes(&self) -> Vec<u8> {
        self.0.lock().unwrap().clone()
    }
}

impl Write for SharedBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::StorageFull, "simulated disk full"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn base_request(program: &str, args: Vec<&str>) -> ExecutionRequest {
    ExecutionRequest {
        id: ExecutionId::new_v4().unwrap(),
        program: OsString::from(program),
        args: args.into_iter().map(OsString::from).collect(),
        working_directory: None,
        environment: EnvironmentPolicy::Inherit,
        timeout: None,
        grace_period: Duration::from_millis(500),
        output: OutputPolicy {
            capture: true,
            tee_stdout: false,
            tee_stderr: false,
            limit: OutputLimit::Unlimited,
        },
        label: None,
        tags: BTreeMap::new(),
        forward_signals: false,
    }
}

fn buffered_sinks() -> (StreamSinks, SharedBuffer, SharedBuffer) {
    let out = SharedBuffer::default();
    let err = SharedBuffer::default();
    let sinks = StreamSinks {
        stdout: Some(Box::new(out.clone())),
        stderr: Some(Box::new(err.clone())),
    };
    (sinks, out, err)
}

#[test]
fn exits_zero_and_nonzero_with_rusage() {
    let req = base_request("sh", vec!["-c", "exit 0"]);
    let (sinks, _, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert_eq!(res.outcome, ExecutionOutcome::Exited { code: 0 });
    assert_eq!(exit_code_for_outcome(&res.outcome), 0);
    assert!(res.root_pid.is_some());
    assert_eq!(res.root_resources.source, "wait4(rusage)");
    assert!(res.root_resources.peak_rss_bytes.is_some());

    for code in [1, 42, 127] {
        let req = base_request("sh", vec!["-c", &format!("exit {code}")]);
        let (sinks, _, _) = buffered_sinks();
        let res = run_supervised(&req, sinks);
        assert_eq!(res.outcome, ExecutionOutcome::Exited { code });
        assert_eq!(exit_code_for_outcome(&res.outcome), code as u8);
    }
}

#[test]
fn distinguishes_launch_failures() {
    let req = base_request("/definitely/missing/capsule-binary-xyz", vec![]);
    let (sinks, _, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert!(matches!(
        res.outcome,
        ExecutionOutcome::LaunchFailed {
            reason: LaunchFailureKind::NotFound,
            ..
        }
    ));
    assert_eq!(exit_code_for_outcome(&res.outcome), 127);

    // Non-executable file -> PermissionDenied (126).
    let dir = tempfile::tempdir().unwrap();
    let non_exec = dir.path().join("not-exec.sh");
    std::fs::write(&non_exec, "#!/bin/sh\necho hi\n").unwrap();
    std::fs::set_permissions(&non_exec, std::fs::Permissions::from_mode(0o644)).unwrap();

    let req = base_request(non_exec.to_str().unwrap(), vec![]);
    let (sinks, _, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert!(matches!(
        res.outcome,
        ExecutionOutcome::LaunchFailed {
            reason: LaunchFailureKind::PermissionDenied,
            ..
        }
    ));
    assert_eq!(exit_code_for_outcome(&res.outcome), 126);

    // Missing cwd -> InvalidWorkingDirectory (125).
    let mut req = base_request("true", vec![]);
    req.working_directory = Some(PathBuf::from("/definitely/missing/capsule-dir-xyz"));
    let (sinks, _, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert!(matches!(
        res.outcome,
        ExecutionOutcome::LaunchFailed {
            reason: LaunchFailureKind::InvalidWorkingDirectory,
            ..
        }
    ));
    assert_eq!(exit_code_for_outcome(&res.outcome), 125);

    // File as cwd -> InvalidWorkingDirectory (125).
    let mut req = base_request("true", vec![]);
    req.working_directory = Some(non_exec);
    let (sinks, _, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert!(matches!(
        res.outcome,
        ExecutionOutcome::LaunchFailed {
            reason: LaunchFailureKind::InvalidWorkingDirectory,
            ..
        }
    ));
}

#[test]
fn preserves_exact_arguments_including_non_utf8() {
    let mut req = base_request("python3", vec![]);
    let non_utf8 = OsString::from_vec(vec![b'x', 0xff, 0xfe, b'y']);
    req.args = vec![
        OsString::from("-c"),
        OsString::from(
            "import sys; sys.stdout.buffer.write(b'\\x00'.join(a.encode('utf-8','surrogateescape') for a in sys.argv[1:]))",
        ),
        OsString::from("with spaces"),
        OsString::from("'quoted' \"double\""),
        OsString::from("héllo 🚀"),
        OsString::from(""),
        OsString::from("--leading-dash"),
        OsString::from("-"),
        non_utf8,
    ];

    let (sinks, out, err) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert_eq!(res.outcome, ExecutionOutcome::Exited { code: 0 });
    assert!(err.bytes().is_empty());

    let expected: Vec<u8> = [
        b"with spaces".as_slice(),
        b"'quoted' \"double\"".as_slice(),
        "héllo 🚀".as_bytes(),
        b"".as_slice(),
        b"--leading-dash".as_slice(),
        b"-".as_slice(),
        &[b'x', 0xff, 0xfe, b'y'],
    ]
    .join(&0u8);
    assert_eq!(out.bytes(), expected);
}

#[test]
fn respects_environment_policies() {
    let mut vars = BTreeMap::new();
    vars.insert(OsString::from("CAPSULE_TEST_A"), OsString::from("alpha"));

    // ClearWith: only CAPSULE_TEST_A should exist.
    let mut req = base_request("env", vec![]);
    req.environment = EnvironmentPolicy::ClearWith(vars.clone());
    let (sinks, out, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert_eq!(res.outcome, ExecutionOutcome::Exited { code: 0 });
    assert_eq!(String::from_utf8(out.bytes()).unwrap(), "CAPSULE_TEST_A=alpha\n");

    // Clear: empty env.
    let mut req = base_request("/usr/bin/env", vec![]);
    req.environment = EnvironmentPolicy::Clear;
    let (sinks, out, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert_eq!(res.outcome, ExecutionOutcome::Exited { code: 0 });
    assert!(out.bytes().is_empty());

    // Overlay: retains PATH and adds CAPSULE_TEST_A.
    let mut req = base_request("sh", vec!["-c", "printf '%s:%s' \"$CAPSULE_TEST_A\" \"${PATH:+ok}\""]);
    req.environment = EnvironmentPolicy::Overlay(vars);
    let (sinks, out, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert_eq!(res.outcome, ExecutionOutcome::Exited { code: 0 });
    assert_eq!(out.bytes(), b"alpha:ok");
}

#[test]
fn drains_large_concurrent_stdout_and_stderr_without_deadlock() {
    let script = r#"
import sys
chunk = b'A' * 32768
err_chunk = b'B' * 32768
for _ in range(16):
    sys.stdout.buffer.write(chunk)
    sys.stdout.buffer.flush()
    sys.stderr.buffer.write(err_chunk)
    sys.stderr.buffer.flush()
"#;
    let mut req = base_request("python3", vec!["-c", script]);
    req.timeout = Some(Duration::from_secs(10));
    let (sinks, out, err) = buffered_sinks();
    let res = run_supervised(&req, sinks);

    assert_eq!(res.outcome, ExecutionOutcome::Exited { code: 0 });
    assert_eq!(res.stdout.observed_bytes, 524_288);
    assert_eq!(res.stdout.stored_bytes, 524_288);
    assert!(!res.stdout.truncated);
    assert_eq!(out.bytes().len(), 524_288);

    assert_eq!(res.stderr.observed_bytes, 524_288);
    assert_eq!(res.stderr.stored_bytes, 524_288);
    assert!(!res.stderr.truncated);
    assert_eq!(err.bytes().len(), 524_288);
}

#[test]
fn preserves_binary_and_nul_bytes() {
    let script = "import sys; sys.stdout.buffer.write(bytes(range(256)) * 4)";
    let req = base_request("python3", vec!["-c", script]);
    let (sinks, out, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);

    assert_eq!(res.outcome, ExecutionOutcome::Exited { code: 0 });
    let expected: Vec<u8> = (0u8..=255).cycle().take(1024).collect();
    assert_eq!(out.bytes(), expected);
}

#[test]
fn output_limits_truncate_without_deadlocking_child() {
    // Per-stream limit: child writes 200 KiB to each stream, cap is 1024 bytes each.
    let script = r#"
import sys
for _ in range(100):
    sys.stdout.buffer.write(b'O' * 2048)
    sys.stderr.buffer.write(b'E' * 2048)
"#;
    let mut req = base_request("python3", vec!["-c", script]);
    req.output.limit = OutputLimit::PerStreamBytes(1024);
    req.timeout = Some(Duration::from_secs(10));
    let (sinks, out, err) = buffered_sinks();
    let res = run_supervised(&req, sinks);

    assert_eq!(res.outcome, ExecutionOutcome::Exited { code: 0 });
    assert_eq!(res.stdout.observed_bytes, 204_800);
    assert_eq!(res.stdout.stored_bytes, 1024);
    assert!(res.stdout.truncated);
    assert_eq!(out.bytes().len(), 1024);
    assert_eq!(res.stderr.observed_bytes, 204_800);
    assert_eq!(res.stderr.stored_bytes, 1024);
    assert!(res.stderr.truncated);
    assert_eq!(err.bytes().len(), 1024);

    // Combined limit across both streams.
    let mut req = base_request("python3", vec!["-c", script]);
    req.output.limit = OutputLimit::CombinedBytes(1500);
    req.timeout = Some(Duration::from_secs(10));
    let (sinks, out, err) = buffered_sinks();
    let res = run_supervised(&req, sinks);

    assert_eq!(res.outcome, ExecutionOutcome::Exited { code: 0 });
    assert_eq!(res.stdout.stored_bytes + res.stderr.stored_bytes, 1500);
    assert_eq!(out.bytes().len() + err.bytes().len(), 1500);
    assert!(res.stdout.truncated || res.stderr.truncated);
}

#[test]
fn timeout_handles_graceful_sigterm_and_sigkill_escalation() {
    // Graceful SIGTERM handler.
    let mut req = base_request(
        "sh",
        vec!["-c", "trap 'echo caught; exit 0' TERM; sleep 10"],
    );
    req.timeout = Some(Duration::from_millis(150));
    req.grace_period = Duration::from_secs(2);
    let (sinks, out, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert_eq!(
        res.outcome,
        ExecutionOutcome::TimedOut {
            signal_sent: libc::SIGTERM,
            escalated_to_kill: false,
        }
    );
    assert_eq!(exit_code_for_outcome(&res.outcome), 124);
    assert_eq!(out.bytes(), b"caught\n");

    // Ignores SIGTERM -> escalates to SIGKILL.
    let mut req = base_request(
        "sh",
        vec!["-c", "trap '' TERM; sleep 10"],
    );
    req.timeout = Some(Duration::from_millis(150));
    req.grace_period = Duration::from_millis(200);
    let (sinks, _, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert_eq!(
        res.outcome,
        ExecutionOutcome::TimedOut {
            signal_sent: libc::SIGTERM,
            escalated_to_kill: true,
        }
    );
    assert_eq!(exit_code_for_outcome(&res.outcome), 124);
    assert!(!res.warnings.is_empty());
}

#[test]
fn timeout_terminates_descendant_in_process_group() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("child.pid");
    let script = format!("sleep 30 & echo $! > '{}' ; wait", pid_file.display());

    let mut req = base_request("sh", vec!["-c", &script]);
    req.timeout = Some(Duration::from_millis(250));
    req.grace_period = Duration::from_millis(500);
    let (sinks, _, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert!(matches!(res.outcome, ExecutionOutcome::TimedOut { .. }));

    let child_pid: libc::pid_t = std::fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();

    // Give the kernel a brief moment to clean up the killed descendant.
    // Under some container/sandbox PID 1 processes, a terminated orphan may
    // briefly remain as a zombie (`State: Z`) awaiting reaping.
    let mut alive = true;
    let mut last_state = String::new();
    for _ in 0..20 {
        let rc = unsafe { libc::kill(child_pid, 0) };
        if rc == -1 && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
            alive = false;
            break;
        }
        if let Ok(status) = std::fs::read_to_string(format!("/proc/{child_pid}/status")) {
            if let Some(state_line) = status.lines().find(|l| l.starts_with("State:")) {
                last_state = state_line.to_owned();
                if state_line.contains("Z (zombie)") {
                    alive = false;
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(
        !alive,
        "descendant pid {child_pid} should not still be alive (last state: {last_state})"
    );
}

#[test]
fn records_signal_termination() {
    let req = base_request("sh", vec!["-c", "kill -9 $$"]);
    let (sinks, _, _) = buffered_sinks();
    let res = run_supervised(&req, sinks);
    assert!(matches!(
        res.outcome,
        ExecutionOutcome::Signaled {
            signal: libc::SIGKILL,
            ..
        }
    ));
    assert_eq!(exit_code_for_outcome(&res.outcome), 128 + libc::SIGKILL as u8);
}

#[test]
fn sink_write_error_triggers_supervisor_failure_and_cleanup() {
    let mut req = base_request(
        "python3",
        vec![
            "-c",
            "import sys, time\nsys.stdout.write('hello\\n'); sys.stdout.flush()\ntime.sleep(10)",
        ],
    );
    req.grace_period = Duration::from_millis(300);
    let sinks = StreamSinks {
        stdout: Some(Box::new(FailingWriter)),
        stderr: None,
    };
    let res = run_supervised(&req, sinks);
    assert!(matches!(
        res.outcome,
        ExecutionOutcome::SupervisorFailed {
            reason: SupervisorFailureKind::OutputWrite,
            ..
        }
    ));
    assert_eq!(exit_code_for_outcome(&res.outcome), 70);
}

#[test]
fn proc_observer_samples_root_and_visible_child() {
    use capsule_supervisor::{ObserveOptions, run_supervised_full};

    let mut req = base_request("sh", vec!["-c", "sleep 0.35 & wait"]);
    req.timeout = Some(Duration::from_secs(5));
    let (sinks, _, _) = buffered_sinks();
    let run = run_supervised_full(
        &req,
        sinks,
        ObserveOptions {
            sampling_interval: Some(Duration::from_millis(50)),
            events: None,
        },
    );

    assert_eq!(run.result.outcome, ExecutionOutcome::Exited { code: 0 });
    assert_eq!(run.process_observation.mode, "sampled_best_effort");
    assert!(run.process_observation.sample_count >= 1);
    assert!(
        run.process_observation.observed_processes.len() >= 2,
        "expected root shell + sleep child, got {:?}",
        run.process_observation.observed_processes
    );
    assert!(run.sampled_process_count_max.unwrap_or(0) >= 2);
}
