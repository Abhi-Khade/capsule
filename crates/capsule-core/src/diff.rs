//! Pure execution comparison engine and deterministic rule-based diagnostics.
//!
//! Operates exclusively on immutable [`LoadedArtifact`] values (no shell
//! commands, no network access, no mutation of stored evidence). Every finding
//! carries a stable code, severity (`HIGH` / `MEDIUM` / `INFO`), confidence
//! (`directly_observed` / `derived` / `hypothesis`), evidence references, and
//! any capture limitations affecting that conclusion.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::artifact::{ArtifactState, LoadedArtifact, StreamManifest};
use crate::execution::ExecutionOutcome;
use crate::{PRODUCER_NAME, PRODUCER_VERSION, SCHEMA_VERSION};

/// Maximum bytes read from each raw stream when generating a text line diff.
pub const DEFAULT_DIFF_MAX_BYTES: usize = 256 * 1024;

/// Maximum lines per stream fed into the bounded LCS diff table.
pub const DEFAULT_DIFF_MAX_LINES: usize = 400;

/// Maximum diff hunk lines emitted in a single stream summary.
pub const DEFAULT_DIFF_MAX_OUTPUT_LINES: usize = 40;

/// Explicit state for any compared dimension between two executions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComparisonState {
    Identical,
    Different,
    NotCaptured,
    Unavailable,
    Redacted,
    Truncated,
}

/// Importance of a diagnostic finding (independent of confidence).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum FindingSeverity {
    Info,
    Medium,
    High,
}

/// Epistemic basis for a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingConfidence {
    DirectlyObserved,
    Derived,
    Hypothesis,
}

/// One evidence-backed diagnostic finding produced by deterministic diff rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub code: String,
    pub severity: FindingSeverity,
    pub confidence: FindingConfidence,
    pub message: String,
    pub evidence: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limitations: Vec<String>,
}

/// Bounded text-diff line entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: char,
    pub text: String,
}

/// Stream comparison summary (hash-first, bounded text diff when safe).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamDiff {
    pub state: ComparisonState,
    pub classification: String,
    pub baseline_bytes: u64,
    pub candidate_bytes: u64,
    pub baseline_sha256: Option<String>,
    pub candidate_sha256: Option<String>,
    pub diff_lines: Vec<DiffLine>,
    pub diff_truncated: bool,
    pub note: Option<String>,
}

/// Timing comparison with absolute and optional percentage delta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimingDiff {
    pub state: ComparisonState,
    pub baseline_ns: u64,
    pub candidate_ns: u64,
    pub delta_ns: i128,
    pub delta_percent: Option<f64>,
}

/// Environment comparison across keys and safely allowlisted values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentDiff {
    pub state: ComparisonState,
    pub added_keys: Vec<String>,
    pub removed_keys: Vec<String>,
    pub changed_allowed_values: Vec<String>,
    pub changed_redacted_keys: Vec<String>,
}

/// Complete structured comparison report emitted by `capsule diff`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiffReport {
    pub schema_version: String,
    pub producer: String,
    pub producer_version: String,
    pub baseline_id: String,
    pub candidate_id: String,
    pub overall: ComparisonState,
    pub outcome_state: ComparisonState,
    pub command_state: ComparisonState,
    pub host_state: ComparisonState,
    pub environment: EnvironmentDiff,
    pub stdout: StreamDiff,
    pub stderr: StreamDiff,
    pub timing: TimingDiff,
    pub process_state: ComparisonState,
    pub resource_state: ComparisonState,
    pub git_state: ComparisonState,
    pub integrity_state: ComparisonState,
    pub findings: Vec<Finding>,
    pub capture_limits: Vec<String>,
    pub interpretation_note: String,
}

/// Options controlling bounded diff generation.
#[derive(Debug, Clone, Copy)]
pub struct DiffOptions {
    pub max_bytes: usize,
    pub max_lines: usize,
    pub max_output_lines: usize,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            max_bytes: DEFAULT_DIFF_MAX_BYTES,
            max_lines: DEFAULT_DIFF_MAX_LINES,
            max_output_lines: DEFAULT_DIFF_MAX_OUTPUT_LINES,
        }
    }
}

