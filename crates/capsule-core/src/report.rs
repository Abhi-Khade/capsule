//! Text, Markdown, JSON, and NDJSON renderers sharing the exact same typed report models.
//!
//! Renderers never invent diagnostic facts; ANSI styling is disabled
//! automatically when output is not a TTY or `NO_COLOR` is set.

use std::fmt::Write as _;

use crate::artifact::{LoadedArtifact, VerifyResult};
use crate::diff::{ComparisonState, DiffReport, FindingSeverity};
use crate::doctor::DoctorReport;
use crate::execution::ExecutionOutcome;
use crate::process::render_process_tree;
use crate::repeat::RepeatReport;
use crate::storage::IndexEntry;

/// Controls whether ANSI color codes may be emitted.
pub fn should_use_color(stdout_is_tty: bool) -> bool {
    stdout_is_tty
        && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
        && std::env::var_os("TERM").is_none_or(|v| v != "dumb")
}

/// Renders a concise summary-first `capsule inspect` text report.
pub fn render_inspect_text(artifact: &LoadedArtifact, color: bool) -> String {
    let m = &artifact.manifest;
    let mut out = String::new();

    let (bold, reset) = if color { ("\x1b[1m", "\x1b[0m") } else { ("", "") };
    let _ = writeln!(out, "{bold}Execution:{reset} {}", m.execution_id);
    let _ = writeln!(out, "{bold}State:{reset}     {:?}", m.artifact.state);
    let _ = writeln!(out, "{bold}Outcome:{reset}   {}", format_outcome(&m.outcome));
    let mut cmd = m.command.executable_requested.display_lossy();
    for arg in &m.command.argv {
        cmd.push(' ');
        cmd.push_str(&arg.display_lossy());
    }
    let _ = writeln!(out, "{bold}Command:{reset}   {cmd}");
    if let Some(ref resolved) = m.command.executable_resolved {
        let _ = writeln!(out, "{bold}Resolved:{reset}  {}", resolved.display_lossy());
    }
    let _ = writeln!(out, "{bold}Directory:{reset} {}", m.command.working_directory.display_lossy());
    let _ = writeln!(out, "{bold}Started:{reset}   {}", m.timing.started_at.to_rfc3339());
    let _ = writeln!(out, "{bold}Duration:{reset}  {}", format_duration_ns(m.timing.duration_ns));
    if let Some(ref label) = m.label {
        let _ = writeln!(out, "{bold}Label:{reset}     {label}");
    }
    if !m.tags.is_empty() {
        let tags: Vec<String> = m.tags.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let _ = writeln!(out, "{bold}Tags:{reset}      {}", tags.join(", "));
    }

    let _ = writeln!(out, "\n{bold}OUTPUT{reset}");
    let _ = writeln!(
        out,
        "  stdout: {} stored / {} observed{}",
        format_bytes(m.output.stdout.stored_bytes),
        format_bytes(m.output.stdout.observed_bytes),
        if m.output.stdout.truncated { " [TRUNCATED]" } else { "" }
    );
    let _ = writeln!(
        out,
        "  stderr: {} stored / {} observed{}",
        format_bytes(m.output.stderr.stored_bytes),
        format_bytes(m.output.stderr.observed_bytes),
        if m.output.stderr.truncated { " [TRUNCATED]" } else { "" }
    );
    let _ = writeln!(
        out,
        "  integrity: {}",
        if artifact.integrity.ok { "verified (matches manifest)" } else { "FAILED" }
    );

    let _ = writeln!(out, "\n{bold}CONTEXT{reset}");
    let _ = writeln!(
        out,
        "  host: {} / {} / {}",
        m.host.os,
        m.host.architecture,
        m.host.kernel_release.as_deref().unwrap_or("unknown")
    );
    let _ = writeln!(
        out,
        "  env: policy={}, status={}, keys={}, redacted={}",
        m.environment.policy_kind,
        m.environment.capture_status,
        m.environment.present_keys.len(),
        m.environment.redacted_keys.len()
    );
    if let Some(ref git) = artifact.git_context {
        let _ = writeln!(
            out,
            "  git: {} ({}, dirty={})",
            git.commit.as_deref().map(|c| &c[..c.len().min(12)]).unwrap_or("unknown"),
            git.branch.as_deref().unwrap_or("detached"),
            git.dirty.map(|d| d.to_string()).unwrap_or_else(|| "unknown".to_owned())
        );
    }

    let _ = writeln!(out, "\n{bold}PROCESS OBSERVATION{reset}");
    let _ = writeln!(
        out,
        "  mode: {} (samples={}, observed={}, access_failures={})",
        m.process_observation.mode,
        m.process_observation.sample_count,
        m.process_observation.observed_processes.len(),
        m.process_observation.access_failures
    );
    for line in render_process_tree(&m.process_observation) {
        let _ = writeln!(out, "  {line}");
    }

    if let Some(ref ws) = artifact.workspace {
        let _ = writeln!(out, "\n{bold}WORKSPACE MUTATIONS{reset}");
        let _ = writeln!(
            out,
            "  created={}, modified={}, deleted={}{}",
            ws.created.len(),
            ws.modified.len(),
            ws.deleted.len(),
            if ws.truncated { " [TRUNCATED]" } else { "" }
        );
        for e in ws.created.iter().take(10) {
            let _ = writeln!(out, "  + {}", e.path);
        }
        for mod_e in ws.modified.iter().take(10) {
            let _ = writeln!(out, "  ~ {}", mod_e.path);
        }
        for e in ws.deleted.iter().take(10) {
            let _ = writeln!(out, "  - {}", e.path);
        }
        let _ = writeln!(out, "  note: {}", ws.attribution_note);
    }

    let _ = writeln!(out, "\n{bold}RESOURCES{reset}");
    let cpu_total = match (m.resources.root_wait4.cpu_user_ns, m.resources.root_wait4.cpu_system_ns) {
        (Some(u), Some(s)) => format_duration_ns(u + s),
        _ => "unavailable".to_owned(),
    };
    let rss = m
        .resources
        .root_wait4
        .peak_rss_bytes
        .map(format_bytes)
        .unwrap_or_else(|| "unavailable".to_owned());
    let _ = writeln!(out, "  root CPU time: {cpu_total} (source: {})", m.resources.root_wait4.source);
    let _ = writeln!(out, "  root peak RSS: {rss} (source: {})", m.resources.root_wait4.source);
    if let Some(tree_rss) = m.resources.sampled_total_rss_peak_bytes {
        let _ = writeln!(
            out,
            "  sampled tree RSS peak: {} (source: sampled_best_effort)",
            format_bytes(tree_rss)
        );
    }

    let _ = writeln!(out, "\n{bold}CAPTURE LIMITS{reset}");
    for lim in &m.artifact.limitations {
        let _ = writeln!(out, "  - {lim}");
    }
    for warn in &m.artifact.warnings {
        let _ = writeln!(out, "  ! {warn}");
    }

    let _ = writeln!(out, "\n{bold}NEXT{reset}");
    let _ = writeln!(out, "  capsule inspect {} --stderr", m.execution_id);
    let _ = writeln!(out, "  capsule diff <baseline-id> {}", m.execution_id);
    let _ = writeln!(out, "  capsule export {} --output ./run.cap", m.execution_id);
    out
}

