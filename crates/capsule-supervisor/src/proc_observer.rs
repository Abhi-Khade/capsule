//! Best-effort `/proc` descendant process sampler (`sampled_best_effort`).
//!
//! Honest limitations:
//! - Short-lived descendants can spawn and exit between samples.
//! - Processes in restricted namespaces or owned by other users may fail reads.
//! - Processes are keyed by `(pid, start_ticks)` to reduce PID-reuse ambiguity.
//! - Never crashes or stalls the supervised command on `/proc` errors.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use capsule_core::events::{EventEmitter, EventKind};
use capsule_core::process::{
    ObservedProcess, ProcStatSample, ProcessObservationSummary, parse_proc_cmdline, parse_proc_stat,
    parse_proc_status_rss,
};

/// Result returned when the background `/proc` sampler finishes.
#[derive(Debug, Clone)]
pub struct ObserverOutput {
    pub summary: ProcessObservationSummary,
    pub sampled_total_rss_peak_bytes: Option<u64>,
    pub sampled_process_count_max: Option<usize>,
}

/// Active background `/proc` sampler guard.
pub struct ProcObserver {
    stop_tx: Option<Sender<()>>,
    thread: Option<JoinHandle<ObserverOutput>>,
    root_pid: u32,
}

impl ProcObserver {
    /// Starts sampling `root_pid` and its visible descendants every `interval`.
    ///
    /// Returns `None` if `/proc` is unavailable or `interval` is zero/unset.
    pub fn start(
        root_pid: u32,
        interval: Duration,
        started: Instant,
        events: Option<EventEmitter>,
    ) -> Option<Self> {
        if interval.is_zero() || !Path::new("/proc/self/stat").is_file() {
            return None;
        }

        let (stop_tx, stop_rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("capsule-proc-observer".to_owned())
            .spawn(move || run_sampler(root_pid, interval, started, stop_rx, events))
            .ok()?;

        Some(Self {
            stop_tx: Some(stop_tx),
            thread: Some(thread),
            root_pid,
        })
    }

    /// Signals the sampler to stop and joins its result.
    pub fn finish(mut self) -> ObserverOutput {
        drop(self.stop_tx.take());
        match self.thread.take().and_then(|h| h.join().ok()) {
            Some(out) => out,
            None => ObserverOutput {
                summary: ProcessObservationSummary::unavailable(
                    Some(self.root_pid),
                    "process observer thread failed",
                ),
                sampled_total_rss_peak_bytes: None,
                sampled_process_count_max: None,
            },
        }
    }
}

fn run_sampler(
    root_pid: u32,
    interval: Duration,
    started: Instant,
    stop_rx: Receiver<()>,
    events: Option<EventEmitter>,
) -> ObserverOutput {
    let mut observed: BTreeMap<(u32, u64), ObservedProcess> = BTreeMap::new();
    let mut sample_count: u64 = 0;
    let mut access_failures: u64 = 0;
    let mut peak_total_rss: Option<u64> = None;
    let mut max_proc_count: Option<usize> = None;

    // Take an immediate initial snapshot before sleeping so fast processes have a chance.
    loop {
        let now_offset = started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        sample_once(
            root_pid,
            now_offset,
            &mut observed,
            &mut access_failures,
            &mut peak_total_rss,
            &mut max_proc_count,
            events.as_ref(),
        );
        sample_count += 1;

        match stop_rx.recv_timeout(interval) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
        }
    }

    let summary = ProcessObservationSummary {
        mode: "sampled_best_effort".to_owned(),
        sampling_interval_ms: Some(interval.as_millis().min(u64::MAX as u128) as u64),
        root_pid: Some(root_pid),
        sample_count,
        observed_processes: observed.into_values().collect(),
        access_failures,
        completeness_note:
            "Best-effort /proc sampling; short-lived descendants may start and exit between samples, and permissions/namespaces may hide fields."
                .to_owned(),
    };

    ObserverOutput {
        summary,
        sampled_total_rss_peak_bytes: peak_total_rss,
        sampled_process_count_max: max_proc_count,
    }
}