/// Compares two immutable loaded artifacts across all 10 PRD dimensions.
pub fn compare_artifacts(
    baseline: &LoadedArtifact,
    candidate: &LoadedArtifact,
    opts: DiffOptions,
) -> DiffReport {
    let bm = &baseline.manifest;
    let cm = &candidate.manifest;
    let mut findings = Vec::new();
    let mut capture_limits = Vec::new();

    // 1. Capture integrity & completeness.
    let integrity_ok = baseline.integrity.ok && candidate.integrity.ok;
    let both_complete = bm.artifact.state == ArtifactState::Complete
        && cm.artifact.state == ArtifactState::Complete;
    let integrity_state = if !integrity_ok {
        findings.push(Finding {
            code: "ARTIFACT_INTEGRITY_FAILED".to_owned(),
            severity: FindingSeverity::High,
            confidence: FindingConfidence::DirectlyObserved,
            message: "One or both artifacts failed integrity verification.".to_owned(),
            evidence: json!({
                "baseline_ok": baseline.integrity.ok,
                "candidate_ok": candidate.integrity.ok,
                "baseline_errors": baseline.integrity.errors,
                "candidate_errors": candidate.integrity.errors,
            }),
            limitations: vec![
                "Findings derived from unverified artifacts have reduced reliability.".to_owned(),
            ],
        });
        capture_limits.push("Artifact integrity check failed for one or both runs.".to_owned());
        ComparisonState::Different
    } else if !both_complete {
        findings.push(Finding {
            code: "CAPTURE_INCOMPLETE".to_owned(),
            severity: FindingSeverity::Medium,
            confidence: FindingConfidence::DirectlyObserved,
            message: "One or both artifacts are partial, failed, or incomplete.".to_owned(),
            evidence: json!({
                "baseline_state": bm.artifact.state,
                "candidate_state": cm.artifact.state,
                "baseline_reasons": bm.artifact.reasons,
                "candidate_reasons": cm.artifact.reasons,
            }),
            limitations: vec![
                "Comparison confidence is lowered for dimensions affected by incomplete capture."
                    .to_owned(),
            ],
        });
        capture_limits.push("One or both captures are incomplete/partial.".to_owned());
        ComparisonState::Different
    } else {
        ComparisonState::Identical
    };

    // 2. Execution outcome.
    let outcome_state = if bm.outcome == cm.outcome {
        ComparisonState::Identical
    } else {
        findings.push(Finding {
            code: "OUTCOME_CHANGED".to_owned(),
            severity: FindingSeverity::High,
            confidence: FindingConfidence::DirectlyObserved,
            message: "Execution outcome changed between baseline and candidate.".to_owned(),
            evidence: json!({
                "baseline": bm.outcome,
                "candidate": cm.outcome,
            }),
            limitations: Vec::new(),
        });

        match (&bm.outcome, &cm.outcome) {
            (ExecutionOutcome::Exited { code: a }, ExecutionOutcome::Exited { code: b }) => {
                findings.push(Finding {
                    code: "EXIT_CODE_CHANGED".to_owned(),
                    severity: FindingSeverity::High,
                    confidence: FindingConfidence::DirectlyObserved,
                    message: format!("Exit code changed from {a} to {b}."),
                    evidence: json!({
                        "baseline_exit_code": a,
                        "candidate_exit_code": b,
                        "field": "manifest.outcome.code",
                    }),
                    limitations: Vec::new(),
                });
            }
            (
                ExecutionOutcome::Signaled { signal: a, .. },
                ExecutionOutcome::Signaled { signal: b, .. },
            ) if a != b => {
                findings.push(Finding {
                    code: "TERMINATION_SIGNAL_CHANGED".to_owned(),
                    severity: FindingSeverity::High,
                    confidence: FindingConfidence::DirectlyObserved,
                    message: format!("Termination signal changed from {a} to {b}."),
                    evidence: json!({
                        "baseline_signal": a,
                        "candidate_signal": b,
                    }),
                    limitations: Vec::new(),
                });
            }
            (ExecutionOutcome::TimedOut { .. }, other)
            | (other, ExecutionOutcome::TimedOut { .. }) => {
                findings.push(Finding {
                    code: "TIMEOUT_CHANGED".to_owned(),
                    severity: FindingSeverity::High,
                    confidence: FindingConfidence::DirectlyObserved,
                    message: "Timeout status differs between runs.".to_owned(),
                    evidence: json!({
                        "baseline": bm.outcome,
                        "candidate": cm.outcome,
                        "other_kind": format!("{other:?}"),
                    }),
                    limitations: Vec::new(),
                });
            }
            _ => {}
        }
        ComparisonState::Different
    };

    // 3. Command identity.
    let mut cmd_diff = false;
    if bm.command.executable_resolved != cm.command.executable_resolved {
        cmd_diff = true;
        findings.push(Finding {
            code: "EXECUTABLE_RESOLUTION_CHANGED".to_owned(),
            severity: FindingSeverity::Medium,
            confidence: FindingConfidence::DirectlyObserved,
            message: "Resolved executable path differs between runs.".to_owned(),
            evidence: json!({
                "baseline_resolved": bm.command.executable_resolved.as_ref().map(|e| e.display_lossy()),
                "candidate_resolved": cm.command.executable_resolved.as_ref().map(|e| e.display_lossy()),
            }),
            limitations: Vec::new(),
        });
    }
    if bm.command.executable_requested != cm.command.executable_requested
        || bm.command.argv != cm.command.argv
    {
        cmd_diff = true;
        let has_redaction = !bm.command.redacted_arg_indices.is_empty()
            || !cm.command.redacted_arg_indices.is_empty();
        let mut lims = Vec::new();
        if has_redaction {
            lims.push("Some arguments were redacted; equality of redacted segments cannot be verified.".to_owned());
        }
        findings.push(Finding {
            code: "ARGUMENTS_CHANGED".to_owned(),
            severity: FindingSeverity::Medium,
            confidence: FindingConfidence::DirectlyObserved,
            message: "Command executable or argument vector changed.".to_owned(),
            evidence: json!({
                "baseline_executable": bm.command.executable_requested.display_lossy(),
                "candidate_executable": cm.command.executable_requested.display_lossy(),
                "baseline_argv": bm.command.argv.iter().map(|a| a.display_lossy()).collect::<Vec<_>>(),
                "candidate_argv": cm.command.argv.iter().map(|a| a.display_lossy()).collect::<Vec<_>>(),
            }),
            limitations: lims,
        });
    }
    if bm.command.working_directory != cm.command.working_directory {
        cmd_diff = true;
        findings.push(Finding {
            code: "WORKING_DIRECTORY_CHANGED".to_owned(),
            severity: FindingSeverity::Medium,
            confidence: FindingConfidence::DirectlyObserved,
            message: "Working directory changed between runs.".to_owned(),
            evidence: json!({
                "baseline_cwd": bm.command.working_directory.display_lossy(),
                "candidate_cwd": cm.command.working_directory.display_lossy(),
            }),
            limitations: Vec::new(),
        });
    }
    let command_state = if cmd_diff {
        ComparisonState::Different
    } else if !bm.command.redacted_arg_indices.is_empty()
        || !cm.command.redacted_arg_indices.is_empty()
    {
        ComparisonState::Redacted
    } else {
        ComparisonState::Identical
    };

    // 4. Output streams (hash-first, bounded text diff).
    let stdout = compare_stream(
        &baseline.dir,
        &candidate.dir,
        &bm.output.stdout,
        &cm.output.stdout,
        opts,
    );
    let stderr = compare_stream(
        &baseline.dir,
        &candidate.dir,
        &bm.output.stderr,
        &cm.output.stderr,
        opts,
    );

    if matches!(
        stdout.state,
        ComparisonState::Different | ComparisonState::Truncated
    ) {
        let mut lims = Vec::new();
        if bm.output.stdout.truncated || cm.output.stdout.truncated {
            lims.push("stdout was truncated by capture limit; comparison is incomplete.".to_owned());
            capture_limits.push("stdout was truncated in one or both runs.".to_owned());
        }
        findings.push(Finding {
            code: "STDOUT_CHANGED".to_owned(),
            severity: FindingSeverity::Medium,
            confidence: FindingConfidence::DirectlyObserved,
            message: "stdout bytes differ between runs.".to_owned(),
            evidence: json!({
                "baseline_bytes": stdout.baseline_bytes,
                "candidate_bytes": stdout.candidate_bytes,
                "baseline_sha256": stdout.baseline_sha256,
                "candidate_sha256": stdout.candidate_sha256,
            }),
            limitations: lims,
        });
    }
    if matches!(
        stderr.state,
        ComparisonState::Different | ComparisonState::Truncated
    ) {
        let mut lims = Vec::new();
        if bm.output.stderr.truncated || cm.output.stderr.truncated {
            lims.push("stderr was truncated by capture limit; comparison is incomplete.".to_owned());
            capture_limits.push("stderr was truncated in one or both runs.".to_owned());
        }
        findings.push(Finding {
            code: "STDERR_CHANGED".to_owned(),
            severity: FindingSeverity::Medium,
            confidence: FindingConfidence::DirectlyObserved,
            message: "stderr bytes differ between runs.".to_owned(),
            evidence: json!({
                "baseline_bytes": stderr.baseline_bytes,
                "candidate_bytes": stderr.candidate_bytes,
                "baseline_sha256": stderr.baseline_sha256,
                "candidate_sha256": stderr.candidate_sha256,
            }),
            limitations: lims,
        });
    }

    // 5. Timing.
    let delta_ns = cm.timing.duration_ns as i128 - bm.timing.duration_ns as i128;
    let delta_percent = if bm.timing.duration_ns > 0 {
        Some((delta_ns as f64 / bm.timing.duration_ns as f64) * 100.0)
    } else {
        None
    };
    let timing = TimingDiff {
        state: if delta_ns == 0 {
            ComparisonState::Identical
        } else {
            ComparisonState::Different
        },
        baseline_ns: bm.timing.duration_ns,
        candidate_ns: cm.timing.duration_ns,
        delta_ns,
        delta_percent,
    };

    // 6. Host.
    let mut host_diff = false;
    if bm.host.kernel_release != cm.host.kernel_release {
        host_diff = true;
        findings.push(Finding {
            code: "HOST_KERNEL_CHANGED".to_owned(),
            severity: FindingSeverity::Info,
            confidence: FindingConfidence::DirectlyObserved,
            message: "Host kernel release differs between runs.".to_owned(),
            evidence: json!({
                "baseline_kernel": bm.host.kernel_release,
                "candidate_kernel": cm.host.kernel_release,
            }),
            limitations: Vec::new(),
        });
    }
    if bm.host.architecture != cm.host.architecture {
        host_diff = true;
        findings.push(Finding {
            code: "ARCHITECTURE_CHANGED".to_owned(),
            severity: FindingSeverity::Medium,
            confidence: FindingConfidence::DirectlyObserved,
            message: "Host CPU architecture differs between runs.".to_owned(),
            evidence: json!({
                "baseline_arch": bm.host.architecture,
                "candidate_arch": cm.host.architecture,
            }),
            limitations: Vec::new(),
        });
    }
    if bm.host.distribution != cm.host.distribution || bm.host.host_id != cm.host.host_id {
        host_diff = true;
    }
    let host_state = if host_diff {
        ComparisonState::Different
    } else {
        ComparisonState::Identical
    };

    // 7. Environment.
    let environment = compare_environment(
        &bm.environment.present_keys,
        &cm.environment.present_keys,
        &bm.environment.allowed_values,
        &cm.environment.allowed_values,
        &bm.environment.redacted_keys,
        &cm.environment.redacted_keys,
    );
    if !environment.added_keys.is_empty()
        || !environment.removed_keys.is_empty()
        || !environment.changed_allowed_values.is_empty()
    {
        findings.push(Finding {
            code: "ENVIRONMENT_KEYS_CHANGED".to_owned(),
            severity: FindingSeverity::Medium,
            confidence: FindingConfidence::DirectlyObserved,
            message: "Observed environment keys or allowlisted values differ between runs."
                .to_owned(),
            evidence: json!({
                "added_keys": environment.added_keys,
                "removed_keys": environment.removed_keys,
                "changed_allowed_values": environment.changed_allowed_values,
            }),
            limitations: vec![
                "Non-allowlisted and secret-matching environment values are not recorded."
                    .to_owned(),
            ],
        });
    }

    // 8. Process observations (best-effort sampled caveat always preserved).
    let process_state = if bm.process_observation.mode == "unavailable"
        || cm.process_observation.mode == "unavailable"
    {
        capture_limits.push("Process observation was unavailable in one or both runs.".to_owned());
        ComparisonState::Unavailable
    } else {
        capture_limits.push(
            "Process activity was sampled best-effort; short-lived descendants may be absent."
                .to_owned(),
        );
        let b_names: BTreeSet<String> = bm
            .process_observation
            .observed_processes
            .iter()
            .filter_map(|p| p.executable.clone())
            .collect();
        let c_names: BTreeSet<String> = cm
            .process_observation
            .observed_processes
            .iter()
            .filter_map(|p| p.executable.clone())
            .collect();
        let b_count = bm.process_observation.observed_processes.len();
        let c_count = cm.process_observation.observed_processes.len();
        if b_count != c_count || b_names != c_names {
            findings.push(Finding {
                code: "PROCESS_OBSERVATION_CHANGED".to_owned(),
                severity: FindingSeverity::Info,
                confidence: FindingConfidence::Derived,
                message: format!(
                    "Observed process count or executables differ ({b_count} -> {c_count})."
                ),
                evidence: json!({
                    "baseline_count": b_count,
                    "candidate_count": c_count,
                    "baseline_executables": b_names,
                    "candidate_executables": c_names,
                }),
                limitations: vec![
                    "Sampled /proc observations are not a complete process creation history."
                        .to_owned(),
                ],
            });
            ComparisonState::Different
        } else {
            ComparisonState::Identical
        }
    };

    // 9. Resources.
    let b_cpu = sum_opt_u64(
        bm.resources.root_wait4.cpu_user_ns,
        bm.resources.root_wait4.cpu_system_ns,
    );
    let c_cpu = sum_opt_u64(
        cm.resources.root_wait4.cpu_user_ns,
        cm.resources.root_wait4.cpu_system_ns,
    );
    let b_rss = bm.resources.root_wait4.peak_rss_bytes;
    let c_rss = cm.resources.root_wait4.peak_rss_bytes;
    let mut res_diff = false;
    if let (Some(a), Some(b)) = (b_cpu, c_cpu)
        && a != b
    {
        res_diff = true;
        findings.push(Finding {
            code: "CPU_TIME_CHANGED".to_owned(),
            severity: FindingSeverity::Info,
            confidence: FindingConfidence::Derived,
            message: format!("Root child CPU time changed from {a} ns to {b} ns."),
            evidence: json!({
                "baseline_cpu_ns": a,
                "candidate_cpu_ns": b,
                "delta_ns": b as i128 - a as i128,
                "source": "wait4(rusage)",
            }),
            limitations: vec![
                "wait4(rusage) reflects the waited root child, not guaranteed whole-tree totals."
                    .to_owned(),
            ],
        });
    }
    if let (Some(a), Some(b)) = (b_rss, c_rss)
        && a != b
    {
        res_diff = true;
        findings.push(Finding {
            code: "PEAK_MEMORY_CHANGED".to_owned(),
            severity: FindingSeverity::Info,
            confidence: FindingConfidence::Derived,
            message: format!("Root child peak RSS changed from {a} bytes to {b} bytes."),
            evidence: json!({
                "baseline_peak_rss_bytes": a,
                "candidate_peak_rss_bytes": b,
                "delta_bytes": b as i128 - a as i128,
                "source": "wait4(rusage)",
            }),
            limitations: vec![
                "Measured delta does not by itself establish a memory regression.".to_owned(),
            ],
        });
    }
    let resource_state = if b_cpu.is_none() && b_rss.is_none() && c_cpu.is_none() && c_rss.is_none()
    {
        ComparisonState::Unavailable
    } else if res_diff {
        ComparisonState::Different
    } else {
        ComparisonState::Identical
    };

    // 10. Git context.
    let git_state = match (&baseline.git_context, &candidate.git_context) {
        (None, None) => ComparisonState::NotCaptured,
        (Some(a), Some(b)) => {
            if a == b {
                ComparisonState::Identical
            } else {
                findings.push(Finding {
                    code: "GIT_REVISION_CHANGED".to_owned(),
                    severity: FindingSeverity::Medium,
                    confidence: FindingConfidence::DirectlyObserved,
                    message: "Git working-tree revision or dirty state differs between runs."
                        .to_owned(),
                    evidence: json!({
                        "baseline_commit": a.commit,
                        "candidate_commit": b.commit,
                        "baseline_branch": a.branch,
                        "candidate_branch": b.branch,
                        "baseline_dirty": a.dirty,
                        "candidate_dirty": b.dirty,
                    }),
                    limitations: Vec::new(),
                });
                ComparisonState::Different
            }
        }
        _ => ComparisonState::Different,
    };

    // Sort findings highest severity first, then by code for deterministic output.
    findings.sort_by(|a, b| b.severity.cmp(&a.severity).then_with(|| a.code.cmp(&b.code)));

    let any_diff = [
        outcome_state,
        command_state,
        host_state,
        environment.state,
        stdout.state,
        stderr.state,
        process_state,
        resource_state,
        git_state,
        integrity_state,
    ]
    .iter()
    .any(|s| matches!(s, ComparisonState::Different | ComparisonState::Truncated));

    let overall = if any_diff {
        ComparisonState::Different
    } else {
        ComparisonState::Identical
    };

    DiffReport {
        schema_version: SCHEMA_VERSION.to_owned(),
        producer: PRODUCER_NAME.to_owned(),
        producer_version: PRODUCER_VERSION.to_owned(),
        baseline_id: bm.execution_id.to_string(),
        candidate_id: cm.execution_id.to_string(),
        overall,
        outcome_state,
        command_state,
        host_state,
        environment,
        stdout,
        stderr,
        timing,
        process_state,
        resource_state,
        git_state,
        integrity_state,
        findings,
        capture_limits,
        interpretation_note: "These findings identify observed differences only. Correlation does not establish a proven root cause.".to_owned(),
    }
}