/// Renders a structured `capsule diff` text report with side-by-side resource table.
pub fn render_diff_text(report: &DiffReport, color: bool) -> String {
    let mut out = String::new();
    let (bold, reset) = if color { ("\x1b[1m", "\x1b[0m") } else { ("", "") };

    let _ = writeln!(out, "{bold}CAPSULE EXECUTION COMPARISON{reset}");
    let _ = writeln!(out, "Baseline:  {}", report.baseline_id);
    let _ = writeln!(out, "Candidate: {}", report.candidate_id);
    let _ = writeln!(out, "Diff mode: {:?}", report.output_diff_mode);
    let _ = writeln!(out, "Overall:   {}", fmt_state(report.overall));

    let _ = writeln!(out, "\n{bold}DIMENSIONS{reset}");
    let _ = writeln!(out, "  outcome:     {}", fmt_state(report.outcome_state));
    let _ = writeln!(out, "  command:     {}", fmt_state(report.command_state));
    let _ = writeln!(out, "  stdout:      {} ({})", fmt_state(report.stdout.state), report.stdout.classification);
    let _ = writeln!(out, "  stderr:      {} ({})", fmt_state(report.stderr.state), report.stderr.classification);
    let _ = writeln!(out, "  environment: {}", fmt_state(report.environment.state));
    let _ = writeln!(out, "  host:        {}", fmt_state(report.host_state));
    let _ = writeln!(out, "  processes:   {}", fmt_state(report.process_state));
    let _ = writeln!(out, "  resources:   {}", fmt_state(report.resource_state));
    let _ = writeln!(out, "  workspace:   {}", fmt_state(report.workspace.state));
    let _ = writeln!(out, "  git:         {}", fmt_state(report.git_state));
    let _ = writeln!(out, "  integrity:   {}", fmt_state(report.integrity_state));

    let _ = writeln!(out, "\n{bold}RESOURCE COMPARISON{reset}");
    let _ = writeln!(out, "  {:<24} {:<16} {:<16}", "METRIC", "BASELINE", "CANDIDATE");
    let _ = writeln!(
        out,
        "  {:<24} {:<16} {:<16}",
        "Duration (wall)",
        format_duration_ns(report.timing.baseline_ns),
        format_duration_ns(report.timing.candidate_ns)
    );
    let _ = writeln!(
        out,
        "  {:<24} {:<16} {:<16}",
        "Root CPU (wait4)",
        fmt_opt_dur(report.resources.baseline_cpu_ns),
        fmt_opt_dur(report.resources.candidate_cpu_ns)
    );
    let _ = writeln!(
        out,
        "  {:<24} {:<16} {:<16}",
        "Root peak RSS (wait4)",
        fmt_opt_bytes(report.resources.baseline_peak_rss_bytes),
        fmt_opt_bytes(report.resources.candidate_peak_rss_bytes)
    );
    let _ = writeln!(
        out,
        "  {:<24} {:<16} {:<16}",
        "Tree RSS peak (sampled)",
        fmt_opt_bytes(report.resources.baseline_sampled_tree_rss_bytes),
        fmt_opt_bytes(report.resources.candidate_sampled_tree_rss_bytes)
    );
    let _ = writeln!(
        out,
        "  {:<24} {:<16} {:<16}",
        "Observed procs (max)",
        report.resources.baseline_process_count_max.map(|v| v.to_string()).unwrap_or_else(|| "n/a".to_owned()),
        report.resources.candidate_process_count_max.map(|v| v.to_string()).unwrap_or_else(|| "n/a".to_owned())
    );

    if !report.processes.added_executables.is_empty()
        || !report.processes.removed_executables.is_empty()
        || !report.processes.top_memory_candidate.is_empty()
    {
        let _ = writeln!(out, "\n{bold}PROCESS OBSERVATIONS{reset}");
        for (exe, n) in &report.processes.added_executables {
            let _ = writeln!(out, "  + {exe} (+{n})");
        }
        for (exe, n) in &report.processes.removed_executables {
            let _ = writeln!(out, "  - {exe} (-{n})");
        }
        if !report.processes.top_memory_candidate.is_empty() {
            let top: Vec<String> = report
                .processes
                .top_memory_candidate
                .iter()
                .map(|(n, b)| format!("{n} ({})", format_bytes(*b)))
                .collect();
            let _ = writeln!(out, "  top RSS (candidate): {}", top.join(", "));
        }
    }

    if !report.workspace.added_paths_in_candidate.is_empty()
        || !report.workspace.removed_paths_in_candidate.is_empty()
    {
        let _ = writeln!(out, "\n{bold}WORKSPACE DIFF{reset}");
        for p in report.workspace.added_paths_in_candidate.iter().take(15) {
            let _ = writeln!(out, "  candidate only: {p}");
        }
        for p in report.workspace.removed_paths_in_candidate.iter().take(15) {
            let _ = writeln!(out, "  baseline only:  {p}");
        }
    }

    if !report.stderr.diff_lines.is_empty() {
        let _ = writeln!(out, "\n{bold}STDERR DIFF{reset}");
        for line in &report.stderr.diff_lines {
            let _ = writeln!(out, "  {} {}", line.kind, line.text);
        }
    }
    if !report.stdout.diff_lines.is_empty() {
        let _ = writeln!(out, "\n{bold}STDOUT DIFF{reset}");
        for line in &report.stdout.diff_lines {
            let _ = writeln!(out, "  {} {}", line.kind, line.text);
        }
    }

    if !report.findings.is_empty() {
        let _ = writeln!(out, "\n{bold}FINDINGS{reset}");
        for f in &report.findings {
            let sev = match f.severity {
                FindingSeverity::High => "HIGH",
                FindingSeverity::Medium => "MEDIUM",
                FindingSeverity::Info => "INFO",
            };
            let _ = writeln!(out, "  [{sev}] {} ({:?})", f.code, f.confidence);
            let _ = writeln!(out, "    {}", f.message);
            for lim in &f.limitations {
                let _ = writeln!(out, "    limit: {lim}");
            }
        }
    }

    if !report.capture_limits.is_empty() {
        let _ = writeln!(out, "\n{bold}CAPTURE LIMITS{reset}");
        for lim in &report.capture_limits {
            let _ = writeln!(out, "  - {lim}");
        }
    }

    let _ = writeln!(out, "\n{bold}IMPORTANT{reset}");
    let _ = writeln!(out, "  {}", report.interpretation_note);
    out
}

