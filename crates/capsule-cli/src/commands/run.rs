//! Implementation of `capsule run` with full artifact staging, streaming SHA-256,
//! bounded `events.jsonl`, context collection, `/proc` sampling, and SQLite indexing.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use capsule_core::artifact::{
    ArtifactMeta, ArtifactStaging, ArtifactState, HashingWriter, Manifest, OutputManifest,
    PartialManifest, StreamManifest,
};
use capsule_core::config::CapsuleConfig;
use capsule_core::context::{
    RedactedCommand, collect_environment_metadata, collect_git_context, collect_host_context,
    redact_arguments, resolve_executable,
};
use capsule_core::error::{CapsuleError, EXIT_INTERNAL_ERROR, exit_code_for_outcome};
use capsule_core::events::{EventKind, EventLogWriter};
use capsule_core::execution::{
    EnvironmentPolicy, ExecutionId, ExecutionOutcome, ExecutionRequest, OutputLimit, OutputPolicy,
};
use capsule_core::os_bytes::EncodedOsBytes;
use capsule_core::paths::{STDERR_FILENAME, STDOUT_FILENAME, XdgPaths};
use capsule_core::process::ResourceRecord;
use capsule_core::storage::ExecutionIndex;
use capsule_core::workspace::{
    DEFAULT_MAX_WORKSPACE_ENTRIES, diff_snapshots, snapshot_workspace,
};
use capsule_core::{PRODUCER_NAME, PRODUCER_VERSION, SCHEMA_VERSION};
use capsule_supervisor::{ObserveOptions, StreamSinks, is_interactive_tty, run_supervised_full};
use chrono::Utc;
use regex::Regex;
use serde::Serialize;

use crate::cli::{OutputFormat, RunArgs};

#[derive(Serialize)]
struct JsonRunReport<'a> {
    schema_version: &'static str,
    producer: &'static str,
    producer_version: &'static str,
    execution_id: String,
    artifact_dir: Option<String>,
    artifact_state: Option<ArtifactState>,
    mapped_exit_code: u8,
    result: &'a capsule_core::execution::ExecutionResult,
}

pub fn execute(args: RunArgs) -> ExitCode {
    let paths = XdgPaths::from_env();
    let cfg = paths
        .as_ref()
        .and_then(|p| CapsuleConfig::load(p).ok())
        .unwrap_or_default();

    let format = args.format.unwrap_or_else(|| {
        if cfg.default_format == "json" {
            OutputFormat::Json
        } else {
            OutputFormat::Text
        }
    });

    let (result, artifact_dir, artifact_state) = match execute_capture_inner(&args, &cfg, &paths, format) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("capsule: error: {err}");
            return ExitCode::from(EXIT_INTERNAL_ERROR);
        }
    };

    let exit_code = exit_code_for_outcome(&result.outcome);

    match format {
        OutputFormat::Json => {
            let report = JsonRunReport {
                schema_version: SCHEMA_VERSION,
                producer: PRODUCER_NAME,
                producer_version: PRODUCER_VERSION,
                execution_id: result.id.to_string(),
                artifact_dir: artifact_dir.map(|p| p.to_string_lossy().into_owned()),
                artifact_state,
                mapped_exit_code: exit_code,
                result: &result,
            };
            match serde_json::to_string_pretty(&report) {
                Ok(json) => println!("{json}"),
                Err(err) => {
                    eprintln!("capsule: error: failed to serialize JSON report: {err}");
                    return ExitCode::from(EXIT_INTERNAL_ERROR);
                }
            }
        }
        OutputFormat::Text => {
            emit_text_diagnostics(&result.outcome, &result.warnings);
        }
    }

    ExitCode::from(exit_code)
}