fn compare_environment(
    base_keys: &[String],
    cand_keys: &[String],
    base_vals: &BTreeMap<String, String>,
    cand_vals: &BTreeMap<String, String>,
    base_redacted: &[String],
    cand_redacted: &[String],
) -> EnvironmentDiff {
    let bset: BTreeSet<&String> = base_keys.iter().collect();
    let cset: BTreeSet<&String> = cand_keys.iter().collect();

    let added_keys: Vec<String> = cset.difference(&bset).map(|s| (*s).clone()).collect();
    let removed_keys: Vec<String> = bset.difference(&cset).map(|s| (*s).clone()).collect();

    let mut changed_allowed_values = Vec::new();
    let val_keys: BTreeSet<&String> = base_vals.keys().chain(cand_vals.keys()).collect();
    for key in val_keys {
        if base_vals.get(key) != cand_vals.get(key) {
            changed_allowed_values.push(key.clone());
        }
    }

    let mut changed_redacted_keys = Vec::new();
    let r_set: BTreeSet<&String> = base_redacted.iter().chain(cand_redacted.iter()).collect();
    for key in r_set {
        if added_keys.contains(key) || removed_keys.contains(key) {
            changed_redacted_keys.push(key.clone());
        }
    }

    let state = if !added_keys.is_empty()
        || !removed_keys.is_empty()
        || !changed_allowed_values.is_empty()
    {
        ComparisonState::Different
    } else if !base_redacted.is_empty() || !cand_redacted.is_empty() {
        ComparisonState::Redacted
    } else {
        ComparisonState::Identical
    };

    EnvironmentDiff {
        state,
        added_keys,
        removed_keys,
        changed_allowed_values,
        changed_redacted_keys,
    }
}