/// Renders a GitHub-Flavored Markdown report for a single execution (Job Summary ready).
pub fn render_inspect_markdown(artifact: &LoadedArtifact) -> String {
    let m = &artifact.manifest;
    let mut out = String::new();
    let _ = writeln!(out, "## Capsule Execution `{}`", m.execution_id);
    let _ = writeln!(out, "");
    let _ = writeln!(out, "| Field | Value |");
    let _ = writeln!(out, "|---|---|");
    let _ = writeln!(out, "| Outcome | {} |", format_outcome(&m.outcome));
    let _ = writeln!(out, "| State | `{:?}` |", m.artifact.state);
    let _ = writeln!(out, "| Duration | {} |", format_duration_ns(m.timing.duration_ns));
    let _ = writeln!(
        out,
        "| stdout | {} stored / {} observed{} |",
        format_bytes(m.output.stdout.stored_bytes),
        format_bytes(m.output.stdout.observed_bytes),
        if m.output.stdout.truncated { " (truncated)" } else { "" }
    );
    let _ = writeln!(
        out,
        "| stderr | {} stored / {} observed{} |",
        format_bytes(m.output.stderr.stored_bytes),
        format_bytes(m.output.stderr.observed_bytes),
        if m.output.stderr.truncated { " (truncated)" } else { "" }
    );
    let _ = writeln!(
        out,
        "| Integrity | {} |",
        if artifact.integrity.ok { "verified (matches manifest)" } else { "FAILED" }
    );
    if let Some(ref ws) = artifact.workspace {
        let _ = writeln!(
            out,
            "| Workspace | +{} / ~{} / -{} |",
            ws.created.len(),
            ws.modified.len(),
            ws.deleted.len()
        );
    }
    let tree = render_process_tree(&m.process_observation);
    if !tree.is_empty() {
        let _ = writeln!(out, "\n### Process Observations (`sampled_best_effort`)\n```text");
        for line in tree {
            let _ = writeln!(out, "{line}");
        }
        let _ = writeln!(out, "```");
    }
    let _ = writeln!(out, "\n### Capture Limits");
    for lim in &m.artifact.limitations {
        let _ = writeln!(out, "- {lim}");
    }
    out
}