/// Executes and persists a single supervised run (reused by `capsule repeat`).
pub fn execute_capture(
    args: &RunArgs,
) -> Result<(capsule_core::execution::ExecutionResult, Option<PathBuf>), CapsuleError> {
    let paths = XdgPaths::from_env();
    let cfg = paths
        .as_ref()
        .and_then(|p| CapsuleConfig::load(p).ok())
        .unwrap_or_default();
    let (result, dir, _) = execute_capture_inner(args, &cfg, &paths, OutputFormat::Json)?;
    Ok((result, dir))
}

fn execute_capture_inner(
    args: &RunArgs,
    cfg: &CapsuleConfig,
    paths: &Option<XdgPaths>,
    format: OutputFormat,
) -> Result<(capsule_core::execution::ExecutionResult, Option<PathBuf>, Option<ArtifactState>), CapsuleError> {
    let (request, custom_patterns, sampling_interval, git_enabled) =
        build_request(args, cfg, format)?;

    if format != OutputFormat::Json && is_interactive_tty() {
        eprintln!(
            "capsule: notice: interactive TTY detected; V1 captures piped non-interactive commands and does not record a PTY"
        );
    }

    let effective_cwd: PathBuf = request
        .working_directory
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));

    // Collect pre-execution context (never leaks unallowed env values or secrets).
    let (redacted_argv, redacted_arg_indices) = redact_arguments(&request.args, &custom_patterns);
    let resolved_exe = resolve_executable(&request.program).map(|p| EncodedOsBytes::from_os_str(p.as_os_str()));
    let command_meta = RedactedCommand {
        executable_requested: EncodedOsBytes::from_os_str(&request.program),
        executable_resolved: resolved_exe,
        argv: redacted_argv,
        redacted_arg_indices,
        working_directory: EncodedOsBytes::from_os_str(effective_cwd.as_os_str()),
    };

    let persist = !args.no_persist && paths.is_some();
    let stdout_digest: Arc<Mutex<Option<(String, u64)>>> = Arc::new(Mutex::new(None));
    let stderr_digest: Arc<Mutex<Option<(String, u64)>>> = Arc::new(Mutex::new(None));

    // Create sibling staging directory `executions/.tmp-<uuid>/` if persisting.
    let mut staging: Option<ArtifactStaging> = None;
    let mut event_writer: Option<EventLogWriter> = None;
    let mut sinks = StreamSinks::none();
    let started_mono = Instant::now();

    if persist && let Some(xdg) = paths {
        let partial = PartialManifest {
            schema_version: SCHEMA_VERSION.to_owned(),
            producer: PRODUCER_NAME.to_owned(),
            producer_version: PRODUCER_VERSION.to_owned(),
            execution_id: request.id,
            started_at: Utc::now(),
            state: ArtifactState::Incomplete,
            command: command_meta.clone(),
            label: request.label.clone(),
            tags: request.tags.clone(),
        };
        match ArtifactStaging::create(xdg, request.id, &partial) {
            Ok(st) => {
                if let Ok(ev) = EventLogWriter::create(&st.events_path(), started_mono) {
                    event_writer = Some(ev);
                }
                if request.output.capture {
                    match st.create_stream_file(STDOUT_FILENAME) {
                        Ok(f) => {
                            sinks.stdout = Some(Box::new(HashingWriter::new(
                                f,
                                stdout_digest.clone(),
                            )));
                        }
                        Err(err) => {
                            eprintln!("capsule: warning: failed opening stdout.raw: {err}");
                        }
                    }
                    match st.create_stream_file(STDERR_FILENAME) {
                        Ok(f) => {
                            sinks.stderr = Some(Box::new(HashingWriter::new(
                                f,
                                stderr_digest.clone(),
                            )));
                        }
                        Err(err) => {
                            eprintln!("capsule: warning: failed opening stderr.raw: {err}");
                        }
                    }
                }
                staging = Some(st);
            }
            Err(err) => {
                eprintln!("capsule: warning: failed creating artifact staging dir: {err}");
            }
        }
    }

    let host_data_dir = paths
        .as_ref()
        .map(|p| p.data_dir.clone())
        .unwrap_or_else(|| PathBuf::from("."));
    let host_ctx = collect_host_context(&host_data_dir);

    let mut env_allowlist = cfg.env_allowlist.clone();
    for item in &args.env_allow {
        if !env_allowlist.contains(item) {
            env_allowlist.push(item.clone());
        }
    }
    let env_meta =
        collect_environment_metadata(&request.environment, &env_allowlist, &custom_patterns);

    let git_ctx = if git_enabled {
        collect_git_context(&effective_cwd)
    } else {
        None
    };

    let ws_enabled = cfg.workspace_snapshot && !args.no_workspace && staging.is_some();
    let mut ws_ignores = cfg.workspace_ignores.clone();
    ws_ignores.extend(args.workspace_ignore.iter().cloned());
    let ws_before = ws_enabled
        .then(|| snapshot_workspace(&effective_cwd, &ws_ignores, DEFAULT_MAX_WORKSPACE_ENTRIES));

    let observe = ObserveOptions {
        sampling_interval,
        events: event_writer.as_ref().map(EventLogWriter::emitter),
    };

    let run = run_supervised_full(&request, sinks, observe);

    let ws_summary = ws_before.map(|before| {
        let after = snapshot_workspace(&effective_cwd, &ws_ignores, DEFAULT_MAX_WORKSPACE_ENTRIES);
        diff_snapshots(&effective_cwd, &before, &after)
    });

    // Finalize artifact atomically if staging succeeded.
    let mut artifact_dir_out: Option<PathBuf> = None;
    let mut artifact_state_out: Option<ArtifactState> = None;

    if let Some(st) = staging {
        let stdout_sha = stdout_digest.lock().ok().and_then(|g| g.as_ref().map(|(h, _)| h.clone()));
        let stderr_sha = stderr_digest.lock().ok().and_then(|g| g.as_ref().map(|(h, _)| h.clone()));

        if let Some(ref ev) = event_writer {
            ev.emit(EventKind::StdoutSummary {
                observed_bytes: run.result.stdout.observed_bytes,
                stored_bytes: run.result.stdout.stored_bytes,
                truncated: run.result.stdout.truncated,
                sha256: stdout_sha.clone(),
            });
            ev.emit(EventKind::StderrSummary {
                observed_bytes: run.result.stderr.observed_bytes,
                stored_bytes: run.result.stderr.stored_bytes,
                truncated: run.result.stderr.truncated,
                sha256: stderr_sha.clone(),
            });
        }

        let mut reasons = Vec::new();
        let mut warnings = run.result.warnings.clone();
        let mut limitations = vec![
            "Command-level evidence only; not a syscall trace or deterministic replay.".to_owned(),
            "Stdout and stderr are separate pipes; cross-stream byte ordering is not guaranteed."
                .to_owned(),
            run.process_observation.completeness_note.clone(),
            run.result.root_resources.coverage_note.clone(),
        ];

        if run.result.stdout.truncated {
            reasons.push("stdout_truncated".to_owned());
        }
        if run.result.stderr.truncated {
            reasons.push("stderr_truncated".to_owned());
        }
        if !request.output.capture {
            reasons.push("output_capture_disabled".to_owned());
        }
        if run.process_observation.mode == "unavailable" {
            reasons.push("process_observation_unavailable".to_owned());
        }
        if matches!(
            run.result.outcome,
            ExecutionOutcome::TimedOut { .. } | ExecutionOutcome::Interrupted { .. }
        ) {
            reasons.push("execution_terminated_early".to_owned());
        }
        if !command_meta.redacted_arg_indices.is_empty() {
            limitations.push("One or more command arguments were redacted best-effort.".to_owned());
        }

        let state = match &run.result.outcome {
            ExecutionOutcome::SupervisorFailed { .. } | ExecutionOutcome::LaunchFailed { .. } => {
                reasons.push("execution_or_supervisor_failure".to_owned());
                ArtifactState::Failed
            }
            _ if !reasons.is_empty() => ArtifactState::Partial,
            _ => ArtifactState::Complete,
        };

        if let Some(ev) = event_writer {
            ev.emit(EventKind::ExecutionFinished {
                artifact_state: format!("{state:?}").to_lowercase(),
                duration_ns: run.result.timing.duration_ns,
            });
            match ev.finish() {
                Ok((_, dropped)) if dropped > 0 => {
                    warnings.push(format!("{dropped} event(s) dropped under bounded backpressure"));
                }
                Ok(_) => {}
                Err(err) => warnings.push(format!("failed finalizing events.jsonl: {err}")),
            }
        }

        let git_context_path = git_ctx.as_ref().and_then(|gc| {
            st.write_git_context(gc)
                .map_err(|e| warnings.push(format!("failed writing git-context.json: {e}")))
                .ok()
        });

        let workspace_path = ws_summary.as_ref().and_then(|ws| {
            st.write_workspace(ws)
                .map_err(|e| warnings.push(format!("failed writing workspace.json: {e}")))
                .ok()
        });

        let mut resources = ResourceRecord::from_root(run.result.root_resources.clone());
        resources.sampled_total_rss_peak_bytes = run.sampled_total_rss_peak_bytes;
        resources.sampled_process_count_max = run.sampled_process_count_max;

        let manifest = Manifest {
            schema_version: SCHEMA_VERSION.to_owned(),
            producer: PRODUCER_NAME.to_owned(),
            producer_version: PRODUCER_VERSION.to_owned(),
            execution_id: request.id,
            created_at: Utc::now(),
            label: request.label.clone(),
            tags: request.tags.clone(),
            command: command_meta,
            environment_policy: request.environment.kind_name().to_owned(),
            outcome: run.result.outcome.clone(),
            timing: run.result.timing.clone(),
            host: host_ctx,
            environment: env_meta,
            git_context_path,
            workspace_path,
            process_observation: run.process_observation,
            resources,
            output: OutputManifest {
                stdout: StreamManifest::from_capture(STDOUT_FILENAME, &run.result.stdout, stdout_sha),
                stderr: StreamManifest::from_capture(STDERR_FILENAME, &run.result.stderr, stderr_sha),
                ordering_note: "Separate OS pipes; each stream's byte order is independent.".to_owned(),
            },
            artifact: ArtifactMeta {
                state,
                reasons,
                file_hashes: Vec::new(),
                canonical_digest: String::new(),
                warnings,
                limitations,
                integrity_note: "SHA-256 checksums verify internal consistency against the manifest; they are not cryptographic proof of origin.".to_owned(),
            },
        };

        match st.finalize(manifest) {
            Ok((final_dir, finalized)) => {
                artifact_state_out = Some(finalized.artifact.state);
                if let Some(xdg) = paths
                    && let Ok(index) = ExecutionIndex::open(xdg)
                    && let Err(err) = index.upsert_manifest(&finalized, &final_dir)
                {
                    eprintln!("capsule: warning: failed updating capsule.db index: {err}");
                }
                artifact_dir_out = Some(final_dir);
            }
            Err(err) => {
                eprintln!(
                    "capsule: warning: failed finalizing artifact (staging left intact for recovery): {err}"
                );
            }
        }
    }

    Ok((run.result, artifact_dir_out, artifact_state_out))
}

