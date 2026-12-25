//! Told when a file of the kernel changes, instead of looking at it every few seconds.
//!
//! Some files of the kernel say when what they show has changed (`POLLPRI`,
//! [`ultar_sys::wait_changed`]); the log of the Ultar kernel does, `/proc/ultar/protokoll`. A
//! thread sleeps in that wait: a machine at rest is not woken for it.

use crate::{Lifecycle, State};
use std::fs::File;
use std::os::fd::AsFd;
use std::path::Path;
use std::sync::Arc;
use std::thread::{Builder, JoinHandle};
use std::time::Duration;
use ultar_sys::{wait_changed, Bell};

/// Starts a thread that calls `tell` at once and then whenever `path` changed, until the service
/// stops. After a change it lets `gather` pass before it calls: a burst of changes is one call, and
/// there is never more than one in that time. A file that never says that it changed (an ordinary
/// one, or none at all) is told of once. `None`: there is no thread.
pub fn on_change(
    lifecycle: &Lifecycle,
    path: &Path,
    gather: Duration,
    mut tell: impl FnMut() + Send + 'static,
) -> Option<JoinHandle<()>> {
    let bell = Arc::new(Bell::new().ok()?);
    let stop = bell.clone();
    if !lifecycle.on_stop(move || stop.ring()) {
        return None;
    }
    let (lifecycle, path) = (lifecycle.clone(), path.to_owned());
    let watch = move || {
        while !lifecycle.is_stopping() {
            // opened before the call: what changes after it was read ends the next wait
            let file = File::open(&path);
            tell();
            let Ok(file) = file else { return };
            let Ok((true, false)) = wait_changed(file.as_fd(), bell.as_fd()) else {
                return;
            };
            lifecycle.wait_for_timeout(State::Stopping, gather);
        }
    };
    let thread = Builder::new().name("ultar-filewatch".into());
    thread.spawn(watch).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StopCause;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn an_ordinary_file_is_told_of_once_and_the_thread_ends_with_the_service() {
        let path = std::env::temp_dir().join(format!("filewatch-{}", std::process::id()));
        std::fs::write(&path, "one\n").unwrap();
        for file in [path.as_path(), Path::new("/nonexistent/log")] {
            let (lifecycle, calls) = (Lifecycle::new(), Arc::new(AtomicU32::new(0)));
            let seen = calls.clone();
            let tell = move || {
                seen.fetch_add(1, Ordering::SeqCst);
            };
            let thread = on_change(&lifecycle, file, Duration::ZERO, tell).unwrap();
            std::fs::write(&path, "one\ntwo\n").unwrap();
            std::thread::sleep(Duration::from_millis(50));
            assert_eq!(calls.load(Ordering::SeqCst), 1, "no turning in circles");
            lifecycle.request_stop(StopCause::Request);
            thread.join().unwrap();
            assert_eq!(calls.load(Ordering::SeqCst), 1);
        }
        std::fs::remove_file(&path).unwrap();
    }
}
