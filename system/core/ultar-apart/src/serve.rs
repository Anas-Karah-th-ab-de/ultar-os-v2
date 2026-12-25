//! The helper's side: it gives up its rights, then answers questions until the app is gone.

use std::fs::File;
use std::io::{self, ErrorKind};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_sys::memory::Kept;
use ultar_sys::Resource;

/// What a helper may take.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Longest question in bytes.
    pub question: usize,
    /// Address space (more than the memory used, by the stacks of its threads); never more than
    /// three quarters of the memory the app has.
    pub space: u64,
    /// Longest work on one question.
    pub time: Duration,
}

/// `most`, or three quarters of the memory `meminfo` (`/proc/meminfo`) tells of: the machine's, and
/// in a cell of the Ultar kernel the app's. So a helper that takes more and more runs into its own
/// limit. At the app's the kernel ends whoever asks next, and that may be the window.
fn space(most: u64, meminfo: &str) -> u64 {
    let total = meminfo.lines().find_map(|l| l.strip_prefix("MemTotal:"));
    let kib = total.and_then(|t| t.trim().strip_suffix("kB")?.trim().parse::<u64>().ok());
    kib.map_or(most, |kib| most.min(kib.saturating_mul(768)))
}

/// Gives up what a reader does not need. `false`: a step without which nothing hostile may be
/// read failed. A step the kernel lacks is no failure (the process still has no rights and
/// only its one descriptor).
fn shed(space: u64) -> bool {
    let _ = ultar_sys::set_umask(0o077);
    // when memory runs out in the app's cell, the helper goes and the app stays
    let _ = ultar_sys::raise_oom_score(1000);
    // (without it the system call filter cannot be installed either)
    if ultar_sys::set_no_new_privileges().is_err() {
        return false;
    }
    // Ultar kernel: every right (Linux has none: the call fails there and nothing changes)
    let _ = ultar_sys::ultar_drop_rights(u64::MAX);
    let refused = ultar_sys::seccomp::refuse_dangerous_calls();
    if refused.is_err() || ultar_sys::seccomp::refuse_programs().is_err() {
        return false;
    }
    let _ = ultar_sys::cell::kill_with_parent();
    narrow(Resource::Core, 0);
    narrow(Resource::AddressSpace, space);
    true
}

/// Takes at most `most` of `resource` from now on; what is less already stays (a process with
/// every right could raise it again).
fn narrow(resource: Resource, most: u64) {
    let now = ultar_sys::limit(resource).map_or(u64::MAX, |(soft, _)| soft);
    let _ = ultar_sys::set_limit(resource, most.min(now), most.min(now));
}

/// The last step, once the socket is held: no file can be opened any more, and none gets longer
/// than the memory for the `answer` is. (That has its size before the helper starts and cannot
/// grow, [`Kept`]; whoever writes on gets an error there. So this is one byte more: it holds should
/// the memory ever not.)
fn close_files(answer: &File) {
    let long = answer.metadata().map_or(0, |m| m.len());
    narrow(Resource::FileSize, long + 1);
    narrow(Resource::OpenFiles, 0);
}

/// Ends the process when one question takes longer than `most`: the app may be gone, or not
/// look at the time.
fn watch(most: Duration) -> Option<Arc<AtomicU64>> {
    /// No question.
    const IDLE: u64 = 0;
    let since = Arc::new(AtomicU64::new(IDLE));
    let (seen, zero) = (since.clone(), Instant::now());
    let look = move || loop {
        std::thread::sleep(Duration::from_millis(500));
        let began = seen.load(Ordering::Relaxed);
        let now = zero.elapsed().as_millis() as u64;
        if began != IDLE && now.saturating_sub(began) > most.as_millis() as u64 {
            std::process::exit(3);
        }
    };
    let thread = std::thread::Builder::new().name("watch".into());
    thread.stack_size(64 << 10).spawn(look).ok()?;
    Some(since)
}

/// The memory a helper shares with the app ([`crate::Helper::sharing`]).
pub struct Shared {
    question: OwnedFd,
    /// Where a large answer is written.
    pub answer: File,
}

impl Shared {
    /// Takes it from where it was handed over; a word a library prints does not get into it.
    fn take() -> io::Result<Shared> {
        let question = io::stderr().as_fd().try_clone_to_owned()?;
        let answer = io::stdout().as_fd().try_clone_to_owned()?;
        let _ = ultar_sys::silence();
        Ok(Shared {
            question,
            answer: File::from(answer),
        })
    }

    /// The first `long` bytes of what the app handed over; `None`: it is not so much.
    pub fn question(&self, long: u64) -> Option<Kept> {
        Kept::of(self.question.as_fd(), usize::try_from(long).ok()?).ok()
    }
}

/// The helper: called first thing in `main`, when the program was started with its flag.
/// Answers each question with `answer` until the app closes the socket.
///
/// Exit: 0 when the app is gone, 1 for a broken question, 2 when it could not give up its
/// rights (it read nothing then), 3 when a question took too long.
pub fn serve(limits: &Limits, mut answer: impl FnMut(&[u8]) -> Vec<u8>) -> ExitCode {
    serve_sharing(limits, |_, question| answer(question))
}

/// As [`serve`], for a helper that shares memory with the app.
pub fn serve_sharing(
    limits: &Limits,
    mut answer: impl FnMut(&mut Shared, &[u8]) -> Vec<u8>,
) -> ExitCode {
    let socket = io::stdin().as_fd().try_clone_to_owned();
    let (Ok(socket), Ok(mut shared)) = (socket, Shared::take()) else {
        return ExitCode::from(2);
    };
    let mut socket = UnixStream::from(socket);
    let zero = Instant::now();
    let meminfo = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let shed = shed(space(limits.space, &meminfo));
    let watched = shed.then(|| watch(limits.time)).flatten();
    let Some(since) = watched else {
        return ExitCode::from(2);
    };
    close_files(&shared.answer);
    loop {
        let question = match crate::take(&mut socket, limits.question) {
            Ok(question) => question,
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => return ExitCode::SUCCESS,
            Err(_) => return ExitCode::from(1),
        };
        since.store(zero.elapsed().as_millis() as u64 + 1, Ordering::Relaxed);
        let bytes = answer(&mut shared, &question);
        since.store(0, Ordering::Relaxed);
        if crate::put(&mut socket, &bytes).is_err() {
            return ExitCode::SUCCESS;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_helper_leaves_the_window_a_quarter_of_the_memory() {
        let told = |kib: u64| format!("MemTotal: {kib:>14} kB\nMemFree: 7 kB\n");
        // the app's 512 MiB, and a large machine
        assert_eq!(space(3 << 29, &told(512 << 10)), 384 << 20);
        assert_eq!(space(3 << 29, &told(64 << 20)), 3 << 29);
        for nonsense in ["", "MemTotal: many kB", "MemFree: 1 kB"] {
            assert_eq!(space(7, nonsense), 7, "{nonsense}");
        }
        assert_eq!(space(7, &told(u64::MAX)), 7);
    }
}
