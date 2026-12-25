//! Waiting for descriptors to become readable.

use crate::Errno;
use rustix::event::{eventfd, poll, EventfdFlags, PollFd, PollFlags, Timespec};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::time::Duration;

/// A descriptor that one thread makes readable to wake another that waits in `poll` beside other
/// descriptors (an eventfd): a queue in memory (a channel) has no descriptor of its own, its
/// sender rings the bell after each item. The waiter calls [`Bell::quiet`] *before* it takes the
/// items, so an item that comes after that rings again and no wake-up is lost.
#[derive(Debug)]
pub struct Bell {
    fd: OwnedFd,
}

impl Bell {
    /// A new bell, quiet.
    pub fn new() -> Result<Self, Errno> {
        let fd = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
        Ok(Self { fd })
    }

    /// Makes the bell readable (until [`Bell::quiet`]). Never blocks.
    pub fn ring(&self) {
        // (a full counter – 2^64 - 2 rings unread – still leaves it readable)
        let _ = rustix::io::write(&self.fd, &1u64.to_ne_bytes());
    }

    /// Takes all rings: the bell is not readable afterwards until it rings again. Returns whether
    /// it had rung.
    pub fn quiet(&self) -> bool {
        let mut buf = [0u8; 8];
        matches!(rustix::io::read(&self.fd, &mut buf), Ok(8))
    }
}

impl AsFd for Bell {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

/// Events that count as "readable": data, end of file, error, hang-up.
fn ready_flags() -> PollFlags {
    PollFlags::IN | PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL
}

/// Blocks until at least one of two descriptors is readable (or broken:
/// closed peer, error) and says which. Interrupted waits are repeated.
pub fn wait_readable(first: BorrowedFd<'_>, second: BorrowedFd<'_>) -> Result<(bool, bool), Errno> {
    let ready = PollFlags::IN | PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL;
    let mut fds = [
        PollFd::new(&first, PollFlags::IN),
        PollFd::new(&second, PollFlags::IN),
    ];
    loop {
        match poll(&mut fds, None) {
            Ok(_) => break,
            Err(rustix::io::Errno::INTR) => {}
            Err(errno) => return Err(errno.into()),
        }
    }
    Ok((
        fds[0].revents().intersects(ready),
        fds[1].revents().intersects(ready),
    ))
}

/// Blocks until the kernel says that what `file` shows changed, or `bell` is readable, and says
/// which: (changed, rung). The files of the kernel that tell it do so with `POLLPRI` until they are
/// read or opened again (`/proc/ultar/protokoll` of the Ultar kernel; on Linux `/proc/mounts` or an
/// attribute in `/sys`). Any other file never tells it: then only the bell ends the wait.
pub fn wait_changed(file: BorrowedFd<'_>, bell: BorrowedFd<'_>) -> Result<(bool, bool), Errno> {
    let mut fds = [
        PollFd::new(&file, PollFlags::PRI),
        PollFd::new(&bell, PollFlags::IN),
    ];
    loop {
        match poll(&mut fds, None) {
            Ok(_) => break,
            Err(rustix::io::Errno::INTR) => {}
            Err(errno) => return Err(errno.into()),
        }
    }
    let (said, rung) = (fds[0].revents(), fds[1].revents().intersects(ready_flags()));
    let changed = said.contains(PollFlags::PRI);
    if !changed && !rung {
        // (the file is broken: waiting on would turn in circles)
        return Err(Errno::EBADF);
    }
    Ok((changed, rung))
}

/// Waits until at least one of `fds` is readable (or broken) or `timeout`
/// passed (`None`: no limit) and returns one flag per descriptor.
/// Interrupted waits are repeated with the full timeout again (the caller
/// computes deadlines itself).
pub fn poll_readable(
    fds: &[BorrowedFd<'_>],
    timeout: Option<Duration>,
) -> Result<Vec<bool>, Errno> {
    let mut polled: Vec<PollFd<'_>> = fds
        .iter()
        .map(|fd| PollFd::new(fd, PollFlags::IN))
        .collect();
    let limit = timeout.map(|timeout| Timespec {
        tv_sec: i64::try_from(timeout.as_secs()).unwrap_or(i64::MAX),
        tv_nsec: i64::from(timeout.subsec_nanos()),
    });
    loop {
        match poll(&mut polled, limit.as_ref()) {
            Ok(_) => break,
            Err(rustix::io::Errno::INTR) => {}
            Err(errno) => return Err(errno.into()),
        }
    }
    Ok(polled
        .iter()
        .map(|fd| fd.revents().intersects(ready_flags()))
        .collect())
}
