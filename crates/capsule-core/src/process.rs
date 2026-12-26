//! Process observation and resource summary types plus defensive `/proc` parsers.
//!
//! All `/proc` sampling is explicitly labeled `sampled_best_effort`. Short-lived
//! descendants may start and exit between samples, and permissions/namespaces
//! may hide fields. Unknown values remain `None` rather than zero.

use serde::{Deserialize, Serialize};

use crate::execution::RootResourceSummary;

/// One best-effort observed process keyed durably by `(pid, start_ticks)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedProcess {
    pub pid: u32,
    pub ppid: u32,
    pub start_ticks: u64,
    pub executable: Option<String>,
    pub cmdline: Option<String>,
    pub state: String,
    pub first_seen_offset_ns: u64,
    pub last_seen_offset_ns: u64,
    pub max_rss_bytes: Option<u64>,
    pub last_cpu_ticks: Option<u64>,
}

/// Summary of `/proc` sampling across the lifetime of an execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessObservationSummary {
    /// `sampled_best_effort` or `unavailable`.
    pub mode: String,
    pub sampling_interval_ms: Option<u64>,
    pub root_pid: Option<u32>,
    pub sample_count: u64,
    pub observed_processes: Vec<ObservedProcess>,
    pub access_failures: u64,
    pub completeness_note: String,
}

impl ProcessObservationSummary {
    /// Honest placeholder when `/proc` sampling was disabled or unavailable.
    pub fn unavailable(root_pid: Option<u32>, reason: &str) -> Self {
        Self {
            mode: "unavailable".to_owned(),
            sampling_interval_ms: None,
            root_pid,
            sample_count: 0,
            observed_processes: Vec::new(),
            access_failures: 0,
            completeness_note: reason.to_owned(),
        }
    }
}

/// Combined resource measurements keeping `wait4` maxima distinct from sampled estimates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceRecord {
    pub root_wait4: RootResourceSummary,
    pub sampled_total_rss_peak_bytes: Option<u64>,
    pub sampled_process_count_max: Option<usize>,
    pub coverage_notes: Vec<String>,
}

impl ResourceRecord {
    pub fn from_root(root_wait4: RootResourceSummary) -> Self {
        let note = root_wait4.coverage_note.clone();
        Self {
            root_wait4,
            sampled_total_rss_peak_bytes: None,
            sampled_process_count_max: None,
            coverage_notes: vec![note],
        }
    }
}

/// Renders observed processes as an ASCII parent/child tree with lifetime & RSS.
pub fn render_process_tree(summary: &ProcessObservationSummary) -> Vec<String> {
    use std::collections::{BTreeMap, HashSet};

    if summary.observed_processes.is_empty() {
        return Vec::new();
    }

    let mut by_key: BTreeMap<u32, &ObservedProcess> = BTreeMap::new();
    let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for p in &summary.observed_processes {
        by_key.entry(p.pid).or_insert(p);
        children.entry(p.ppid).or_default().push(p.pid);
    }
    for kids in children.values_mut() {
        kids.sort();
        kids.dedup();
    }

    let mut roots: Vec<u32> = Vec::new();
    if let Some(root_pid) = summary.root_pid
        && by_key.contains_key(&root_pid)
    {
        roots.push(root_pid);
    } else {
        for p in &summary.observed_processes {
            if !by_key.contains_key(&p.ppid) {
                roots.push(p.pid);
            }
        }
        roots.sort();
        roots.dedup();
    }

    fn walk(
        pid: u32,
        prefix: &str,
        is_last: bool,
        is_root: bool,
        by_key: &BTreeMap<u32, &ObservedProcess>,
        children: &BTreeMap<u32, Vec<u32>>,
        visited: &mut HashSet<u32>,
        out: &mut Vec<String>,
    ) {
        if !visited.insert(pid) {
            return;
        }
        let Some(p) = by_key.get(&pid) else {
            return;
        };
        let connector = if is_root {
            ""
        } else if is_last {
            "└── "
        } else {
            "├── "
        };
        let exe = p
            .executable
            .as_deref()
            .and_then(|s| s.rsplit('/').next())
            .unwrap_or("?");
        let life_ms = p.last_seen_offset_ns.saturating_sub(p.first_seen_offset_ns) as f64 / 1_000_000.0;
        let rss = p
            .max_rss_bytes
            .map(|b| format!(", rss={}", crate::report::format_bytes(b)))
            .unwrap_or_default();
        out.push(format!(
            "{prefix}{connector}{exe} (pid={pid}, state={}, seen={life_ms:.0}ms{rss})",
            p.state
        ));

        if let Some(kids) = children.get(&pid) {
            let next_prefix = if is_root {
                prefix.to_owned()
            } else if is_last {
                format!("{prefix}    ")
            } else {
                format!("{prefix}│   ")
            };
            for (idx, &kid) in kids.iter().enumerate() {
                walk(
                    kid,
                    &next_prefix,
                    idx + 1 == kids.len(),
                    false,
                    by_key,
                    children,
                    visited,
                    out,
                );
            }
        }
    }

    let mut visited = HashSet::new();
    let mut out = Vec::new();
    for (idx, root) in roots.iter().enumerate() {
        walk(
            *root,
            "",
            idx + 1 == roots.len(),
            true,
            &by_key,
            &children,
            &mut visited,
            &mut out,
        );
    }
    out
}

