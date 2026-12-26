//! Concurrent fixed-chunk draining for child stdout/stderr pipes.
//!
//! Guarantees:
//! - Both pipes are drained concurrently (never sequentially).
//! - Memory use is bounded to a fixed buffer regardless of output size.
//! - Raw bytes are preserved verbatim (binary, NUL, non-UTF-8).
//! - When an [`OutputLimit`] is reached, excess bytes are NOT stored, `truncated`
//!   is set, and draining continues to EOF to avoid deadlocking the child.
//! - Terminal tee `BrokenPipe` disables tee cleanly without aborting capture.
//! - Sink write or pipe read errors notify the coordinator immediately.

use std::fmt;
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;

use capsule_core::error::SupervisorFailureKind;
use capsule_core::execution::{OutputLimit, OutputPolicy, StreamCaptureResult};

/// Fixed read buffer size per pipe drainer (64 KiB).
pub const CHUNK_SIZE: usize = 65_536;

/// Identifies which OS pipe a drainer owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Stdout,
    Stderr,
}

impl fmt::Display for StreamKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stdout => f.write_str("stdout"),
            Self::Stderr => f.write_str("stderr"),
        }
    }
}

/// Fatal pipe-read or sink-write error reported back to the coordinator.
#[derive(Debug, Clone)]
pub struct StreamError {
    pub stream: StreamKind,
    pub kind: SupervisorFailureKind,
    pub message: String,
}

/// Spawns a dedicated thread draining `reader` in fixed chunks.
pub fn spawn_stream_drainer<R>(
    stream: StreamKind,
    mut reader: R,
    mut sink: Option<Box<dyn Write + Send>>,
    policy: OutputPolicy,
    combined_budget: Option<Arc<AtomicU64>>,
    err_tx: Sender<StreamError>,
) -> JoinHandle<StreamCaptureResult>
where
    R: Read + Send + 'static,
{
    let mut tee_enabled = match stream {
        StreamKind::Stdout => policy.tee_stdout,
        StreamKind::Stderr => policy.tee_stderr,
    };

    let mut per_stream_remaining: Option<u64> = match policy.limit {
        OutputLimit::PerStreamBytes(max) => Some(max),
        _ => None,
    };

    let capture_enabled = policy.capture && sink.is_some();

    std::thread::Builder::new()
        .name(format!("capsule-{stream}"))
        .spawn(move || {
            let mut buf = vec![0u8; CHUNK_SIZE];
            let mut observed_bytes: u64 = 0;
            let mut stored_bytes: u64 = 0;
            let mut truncated = false;
            let mut tee_broken_pipe = false;

            loop {
                let n = match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                    Err(err) => {
                        let _ = err_tx.send(StreamError {
                            stream,
                            kind: SupervisorFailureKind::PipeIo,
                            message: format!("failed reading child {stream} pipe: {err}"),
                        });
                        break;
                    }
                };

                let chunk = &buf[..n];
                observed_bytes = observed_bytes.saturating_add(n as u64);

                // Write to persistence sink up to configured limit.
                if capture_enabled && let Some(ref mut writer) = sink {
                    let allowed = reserve_bytes(
                        n as u64,
                        &mut per_stream_remaining,
                        combined_budget.as_deref(),
                    );
                    if allowed < n as u64 {
                        truncated = true;
                    }
                    if allowed > 0 {
                        if let Err(err) = write_all_retry(writer, &chunk[..allowed as usize]) {
                            let _ = err_tx.send(StreamError {
                                stream,
                                kind: SupervisorFailureKind::OutputWrite,
                                message: format!("failed writing captured {stream}: {err}"),
                            });
                            // Stop persisting to broken sink, keep draining pipe.
                            sink = None;
                        } else {
                            stored_bytes = stored_bytes.saturating_add(allowed);
                        }
                    }
                }

                // Optionally mirror bytes to parent terminal stream.
                if tee_enabled {
                    let tee_result = match stream {
                        StreamKind::Stdout => {
                            let mut out = io::stdout().lock();
                            write_all_retry(&mut out, chunk).and_then(|()| out.flush())
                        }
                        StreamKind::Stderr => {
                            let mut err = io::stderr().lock();
                            write_all_retry(&mut err, chunk).and_then(|()| err.flush())
                        }
                    };
                    if let Err(err) = tee_result {
                        tee_enabled = false;
                        if err.kind() == io::ErrorKind::BrokenPipe {
                            tee_broken_pipe = true;
                        }
                    }
                }
            }

            if let Some(ref mut writer) = sink
                && let Err(err) = writer.flush()
            {
                let _ = err_tx.send(StreamError {
                    stream,
                    kind: SupervisorFailureKind::OutputWrite,
                    message: format!("failed flushing captured {stream}: {err}"),
                });
            }

            StreamCaptureResult {
                captured: policy.capture,
                observed_bytes,
                stored_bytes,
                truncated,
                tee_broken_pipe,
            }
        })
        .expect("failed to spawn stream drainer thread")
}

fn reserve_bytes(
    requested: u64,
    per_stream_remaining: &mut Option<u64>,
    combined_budget: Option<&AtomicU64>,
) -> u64 {
    if let Some(rem) = per_stream_remaining {
        let take = requested.min(*rem);
        *rem -= take;
        return take;
    }

    if let Some(budget) = combined_budget {
        let mut taken = 0u64;
        let _ = budget.try_update(Ordering::AcqRel, Ordering::Acquire, |current| {
            let take = requested.min(current);
            taken = take;
            Some(current - take)
        });
        return taken;
    }

    requested
}

fn write_all_retry<W: Write + ?Sized>(writer: &mut W, mut buf: &[u8]) -> io::Result<()> {
    while !buf.is_empty() {
        match writer.write(buf) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "failed to write whole buffer",
                ));
            }
            Ok(n) => buf = &buf[n..],
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(())
}