/// Renders a GitHub-Flavored Markdown comparison report (PR / Job Summary ready).
pub fn render_diff_markdown(report: &DiffReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "## Capsule Execution Comparison — `{}`", fmt_state(report.overall));
    let _ = writeln!(out, "");
    let _ = writeln!(out, "- **Baseline:** `{}`", report.baseline_id);
    let _ = writeln!(out, "- **Candidate:** `{}`", report.candidate_id);
    let _ = writeln!(out, "- **Output diff mode:** `{:?}`", report.output_diff_mode);
    let _ = writeln!(out, "");
    let _ = writeln!(out, "### Resources");
    let _ = writeln!(out, "| Metric | Baseline | Candidate |");
    let _ = writeln!(out, "|---|---|---|");
    let _ = writeln!(
        out,
        "| Wall duration | {} | {} |",
        format_duration_ns(report.timing.baseline_ns),
        format_duration_ns(report.timing.candidate_ns)
    );
    let _ = writeln!(
        out,
        "| Root CPU (`wait4`) | {} | {} |",
        fmt_opt_dur(report.resources.baseline_cpu_ns),
        fmt_opt_dur(report.resources.candidate_cpu_ns)
    );
    let _ = writeln!(
        out,
        "| Root peak RSS (`wait4`) | {} | {} |",
        fmt_opt_bytes(report.resources.baseline_peak_rss_bytes),
        fmt_opt_bytes(report.resources.candidate_peak_rss_bytes)
    );
    let _ = writeln!(
        out,
        "| Tree RSS peak (`sampled`) | {} | {} |",
        fmt_opt_bytes(report.resources.baseline_sampled_tree_rss_bytes),
        fmt_opt_bytes(report.resources.candidate_sampled_tree_rss_bytes)
    );
    if !report.findings.is_empty() {
        let _ = writeln!(out, "\n### Findings");
        for f in &report.findings {
            let sev = match f.severity {
                FindingSeverity::High => "HIGH",
                FindingSeverity::Medium => "MEDIUM",
                FindingSeverity::Info => "INFO",
            };
            let _ = writeln!(out, "- **`[{sev}]` `{}`** (`{:?}`): {}", f.code, f.confidence, f.message);
        }
    }
    if !report.stderr.diff_lines.is_empty() {
        let _ = writeln!(out, "\n### stderr diff\n```diff");
        for line in &report.stderr.diff_lines {
            if line.kind == '@' {
                let _ = writeln!(out, "@@ ... @@");
            } else {
                let _ = writeln!(out, "{}{}", line.kind, line.text);
            }
        }
        let _ = writeln!(out, "```");
    }
    let _ = writeln!(out, "\n> {}", report.interpretation_note);
    out
}