/// Parsed fields from Linux `/proc/<pid>/stat`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcStatSample {
    pub pid: u32,
    pub comm: String,
    pub state: char,
    pub ppid: u32,
    pub utime_ticks: u64,
    pub stime_ticks: u64,
    pub start_ticks: u64,
}

/// Defensively parses `/proc/<pid>/stat`, properly handling spaces and
/// parentheses inside the process `comm` field by splitting on the last `)`.
pub fn parse_proc_stat(content: &str) -> Option<ProcStatSample> {
    let open = content.find('(')?;
    let close = content.rfind(')')?;
    if close <= open {
        return None;
    }

    let pid: u32 = content[..open].trim().parse().ok()?;
    let comm = content[open + 1..close].to_owned();
    let rest: Vec<&str> = content[close + 1..].split_whitespace().collect();
    // After ')': index 0=state, 1=ppid, 11=utime, 12=stime, 19=starttime.
    if rest.len() < 20 {
        return None;
    }

    let state = rest[0].chars().next()?;
    let ppid: u32 = rest[1].parse().ok()?;
    let utime_ticks: u64 = rest[11].parse().ok()?;
    let stime_ticks: u64 = rest[12].parse().ok()?;
    let start_ticks: u64 = rest[19].parse().ok()?;

    Some(ProcStatSample {
        pid,
        comm,
        state,
        ppid,
        utime_ticks,
        stime_ticks,
        start_ticks,
    })
}

/// Extracts `VmRSS` in bytes from `/proc/<pid>/status`.
pub fn parse_proc_status_rss(content: &str) -> Option<u64> {
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let mut parts = rest.split_whitespace();
            let value: u64 = parts.next()?.parse().ok()?;
            let unit = parts.next().unwrap_or("kB");
            return match unit {
                "kB" | "KB" => Some(value.saturating_mul(1024)),
                "B" => Some(value),
                _ => None,
            };
        }
    }
    None
}

/// Renders raw `/proc/<pid>/cmdline` bytes as a space-joined readable string.
pub fn parse_proc_cmdline(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    let trimmed = bytes.strip_suffix(&[0]).unwrap_or(bytes);
    if trimmed.is_empty() {
        return None;
    }
    let joined = trimmed
        .split(|&b| b == 0)
        .map(|part| String::from_utf8_lossy(part))
        .collect::<Vec<_>>()
        .join(" ");
    Some(joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_stat_with_parens_and_spaces_in_comm() {
        let sample = "1234 (my (weird) proc) S 100 100 100 0 -1 4194304 10 0 0 0 12 3 0 0 20 0 1 0 987654 1024 100";
        let parsed = parse_proc_stat(sample).unwrap();
        assert_eq!(parsed.pid, 1234);
        assert_eq!(parsed.comm, "my (weird) proc");
        assert_eq!(parsed.state, 'S');
        assert_eq!(parsed.ppid, 100);
        assert_eq!(parsed.utime_ticks, 12);
        assert_eq!(parsed.stime_ticks, 3);
        assert_eq!(parsed.start_ticks, 987654);

        assert!(parse_proc_stat("malformed").is_none());
        assert!(parse_proc_stat("1 (x) S 1 2 3").is_none());
    }

    #[test]
    fn parses_rss_and_cmdline() {
        assert_eq!(
            parse_proc_status_rss("Name:\tfoo\nVmRSS:\t  4096 kB\n"),
            Some(4096 * 1024)
        );
        assert_eq!(parse_proc_status_rss("Name:\tfoo\n"), None);
        assert_eq!(
            parse_proc_cmdline(b"cargo\0test\0--workspace\0").as_deref(),
            Some("cargo test --workspace")
        );
        assert_eq!(parse_proc_cmdline(b""), None);
    }
}