fn compare_stream(
    base_dir: &Path,
    cand_dir: &Path,
    base: &StreamManifest,
    cand: &StreamManifest,
    opts: DiffOptions,
) -> StreamDiff {
    if !base.captured || !cand.captured {
        return StreamDiff {
            state: ComparisonState::NotCaptured,
            classification: "not_captured".to_owned(),
            baseline_bytes: base.stored_bytes,
            candidate_bytes: cand.stored_bytes,
            baseline_sha256: base.sha256.clone(),
            candidate_sha256: cand.sha256.clone(),
            diff_lines: Vec::new(),
            diff_truncated: false,
            note: Some("Output capture was disabled for one or both runs.".to_owned()),
        };
    }

    let truncated = base.truncated || cand.truncated;

    // Hash-first comparison.
    if base.sha256 == cand.sha256 && base.stored_bytes == cand.stored_bytes && !truncated {
        return StreamDiff {
            state: ComparisonState::Identical,
            classification: "identical".to_owned(),
            baseline_bytes: base.stored_bytes,
            candidate_bytes: cand.stored_bytes,
            baseline_sha256: base.sha256.clone(),
            candidate_sha256: cand.sha256.clone(),
            diff_lines: Vec::new(),
            diff_truncated: false,
            note: None,
        };
    }

    let base_sample = read_bounded(&base_dir.join(&base.path), opts.max_bytes);
    let cand_sample = read_bounded(&cand_dir.join(&cand.path), opts.max_bytes);

    let (diff_lines, diff_truncated, classification, note) = match (base_sample, cand_sample) {
        (Ok(b_bytes), Ok(c_bytes)) => {
            if is_probably_binary(&b_bytes) || is_probably_binary(&c_bytes) {
                (
                    Vec::new(),
                    false,
                    "binary".to_owned(),
                    Some("Binary content differs (hash mismatch); line diff skipped.".to_owned()),
                )
            } else {
                let b_text = String::from_utf8_lossy(&b_bytes);
                let c_text = String::from_utf8_lossy(&c_bytes);
                let (lines, cut) = bounded_line_diff(&b_text, &c_text, opts.max_lines, opts.max_output_lines);
                let note = if truncated {
                    Some("Stream was truncated at capture time; diff covers stored prefix only.".to_owned())
                } else if cut {
                    Some("Text diff truncated to configured line/byte bounds.".to_owned())
                } else {
                    None
                };
                (lines, cut, "text".to_owned(), note)
            }
        }
        _ => (
            Vec::new(),
            false,
            "unavailable".to_owned(),
            Some("One or both raw output files could not be read.".to_owned()),
        ),
    };

    let state = if truncated {
        ComparisonState::Truncated
    } else if base.sha256 == cand.sha256 && base.stored_bytes == cand.stored_bytes {
        ComparisonState::Identical
    } else {
        ComparisonState::Different
    };

    StreamDiff {
        state,
        classification,
        baseline_bytes: base.stored_bytes,
        candidate_bytes: cand.stored_bytes,
        baseline_sha256: base.sha256.clone(),
        candidate_sha256: cand.sha256.clone(),
        diff_lines,
        diff_truncated,
        note,
    }
}