/// Renders a `capsule repeat` flaky-test summary report.
pub fn render_repeat_text(report: &RepeatReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "CAPSULE REPEAT ANALYSIS (group: {})", report.group_id);
    let _ = writeln!(
        out,
        "Runs: {} total | {} passed | {} failed ({:.1}% pass rate)",
        report.total_runs, report.passed, report.failed, report.pass_rate_percent
    );
    let outcomes: Vec<String> = report
        .outcome_distribution
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let _ = writeln!(out, "Outcomes: {}", outcomes.join(", "));
    let _ = writeln!(
        out,
        "stderr clusters: {} exact, {} normalized",
        report.exact_stderr_clusters.len(),
        report.normalized_stderr_clusters.len()
    );
    if let Some(ref d) = report.duration_ns {
        let _ = writeln!(
            out,
            "Duration: min {} / median {} / max {}",
            format_duration_ns(d.min),
            format_duration_ns(d.median),
            format_duration_ns(d.max)
        );
    }
    if let Some(ref r) = report.root_peak_rss_bytes {
        let _ = writeln!(
            out,
            "Root peak RSS: min {} / median {} / max {}",
            format_bytes(r.min),
            format_bytes(r.median),
            format_bytes(r.max)
        );
    }
    if let Some(ref p) = report.observed_process_count {
        let _ = writeln!(out, "Observed procs: min {} / median {} / max {}", p.min, p.median, p.max);
    }
    if report.runs_with_workspace_changes > 0 {
        let _ = writeln!(
            out,
            "Workspace mutations detected in {}/{} runs",
            report.runs_with_workspace_changes, report.total_runs
        );
    }
    let _ = writeln!(out, "Note: {}", report.note);
    out
}