fn emit_text_diagnostics(outcome: &ExecutionOutcome, warnings: &[String]) {
    match outcome {
        ExecutionOutcome::LaunchFailed { reason, message } => {
            eprintln!("capsule: launch failed ({reason:?}): {message}");
        }
        ExecutionOutcome::SupervisorFailed { reason, message } => {
            eprintln!("capsule: supervisor failed ({reason:?}): {message}");
        }
        ExecutionOutcome::TimedOut {
            signal_sent,
            escalated_to_kill,
        } => {
            if *escalated_to_kill {
                eprintln!(
                    "capsule: command timed out (sent signal {signal_sent}, escalated to SIGKILL)"
                );
            } else {
                eprintln!("capsule: command timed out (sent signal {signal_sent})");
            }
        }
        ExecutionOutcome::Interrupted {
            signal,
            escalated_to_kill,
        } => {
            if *escalated_to_kill {
                eprintln!(
                    "capsule: command interrupted (forwarded signal {signal}, escalated to SIGKILL)"
                );
            } else {
                eprintln!("capsule: command interrupted (forwarded signal {signal})");
            }
        }
        ExecutionOutcome::Exited { .. } | ExecutionOutcome::Signaled { .. } => {}
    }

    for warning in warnings {
        eprintln!("capsule: warning: {warning}");
    }
}

