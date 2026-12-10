//! Pseudo terminals for remote shells: open a pair, set the window size, make the slave the
//! controlling terminal of a child.
//!
//! All raw calls (`openpty(3)`, `TIOCSWINSZ`, `setsid`/`TIOCSCTTY` between `fork` and `exec`)
//! stay in this file.
#![allow(unsafe_code)]

use std::io;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::process::Command;

fn winsize(rows: u16, cols: u16) -> libc::winsize {
    libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    }
}

/// Opens a pseudo terminal pair with the window size `rows` x `cols`; returns
/// `(master, slave)`.
pub fn open(rows: u16, cols: u16) -> io::Result<(OwnedFd, OwnedFd)> {
    let (mut master, mut slave) = (-1, -1);
    let ws = winsize(rows, cols);
    // SAFETY: `openpty(3)` writes two descriptors into the two local integers; name and termios
    // are null (allowed: "not wanted"), the window size is a local it only reads.
    let r = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null(),
            &ws,
        )
    };
    if r != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success both descriptors are new, open and owned by nobody else.
    Ok(unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) })
}

/// Sets the window size of the terminal behind `fd` (`TIOCSWINSZ`).
pub fn set_window_size(fd: impl AsFd, rows: u16, cols: u16) -> io::Result<()> {
    let ws = winsize(rows, cols);
    // SAFETY: `TIOCSWINSZ` reads one `struct winsize` from the pointer, a local that outlives the
    // call; the descriptor is borrowed and open.
    let r = unsafe { libc::ioctl(fd.as_fd().as_raw_fd(), libc::TIOCSWINSZ as _, &ws) };
    if r != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Makes the child of `command` the leader of a new session whose controlling terminal is its
/// standard input (`setsid` + `TIOCSCTTY` on descriptor 0, between `fork` and `exec`). Set the
/// pseudo terminal slave as stdin before spawning. Errors of both calls are ignored, as a
/// shell still runs without a controlling terminal.
pub fn make_controlling_terminal(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    let hook = || {
        // SAFETY: `setsid(2)` takes no argument; `TIOCSCTTY` takes an integer (0 = do not steal);
        // neither touches memory of this process.
        unsafe {
            libc::setsid();
            libc::ioctl(0, libc::TIOCSCTTY as _, 0);
        }
        Ok(())
    };
    // SAFETY: the hook runs in the child after `fork`; it only calls `setsid(2)` and `ioctl(2)`,
    // both async-signal-safe, and neither allocates nor takes a lock.
    unsafe { command.pre_exec(hook) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winsize_has_the_kernel_layout() {
        assert_eq!(std::mem::size_of::<libc::winsize>(), 8);
        let ws = winsize(24, 80);
        assert_eq!(
            (ws.ws_row, ws.ws_col, ws.ws_xpixel, ws.ws_ypixel),
            (24, 80, 0, 0)
        );
    }

    #[test]
    fn set_window_size_on_a_file_is_not_a_tty() {
        let f = std::fs::File::open("/proc/self/status").unwrap();
        let e = set_window_size(&f, 24, 80).unwrap_err();
        assert_eq!(e.raw_os_error(), Some(libc::ENOTTY));
    }

    #[test]
    fn a_pair_takes_and_reports_its_window_size() {
        // Containers without /dev/pts: nothing to test there.
        let Ok((master, _slave)) = open(30, 100) else {
            return;
        };
        set_window_size(&master, 40, 120).unwrap();
        let mut ws = winsize(0, 0);
        // SAFETY: `TIOCGWINSZ` writes one `struct winsize` into the local.
        let r = unsafe { libc::ioctl(master.as_raw_fd(), libc::TIOCGWINSZ as _, &mut ws) };
        assert_eq!(r, 0);
        assert_eq!((ws.ws_row, ws.ws_col), (40, 120));
    }
}