fn sample_once(
    root_pid: u32,
    offset_ns: u64,
    observed: &mut BTreeMap<(u32, u64), ObservedProcess>,
    access_failures: &mut u64,
    peak_total_rss: &mut Option<u64>,
    max_proc_count: &mut Option<usize>,
    events: Option<&EventEmitter>,
) {
    let entries = match fs::read_dir("/proc") {
        Ok(e) => e,
        Err(_) => {
            *access_failures += 1;
            return;
        }
    };

    let mut by_pid: BTreeMap<u32, ProcStatSample> = BTreeMap::new();
    let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();

    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid_str) = name.to_str() else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        let stat_path = format!("/proc/{pid}/stat");
        match fs::read_to_string(&stat_path) {
            Ok(content) => {
                if let Some(sample) = parse_proc_stat(&content) {
                    children.entry(sample.ppid).or_default().push(sample.pid);
                    by_pid.insert(sample.pid, sample);
                } else {
                    *access_failures += 1;
                }
            }
            Err(_) => {
                // Vanished PID or permission denied is a normal race in /proc.
                *access_failures += 1;
            }
        }
    }

    if !by_pid.contains_key(&root_pid) {
        return;
    }

    // BFS starting from root_pid (cycle-safe).
    let mut queue = VecDeque::new();
    let mut visited = HashSet::new();
    queue.push_back(root_pid);
    visited.insert(root_pid);

    let mut sample_rss_sum: u64 = 0;
    let mut sample_rss_any = false;
    let mut sample_proc_count: usize = 0;

    while let Some(pid) = queue.pop_front() {
        let Some(stat) = by_pid.get(&pid) else {
            continue;
        };
        sample_proc_count += 1;

        let rss_bytes = fs::read_to_string(format!("/proc/{pid}/status"))
            .ok()
            .and_then(|s| parse_proc_status_rss(&s));
        if let Some(rss) = rss_bytes {
            sample_rss_sum = sample_rss_sum.saturating_add(rss);
            sample_rss_any = true;
        }

        let cpu_ticks = Some(stat.utime_ticks.saturating_add(stat.stime_ticks));
        let key = (stat.pid, stat.start_ticks);

        if let Some(existing) = observed.get_mut(&key) {
            existing.last_seen_offset_ns = offset_ns;
            existing.state = stat.state.to_string();
            existing.last_cpu_ticks = cpu_ticks;
            if let Some(rss) = rss_bytes {
                existing.max_rss_bytes = Some(existing.max_rss_bytes.map_or(rss, |m| m.max(rss)));
            }
        } else {
            let executable = fs::read_link(format!("/proc/{pid}/exe"))
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
                .or_else(|| Some(stat.comm.clone()));
            let cmdline = fs::read(format!("/proc/{pid}/cmdline"))
                .ok()
                .and_then(|b| parse_proc_cmdline(&b));
            if let Some(ev) = events {
                ev.emit(EventKind::ProcessObserved {
                    pid: stat.pid,
                    ppid: stat.ppid,
                    start_ticks: stat.start_ticks,
                    state: stat.state.to_string(),
                    executable: executable.clone(),
                    rss_bytes,
                });
            }
            observed.insert(
                key,
                ObservedProcess {
                    pid: stat.pid,
                    ppid: stat.ppid,
                    start_ticks: stat.start_ticks,
                    executable,
                    cmdline,
                    state: stat.state.to_string(),
                    first_seen_offset_ns: offset_ns,
                    last_seen_offset_ns: offset_ns,
                    max_rss_bytes: rss_bytes,
                    last_cpu_ticks: cpu_ticks,
                },
            );
        }

        if let Some(kids) = children.get(&pid) {
            for &kid in kids {
                if visited.insert(kid) {
                    queue.push_back(kid);
                }
            }
        }
    }

    if sample_rss_any {
        *peak_total_rss = Some(peak_total_rss.map_or(sample_rss_sum, |m| m.max(sample_rss_sum)));
    }
    *max_proc_count = Some(max_proc_count.map_or(sample_proc_count, |m| m.max(sample_proc_count)));

    if let Some(ev) = events {
        ev.emit(EventKind::ResourceSample {
            observed_processes: sample_proc_count,
            total_rss_bytes: sample_rss_any.then_some(sample_rss_sum),
        });
    }
}