fn build_request(
    args: &RunArgs,
    cfg: &CapsuleConfig,
    format: OutputFormat,
) -> Result<(ExecutionRequest, Vec<Regex>, Option<Duration>, bool), CapsuleError> {
    let mut cmd_iter = args.command.iter().cloned();
    let program = cmd_iter.next().ok_or(CapsuleError::MissingCommand)?;
    let cmd_args: Vec<OsString> = cmd_iter.collect();

    let timeout = args.timeout.as_deref().map(parse_duration).transpose()?;
    let grace_period = match args.grace.as_deref() {
        Some(raw) => parse_duration(raw)?,
        None => Duration::from_millis(cfg.default_grace_ms),
    };

    let mut env_overrides = BTreeMap::new();
    for raw in &args.env {
        let (key, value) = parse_env_entry(raw)?;
        env_overrides.insert(key, value);
    }

    let mut tags = BTreeMap::new();
    for raw in &args.tag {
        let (key, value) = parse_tag_entry(raw)?;
        tags.insert(key, value);
    }

    let limit = match args.max_output.as_deref() {
        Some(raw) => OutputLimit::PerStreamBytes(parse_size(raw)?),
        None => match cfg.max_output_bytes {
            Some(bytes) => OutputLimit::PerStreamBytes(bytes),
            None => OutputLimit::Unlimited,
        },
    };

    let sampling_interval = match args.sample_interval.as_deref() {
        Some(raw) => {
            let d = parse_duration(raw)?;
            if d.is_zero() { None } else { Some(d) }
        }
        None if cfg.sampling_interval_ms > 0 => {
            Some(Duration::from_millis(cfg.sampling_interval_ms))
        }
        None => None,
    };

    let mut patterns = Vec::new();
    for pat in cfg.secret_patterns.iter().chain(args.redact_pattern.iter()) {
        let re = Regex::new(pat)
            .map_err(|e| CapsuleError::InvalidTagEntry(format!("invalid regex '{pat}': {e}")))?;
        patterns.push(re);
    }

    let tee_allowed = !args.no_tee && format != OutputFormat::Json;
    let git_enabled = cfg.git_context && !args.no_git_context;

    Ok((
        ExecutionRequest {
            id: ExecutionId::new_v4()?,
            program,
            args: cmd_args,
            working_directory: args.cwd.clone(),
            environment: EnvironmentPolicy::from_overrides(args.clear_env, env_overrides),
            timeout,
            grace_period,
            output: OutputPolicy {
                capture: !args.no_capture,
                tee_stdout: tee_allowed,
                tee_stderr: tee_allowed,
                limit,
            },
            label: args.label.clone(),
            tags,
            forward_signals: true,
        },
        patterns,
        sampling_interval,
        git_enabled,
    ))
}

