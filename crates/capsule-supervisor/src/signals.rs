//! Safe external signal forwarding (`SIGINT`, `SIGTERM`) and process-group signaling.

use std::io;
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;

use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::iterator::{Handle, Signals};

/// Active listener that forwards `SIGINT`/`SIGTERM` into a channel.
///
/// Dropping the guard closes the signal iterator and joins the forwarder thread.
pub struct SignalGuard {
    rx: Receiver<i32>,
    handle: Handle,
    thread: Option<JoinHandle<()>>,
}

impl SignalGuard {
    /// Installs `SIGINT` and `SIGTERM` handlers using `signal-hook`.
    pub fn install() -> io::Result<Self> {
        let mut signals = Signals::new([SIGINT, SIGTERM])?;
        let handle = signals.handle();
        let (tx, rx) = mpsc::channel();

        let thread = std::thread::Builder::new()
            .name("capsule-signals".to_owned())
            .spawn(move || {
                for sig in signals.forever() {
                    if tx.send(sig).is_err() {
                        break;
                    }
                }
            })?;

        Ok(Self {
            rx,
            handle,
            thread: Some(thread),
        })
    }

    /// Returns a pending forwarded signal without blocking.
    pub fn try_recv(&self) -> Option<i32> {
        self.rx.try_recv().ok()
    }
}

impl Drop for SignalGuard {
    fn drop(&mut self) {
        self.handle.close();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Sends `signal` to the supervised process group `-pgid`.
///
/// Returns `Ok(())` when the group has already vanished (`ESRCH`).
///
/// Note: Descendants that detached into a different session or process group
/// will not receive this signal.
pub fn send_process_group_signal(pgid: libc::pid_t, signal: i32) -> io::Result<()> {
    if pgid <= 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("refusing to signal invalid process group id {pgid}"),
        ));
    }

    // SAFETY: Negating a validated positive pgid targets that process group only.
    let rc = unsafe { libc::kill(-pgid, signal) };
    if rc == 0 {
        return Ok(());
    }

    let err = io::Error::last_os_error();
    if err.raw_os_error() == Some(libc::ESRCH) {
        Ok(())
    } else {
        Err(err)
    }
}
