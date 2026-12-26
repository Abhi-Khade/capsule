//! Append-only JSONL event stream with monotonic sequence numbers and bounded
//! backpressure so high-volume observer bursts never stall supervised execution.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Default bounded capacity for asynchronous event forwarding.
pub const DEFAULT_EVENT_CHANNEL_CAPACITY: usize = 1024;

/// One timestamped lifecycle or observer record written to `events.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventRecord {
    pub seq: u64,
    pub offset_ns: u64,
    pub timestamp: DateTime<Utc>,
    #[serde(flatten)]
    pub event: EventKind,
}

/// Typed event payload variants emitted during capture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventKind {
    ExecutionStarted {
        execution_id: String,
    },
    ProcessStarted {
        pid: u32,
        pgid: u32,
    },
    ProcessObserved {
        pid: u32,
        ppid: u32,
        start_ticks: u64,
        state: String,
        executable: Option<String>,
        rss_bytes: Option<u64>,
    },
    StdoutSummary {
        observed_bytes: u64,
        stored_bytes: u64,
        truncated: bool,
        sha256: Option<String>,
    },
    StderrSummary {
        observed_bytes: u64,
        stored_bytes: u64,
        truncated: bool,
        sha256: Option<String>,
    },
    ResourceSample {
        observed_processes: usize,
        total_rss_bytes: Option<u64>,
    },
    SignalForwarded {
        signal: i32,
        pgid: u32,
        escalated_to_kill: bool,
    },
    ExecutionTimedOut {
        signal_sent: i32,
        escalated_to_kill: bool,
    },
    ProcessExited {
        pid: u32,
        exit_code: Option<i32>,
        signal: Option<i32>,
    },
    ExecutionFinished {
        artifact_state: String,
        duration_ns: u64,
    },
    CaptureWarning {
        message: String,
    },
    CaptureFailed {
        message: String,
    },
}

/// Thread-safe handle for emitting events over a bounded channel.
///
/// Drops events and increments `dropped_count` when the writer falls behind,
/// guaranteeing observers never block the command supervisor.
#[derive(Clone)]
pub struct EventEmitter {
    tx: SyncSender<(u64, DateTime<Utc>, EventKind)>,
    started: Instant,
    dropped: Arc<AtomicU64>,
}

impl EventEmitter {
    /// Emits an event without blocking.
    pub fn emit(&self, event: EventKind) {
        let offset_ns = self.started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        let ts = Utc::now();
        match self.tx.try_send((offset_ns, ts, event)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Number of events dropped due to bounded backpressure or closed writer.
    pub fn dropped_count(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

/// Background writer owning `events.jsonl` and monotonic sequence assignment.
pub struct EventLogWriter {
    tx: Option<SyncSender<(u64, DateTime<Utc>, EventKind)>>,
    dropped: Arc<AtomicU64>,
    started: Instant,
    thread: Option<JoinHandle<io::Result<u64>>>,
}

impl EventLogWriter {
    /// Creates `events.jsonl` with restrictive `0600` permissions and starts
    /// its background writer thread.
    pub fn create(path: &Path, started: Instant) -> io::Result<Self> {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(path)?;
        let (tx, rx) =
            mpsc::sync_channel::<(u64, DateTime<Utc>, EventKind)>(DEFAULT_EVENT_CHANNEL_CAPACITY);
        let dropped = Arc::new(AtomicU64::new(0));
        let dropped_clone = dropped.clone();

        let thread = std::thread::Builder::new()
            .name("capsule-events".to_owned())
            .spawn(move || -> io::Result<u64> {
                let mut writer = BufWriter::new(file);
                let mut seq: u64 = 1;
                while let Ok((offset_ns, timestamp, event)) = rx.recv() {
                    let record = EventRecord {
                        seq,
                        offset_ns,
                        timestamp,
                        event,
                    };
                    serde_json::to_writer(&mut writer, &record).map_err(io::Error::other)?;
                    writer.write_all(b"\n")?;
                    seq += 1;
                }
                let dropped_now = dropped_clone.load(Ordering::Relaxed);
                if dropped_now > 0 {
                    let warn = EventRecord {
                        seq,
                        offset_ns: 0,
                        timestamp: Utc::now(),
                        event: EventKind::CaptureWarning {
                            message: format!(
                                "{dropped_now} event(s) dropped because event writer channel was full"
                            ),
                        },
                    };
                    serde_json::to_writer(&mut writer, &warn).map_err(io::Error::other)?;
                    writer.write_all(b"\n")?;
                    seq += 1;
                }
                writer.flush()?;
                let inner: File = writer
                    .into_inner()
                    .map_err(|e| io::Error::other(e.to_string()))?;
                inner.sync_all()?;
                Ok(seq - 1)
            })?;

        Ok(Self {
            tx: Some(tx),
            dropped,
            started,
            thread: Some(thread),
        })
    }

    /// Returns a cheap cloneable emitter handle.
    pub fn emitter(&self) -> EventEmitter {
        EventEmitter {
            tx: self
                .tx
                .as_ref()
                .expect("EventLogWriter already finished")
                .clone(),
            started: self.started,
            dropped: self.dropped.clone(),
        }
    }

    /// Emits a final event directly on the writer.
    pub fn emit(&self, event: EventKind) {
        if let Some(ref tx) = self.tx {
            let offset_ns = self.started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
            if tx.try_send((offset_ns, Utc::now(), event)).is_err() {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Closes the channel, flushes and `fsync`s `events.jsonl`, returning `(written, dropped)`.
    pub fn finish(mut self) -> io::Result<(u64, u64)> {
        drop(self.tx.take());
        let dropped = self.dropped.load(Ordering::Relaxed);
        let written = match self.thread.take() {
            Some(handle) => handle
                .join()
                .map_err(|_| io::Error::other("event writer thread panicked"))??,
            None => 0,
        };
        Ok((written, dropped))
    }
}

/// Reads and parses all records from an `events.jsonl` file.
pub fn read_events(path: &Path) -> io::Result<Vec<EventRecord>> {
    let raw = std::fs::read_to_string(path)?;
    let mut out = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let rec: EventRecord = serde_json::from_str(line)
            .map_err(|e| io::Error::other(format!("invalid event on line {}: {e}", idx + 1)))?;
        out.push(rec);
    }
    Ok(out)
}