fn parse_env_entry(raw: &OsString) -> Result<(OsString, OsString), CapsuleError> {
    use std::os::unix::ffi::OsStringExt;

    let bytes = raw.as_os_str().as_bytes();
    let Some(pos) = bytes.iter().position(|&b| b == b'=') else {
        return Err(CapsuleError::InvalidEnvEntry(
            raw.to_string_lossy().into_owned(),
        ));
    };
    if pos == 0 {
        return Err(CapsuleError::InvalidEnvEntry(
            raw.to_string_lossy().into_owned(),
        ));
    }
    let key = OsString::from_vec(bytes[..pos].to_vec());
    let val = OsString::from_vec(bytes[pos + 1..].to_vec());
    Ok((key, val))
}

fn parse_tag_entry(raw: &str) -> Result<(String, String), CapsuleError> {
    let Some((key, val)) = raw.split_once('=') else {
        return Err(CapsuleError::InvalidTagEntry(raw.to_owned()));
    };
    if key.is_empty() {
        return Err(CapsuleError::InvalidTagEntry(raw.to_owned()));
    }
    Ok((key.to_owned(), val.to_owned()))
}

pub fn parse_duration(input: &str) -> Result<Duration, CapsuleError> {
    let s = input.trim();
    if s.is_empty() {
        return Err(CapsuleError::InvalidDuration(input.to_owned()));
    }
    let (num_str, multiplier_secs) = if let Some(v) = s.strip_suffix("ms") {
        (v, 0.001_f64)
    } else if let Some(v) = s.strip_suffix('s') {
        (v, 1.0_f64)
    } else if let Some(v) = s.strip_suffix('m') {
        (v, 60.0_f64)
    } else if let Some(v) = s.strip_suffix('h') {
        (v, 3600.0_f64)
    } else {
        return Err(CapsuleError::InvalidDuration(input.to_owned()));
    };

    let value: f64 = num_str
        .trim()
        .parse()
        .map_err(|_| CapsuleError::InvalidDuration(input.to_owned()))?;
    if !value.is_finite() || value < 0.0 {
        return Err(CapsuleError::InvalidDuration(input.to_owned()));
    }

    Ok(Duration::from_secs_f64(value * multiplier_secs))
}