fn read_bounded(path: &Path, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut f = File::open(path)?;
    let mut buf = Vec::new();
    f.by_ref().take(limit as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

fn is_probably_binary(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    if bytes.contains(&0) {
        return true;
    }
    std::str::from_utf8(bytes).is_err()
}

/// Bounded LCS line diff producing `-` / `+` change lines without unbounded CPU/RAM.
fn bounded_line_diff(
    a_text: &str,
    b_text: &str,
    max_lines: usize,
    max_out: usize,
) -> (Vec<DiffLine>, bool) {
    let mut truncated = false;
    let mut a_lines: Vec<&str> = a_text.lines().collect();
    let mut b_lines: Vec<&str> = b_text.lines().collect();
    if a_lines.len() > max_lines {
        a_lines.truncate(max_lines);
        truncated = true;
    }
    if b_lines.len() > max_lines {
        b_lines.truncate(max_lines);
        truncated = true;
    }

    let n = a_lines.len();
    let m = b_lines.len();
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a_lines[i] == b_lines[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a_lines[i] == b_lines[j] {
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine {
                kind: '-',
                text: a_lines[i].to_owned(),
            });
            i += 1;
        } else {
            out.push(DiffLine {
                kind: '+',
                text: b_lines[j].to_owned(),
            });
            j += 1;
        }
        if out.len() >= max_out {
            truncated = true;
            return (out, truncated);
        }
    }
    while i < n && out.len() < max_out {
        out.push(DiffLine {
            kind: '-',
            text: a_lines[i].to_owned(),
        });
        i += 1;
    }
    while j < m && out.len() < max_out {
        out.push(DiffLine {
            kind: '+',
            text: b_lines[j].to_owned(),
        });
        j += 1;
    }
    if i < n || j < m {
        truncated = true;
    }
    (out, truncated)
}

fn sum_opt_u64(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.saturating_add(y)),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_diff_detects_added_and_removed_lines() {
        let (lines, trunc) = bounded_line_diff("a\nb\nc\n", "a\nB\nc\nd\n", 100, 40);
        assert!(!trunc);
        assert_eq!(
            lines,
            vec![
                DiffLine { kind: '-', text: "b".to_owned() },
                DiffLine { kind: '+', text: "B".to_owned() },
                DiffLine { kind: '+', text: "d".to_owned() },
            ]
        );
    }
}