/// Renders `capsule list` rows as a readable table.
pub fn render_list_text(entries: &[IndexEntry]) -> String {
    if entries.is_empty() {
        return "No executions recorded yet.\n".to_owned();
    }
    let mut out = String::new();
    let _ = writeln!(out, "{:<36}  {:<10}  {:<9}  {}", "ID", "OUTCOME", "DURATION", "COMMAND");
    for e in entries {
        let outcome = match (e.outcome_kind.as_str(), e.exit_code) {
            ("exited", Some(code)) => format!("exit {code}"),
            (other, _) => other.to_owned(),
        };
        let label = e
            .label
            .as_deref()
            .map(|l| format!(" [{l}]"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "{:<36}  {:<10}  {:<9}  {}{}",
            e.id,
            outcome,
            format_duration_ns(e.duration_ns),
            e.command_display,
            label
        );
    }
    out
}

/// Renders `capsule verify` output.
pub fn render_verify_text(res: &VerifyResult, target: &str) -> String {
    let mut out = String::new();
    let status = if res.ok { "OK" } else { "FAILED" };
    let _ = writeln!(out, "Verify: {target} -> {status}");
    if let Some(ref sv) = res.schema_version {
        let _ = writeln!(out, "Schema: {sv}");
    }
    let _ = writeln!(out, "Checked files: {}", res.checked_files);
    for w in &res.warnings {
        let _ = writeln!(out, "  warning: {w}");
    }
    for e in &res.errors {
        let _ = writeln!(out, "  error: {e}");
    }
    let _ = writeln!(
        out,
        "Note: SHA-256 verification confirms internal consistency against the manifest; it is not cryptographic proof of origin."
    );
    out
}

/// Renders `capsule doctor` output.
pub fn render_doctor_text(report: &DoctorReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Capsule Doctor — {}",
        if report.healthy { "HEALTHY" } else { "ISSUES DETECTED" }
    );
    for check in &report.checks {
        let tag = if check.ok { "OK" } else { "WARN" };
        let _ = writeln!(out, "  [{tag}] {}: {}", check.name, check.detail);
    }
    if !report.incomplete_staging.is_empty() {
        let _ = writeln!(out, "\nRecoverable incomplete staging directories:");
        for st in &report.incomplete_staging {
            let _ = writeln!(out, "  - {} ({})", st.name, st.path.display());
        }
    }
    out
}

/// Renders diff findings as NDJSON (one JSON object per line).
pub fn render_diff_ndjson(report: &DiffReport) -> serde_json::Result<String> {
    let mut out = String::new();
    for finding in &report.findings {
        out.push_str(&serde_json::to_string(finding)?);
        out.push('\n');
    }
    Ok(out)
}

pub fn format_outcome(outcome: &ExecutionOutcome) -> String {
    match outcome {
        ExecutionOutcome::Exited { code: 0 } => "SUCCESS (exit code 0)".to_owned(),
        ExecutionOutcome::Exited { code } => format!("FAILED (exit code {code})"),
        ExecutionOutcome::Signaled { signal, .. } => format!("SIGNALED (signal {signal})"),
        ExecutionOutcome::TimedOut { escalated_to_kill, .. } => {
            if *escalated_to_kill {
                "TIMED OUT (escalated to SIGKILL)".to_owned()
            } else {
                "TIMED OUT (SIGTERM)".to_owned()
            }
        }
        ExecutionOutcome::Interrupted { signal, .. } => format!("INTERRUPTED (signal {signal})"),
        ExecutionOutcome::LaunchFailed { reason, message } => {
            format!("LAUNCH FAILED ({reason:?}: {message})")
        }
        ExecutionOutcome::SupervisorFailed { reason, message } => {
            format!("SUPERVISOR FAILED ({reason:?}: {message})")
        }
    }
}

pub fn format_duration_ns(ns: u64) -> String {
    if ns < 1_000_000 {
        format!("{} us", ns / 1_000)
    } else if ns < 1_000_000_000 {
        format!("{:.1} ms", ns as f64 / 1_000_000.0)
    } else {
        format!("{:.2} s", ns as f64 / 1_000_000_000.0)
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GiB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn fmt_opt_dur(v: Option<u64>) -> String {
    v.map(format_duration_ns).unwrap_or_else(|| "n/a".to_owned())
}

fn fmt_opt_bytes(v: Option<u64>) -> String {
    v.map(format_bytes).unwrap_or_else(|| "n/a".to_owned())
}

fn fmt_state(s: ComparisonState) -> &'static str {
    match s {
        ComparisonState::Identical => "IDENTICAL",
        ComparisonState::Different => "DIFFERENT",
        ComparisonState::NotCaptured => "NOT CAPTURED",
        ComparisonState::Unavailable => "UNAVAILABLE",
        ComparisonState::Redacted => "REDACTED",
        ComparisonState::Truncated => "TRUNCATED",
    }
}