pub fn parse_size(input: &str) -> Result<u64, CapsuleError> {
    let s = input.trim();
    if s.is_empty() {
        return Err(CapsuleError::InvalidSize(input.to_owned()));
    }
    let split = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let (num_str, unit_raw) = s.split_at(split);
    let num: u64 = num_str
        .parse()
        .map_err(|_| CapsuleError::InvalidSize(input.to_owned()))?;
    let unit = unit_raw.trim().to_ascii_lowercase();
    let mult: u64 = match unit.as_str() {
        "" | "b" => 1,
        "k" | "kb" => 1_000,
        "kib" => 1_024,
        "m" | "mb" => 1_000_000,
        "mib" => 1_024 * 1_024,
        "g" | "gb" => 1_000_000_000,
        "gib" => 1_024 * 1_024 * 1_024,
        _ => return Err(CapsuleError::InvalidSize(input.to_owned())),
    };
    num.checked_mul(mult)
        .ok_or_else(|| CapsuleError::InvalidSize(input.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_durations() {
        assert_eq!(parse_duration("250ms").unwrap(), Duration::from_millis(250));
        assert_eq!(parse_duration("5s").unwrap(), Duration::from_secs(5));
        assert_eq!(parse_duration("1.5m").unwrap(), Duration::from_secs(90));
        assert_eq!(parse_duration("2h").unwrap(), Duration::from_secs(7200));
        assert!(parse_duration("5").is_err());
        assert!(parse_duration("-1s").is_err());
    }

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_size("1024").unwrap(), 1024);
        assert_eq!(parse_size("10B").unwrap(), 10);
        assert_eq!(parse_size("2KiB").unwrap(), 2048);
        assert_eq!(parse_size("3MB").unwrap(), 3_000_000);
        assert_eq!(parse_size("1MiB").unwrap(), 1_048_576);
        assert!(parse_size("10TB").is_err());
    }
}
