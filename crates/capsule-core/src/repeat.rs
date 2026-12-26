//! Repeated-execution analysis for flaky tests and inconsistent commands.
//!
//! Runs are grouped ONLY when explicitly requested via `capsule repeat --runs N`.
//! Capsule reminds callers that commands may mutate external state across runs.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::artifact::LoadedArtifact;
use crate::diff::normalize_volatile_text;
use crate::execution::ExecutionOutcome;

/// Clustered output signature across repeated runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureCluster {
    pub signature: String,
    pub count: usize,
    pub execution_ids: Vec<String>,
}

/// Summary statistics (min / median / max) for one numeric metric.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetricRange {
    pub min: u64,
    pub median: u64,
    pub max: u64,
}

/// Complete summary report produced by `capsule repeat`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepeatReport {
    pub group_id: String,
    pub total_runs: usize,
    pub passed: usize,
    pub failed: usize,
    pub pass_rate_percent: f64,
    pub outcome_distribution: BTreeMap<String, usize>,
    pub exact_stderr_clusters: Vec<SignatureCluster>,
    pub normalized_stderr_clusters: Vec<SignatureCluster>,
    pub duration_ns: Option<MetricRange>,
    pub root_cpu_ns: Option<MetricRange>,
    pub root_peak_rss_bytes: Option<MetricRange>,
    pub observed_process_count: Option<MetricRange>,
    pub runs_with_workspace_changes: usize,
    pub execution_ids: Vec<String>,
    pub note: String,
}

/// Aggregates a batch of loaded execution artifacts into a [`RepeatReport`].
pub fn summarize_repeats(
    group_id: String,
    artifacts: &[LoadedArtifact],
    normalize_patterns: &[String],
) -> RepeatReport {
    let total_runs = artifacts.len();
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut outcome_distribution: BTreeMap<String, usize> = BTreeMap::new();
    let mut exact_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut norm_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut durations = Vec::new();
    let mut cpus = Vec::new();
    let mut rsses = Vec::new();
    let mut proc_counts = Vec::new();
    let mut runs_with_workspace_changes = 0usize;
    let mut execution_ids = Vec::with_capacity(total_runs);

    for art in artifacts {
        let m = &art.manifest;
        let id = m.execution_id.to_string();
        execution_ids.push(id.clone());

        if m.outcome.is_success() {
            passed += 1;
        } else {
            failed += 1;
        }

        let outcome_label = match &m.outcome {
            ExecutionOutcome::Exited { code } => format!("exit_{code}"),
            ExecutionOutcome::Signaled { signal, .. } => format!("signal_{signal}"),
            ExecutionOutcome::TimedOut { .. } => "timed_out".to_owned(),
            ExecutionOutcome::Interrupted { signal, .. } => format!("interrupted_{signal}"),
            ExecutionOutcome::LaunchFailed { reason, .. } => format!("launch_failed_{reason:?}"),
            ExecutionOutcome::SupervisorFailed { reason, .. } => {
                format!("supervisor_failed_{reason:?}")
            }
        };
        *outcome_distribution.entry(outcome_label).or_insert(0) += 1;

        let exact_sig = m
            .output
            .stderr
            .sha256
            .clone()
            .unwrap_or_else(|| "not_captured".to_owned());
        exact_map.entry(exact_sig).or_default().push(id.clone());

        let stderr_path = art.dir.join(&m.output.stderr.path);
        let norm_sig = match std::fs::read(&stderr_path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                let normalized = normalize_volatile_text(&text, normalize_patterns);
                use sha2::{Digest, Sha256};
                crate::artifact::hex_encode(&Sha256::digest(normalized.as_bytes()))
            }
            Err(_) => "unreadable".to_owned(),
        };
        norm_map.entry(norm_sig).or_default().push(id.clone());

        durations.push(m.timing.duration_ns);
        if let (Some(u), Some(s)) = (
            m.resources.root_wait4.cpu_user_ns,
            m.resources.root_wait4.cpu_system_ns,
        ) {
            cpus.push(u.saturating_add(s));
        }
        if let Some(rss) = m.resources.root_wait4.peak_rss_bytes {
            rsses.push(rss);
        }
        if m.process_observation.mode != "unavailable" {
            proc_counts.push(m.process_observation.observed_processes.len() as u64);
        }
        if let Some(ref ws) = art.workspace
            && !ws.is_clean()
        {
            runs_with_workspace_changes += 1;
        }
    }

    let pass_rate_percent = if total_runs > 0 {
        (passed as f64 / total_runs as f64) * 100.0
    } else {
        0.0
    };

    RepeatReport {
        group_id,
        total_runs,
        passed,
        failed,
        pass_rate_percent,
        outcome_distribution,
        exact_stderr_clusters: to_clusters(exact_map),
        normalized_stderr_clusters: to_clusters(norm_map),
        duration_ns: metric_range(durations),
        root_cpu_ns: metric_range(cpus),
        root_peak_rss_bytes: metric_range(rsses),
        observed_process_count: metric_range(proc_counts),
        runs_with_workspace_changes,
        execution_ids,
        note: "Repeated runs execute the command multiple times; commands may mutate files, databases, or external services.".to_owned(),
    }
}

fn to_clusters(map: BTreeMap<String, Vec<String>>) -> Vec<SignatureCluster> {
    let mut out: Vec<SignatureCluster> = map
        .into_iter()
        .map(|(signature, execution_ids)| SignatureCluster {
            count: execution_ids.len(),
            signature,
            execution_ids,
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.signature.cmp(&b.signature)));
    out
}

fn metric_range(mut vals: Vec<u64>) -> Option<MetricRange> {
    if vals.is_empty() {
        return None;
    }
    vals.sort_unstable();
    let min = vals[0];
    let max = vals[vals.len() - 1];
    let median = vals[vals.len() / 2];
    Some(MetricRange { min, median, max })
}
