//! Small kernel calls `std` has no API for, each behind a safe function: the kernel log
//! (`syslog(2)`), restart with an argument (`reboot(2)` `RESTART2`), the hardware clock
//! (`RTC_SET_TIME`), the up flag of a network interface (`SIOCGIFFLAGS`/`SIOCSIFFLAGS`),
//! an ICMP echo socket, the switch states of an input device (`EVIOCGSW`), the reset of the Samsung GNSS processor (`drivers/misc/gnss_if`), and a
//! signal that sets a flag and wakes a poll loop through a pipe ([`wake_on_signal`]).
//!
//! Every structure handed to the kernel is a local value of the exact kernel size (64-bit
//! layout, checked in the tests); the only pointers are to such locals or to borrowed slices
//! whose length goes with them.
#![allow(unsafe_code)]

use rustix::io::Errno;
use rustix::ioctl::{ioctl, opcode, NoArg, Opcode, Setter, Updater};
use rustix::net::{AddressFamily, Protocol, SocketType};
use std::ffi::CString;
use std::fs::File;
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::os::fd::{AsFd, IntoRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, Ordering};
use std::time::Duration;

const _: () = assert!(usize::BITS == 64, "64-bit targets only");

/// The log of the Ultar kernel as a file: every line it wrote, and a poll that wakes with the next.
pub const LOG_FILE: &str = "/proc/ultar/protokoll";

/// `SYSLOG_ACTION_READ_ALL`.
const SYSLOG_READ_ALL: i32 = 3;

/// Reads the kernel's log buffer into `buf` (without clearing it); returns the bytes read.
pub fn kernel_log(buf: &mut [u8]) -> io::Result<usize> {
    let len = i32::try_from(buf.len()).unwrap_or(i32::MAX);
    // SAFETY: `klogctl(READ_ALL)` writes at most `len <= buf.len()` bytes into `buf`, which is
    // mutably borrowed for the call.
    let n = unsafe { libc::klogctl(SYSLOG_READ_ALL, buf.as_mut_ptr().cast(), len) };
    usize::try_from(n).map_err(|_| io::Error::last_os_error())
}

/// Writes the file systems' caches out (`sync(2)`).
pub fn sync() {
    rustix::fs::sync();
}

/// Restarts the machine with `argument` (`LINUX_REBOOT_CMD_RESTART2`; Samsung boot loaders
/// read `download` or `recovery`). Returns only on failure.
pub fn restart_with(argument: &str) -> io::Result<()> {
    let arg = CString::new(argument).map_err(|_| io::Error::from(Errno::INVAL))?;
    // SAFETY: the raw `reboot` system call with the two magic numbers, the RESTART2 command and
    // a pointer to a NUL-terminated string (`arg`, alive for the call) the kernel only reads.
    let r = unsafe {
        libc::syscall(
            libc::SYS_reboot,
            libc::LINUX_REBOOT_MAGIC1,
            libc::LINUX_REBOOT_MAGIC2,
            libc::LINUX_REBOOT_CMD_RESTART2,
            arg.as_ptr(),
        )
    };
    if r < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// `struct rtc_time` (the first nine fields of `struct tm`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RtcTime {
    /// Seconds (0–59).
    pub sec: i32,
    /// Minutes (0–59).
    pub min: i32,
    /// Hours (0–23).
    pub hour: i32,
    /// Day of the month (1–31).
    pub mday: i32,
    /// Month (0–11).
    pub mon: i32,
    /// Years since 1900.
    pub year: i32,
    /// Day of the week (unused by most drivers).
    pub wday: i32,
    /// Day of the year (unused by most drivers).
    pub yday: i32,
    /// Daylight saving flag (unused).
    pub isdst: i32,
}

const RTC_SET_TIME: Opcode = opcode::write::<RtcTime>(b'p', 0x0a);

/// Sets the hardware clock `rtc` (an open `/dev/rtc<N>`) to `time` (`RTC_SET_TIME`).
pub fn rtc_set_time(rtc: &File, time: RtcTime) -> io::Result<()> {
    // SAFETY: the opcode encodes the size of `struct rtc_time` (36 bytes, checked); `Setter`
    // passes a pointer to its own copy, which the kernel only reads.
    unsafe { ioctl(rtc, Setter::<RTC_SET_TIME, RtcTime>::new(time)) }?;
    Ok(())
}

/// `struct ifreq` (40 bytes): the name, then the union whose `ifru_flags` is a `short`.
const IFREQ_SIZE: usize = 40;
const IFNAMSIZ: usize = 16;
const SIOCGIFFLAGS: Opcode = 0x8913;
const SIOCSIFFLAGS: Opcode = 0x8914;
const IFF_UP: u16 = 0x1;

fn ifreq(name: &str) -> io::Result<[u8; IFREQ_SIZE]> {
    if name.is_empty() || name.len() >= IFNAMSIZ || name.contains('\0') {
        return Err(io::Error::from(Errno::INVAL));
    }
    let mut req = [0u8; IFREQ_SIZE];
    req[..name.len()].copy_from_slice(name.as_bytes());
    Ok(req)
}

fn flags(req: &[u8; IFREQ_SIZE]) -> u16 {
    u16::from_ne_bytes([req[IFNAMSIZ], req[IFNAMSIZ + 1]])
}

fn inet_socket() -> io::Result<OwnedFd> {
    Ok(rustix::net::socket_with(
        AddressFamily::INET,
        SocketType::DGRAM,
        rustix::net::SocketFlags::CLOEXEC,
        None,
    )?)
}

fn get_flags(sock: &OwnedFd, req: &mut [u8; IFREQ_SIZE]) -> io::Result<()> {
    // SAFETY: `SIOCGIFFLAGS` reads the name from and writes the flags into a `struct ifreq`
    // (40 bytes on 64-bit targets), here the local buffer `req` of exactly that size; the
    // flags member holds no pointer.
    unsafe { ioctl(sock, Updater::<SIOCGIFFLAGS, [u8; IFREQ_SIZE]>::new(req)) }?;
    Ok(())
}

/// Whether interface `name` is up (`IFF_UP`).
pub fn link_is_up(name: &str) -> io::Result<bool> {
    let sock = inet_socket()?;
    let mut req = ifreq(name)?;
    get_flags(&sock, &mut req)?;
    Ok(flags(&req) & IFF_UP != 0)
}

/// Switches interface `name` up or down, keeping its other flags.
pub fn set_link_up(name: &str, up: bool) -> io::Result<()> {
    let sock = inet_socket()?;
    let mut req = ifreq(name)?;
    get_flags(&sock, &mut req)?;
    let now = flags(&req);
    let new = if up { now | IFF_UP } else { now & !IFF_UP };
    req[IFNAMSIZ..IFNAMSIZ + 2].copy_from_slice(&new.to_ne_bytes());
    // SAFETY: `SIOCSIFFLAGS` reads name and flags from the local `struct ifreq` `req` (40 bytes,
    // the kernel size); no pointer member is used.
    unsafe {
        ioctl(
            &sock,
            Updater::<SIOCSIFFLAGS, [u8; IFREQ_SIZE]>::new(&mut req),
        )
    }?;
    Ok(())
}

/// A raw ICMP socket (needs the right to open raw sockets) for echo requests.
#[derive(Debug)]
pub struct IcmpSocket {
    fd: OwnedFd,
}

impl IcmpSocket {
    /// Opens the socket; receiving waits at most `timeout`.
    pub fn open(timeout: Duration) -> io::Result<IcmpSocket> {
        let fd = rustix::net::socket_with(
            AddressFamily::INET,
            SocketType::RAW,
            rustix::net::SocketFlags::CLOEXEC,
            Some(Protocol::from_raw(
                rustix::net::RawProtocol::new(1).ok_or(Errno::INVAL)?,
            )),
        )?;
        let _ = rustix::net::sockopt::set_socket_timeout(
            &fd,
            rustix::net::sockopt::Timeout::Recv,
            Some(timeout),
        );
        Ok(IcmpSocket { fd })
    }

    /// Sends the ICMP message `packet` to `to`.
    pub fn send_to(&self, packet: &[u8], to: Ipv4Addr) -> io::Result<usize> {
        Ok(rustix::net::sendto(
            &self.fd,
            packet,
            rustix::net::SendFlags::empty(),
            &SocketAddrV4::new(to, 0),
        )?)
    }

    /// Receives one IP packet (with its header) into `buf`; `WouldBlock`/`TimedOut` after the
    /// timeout.
    pub fn recv(&self, buf: &mut [u8]) -> io::Result<usize> {
        let (n, _) = rustix::net::recv(&self.fd, buf, rustix::net::RecvFlags::empty())?;
        Ok(n)
    }
}

impl AsFd for IcmpSocket {
    fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

/// `EVIOCGSW(8)`: the switch states of an event device (`SW_*` bits, 64 switches).
const EVIOCGSW8: Opcode = opcode::read::<[u8; 8]>(b'E', 0x1b);

/// The switch states of the event device `dev` (`EVIOCGSW`): bit `SW_*` set when the switch
/// is on (headphone inserted, lid closed, …).
pub fn switch_bits(dev: &File) -> io::Result<[u8; 8]> {
    let mut bits = [0u8; 8];
    // SAFETY: the opcode encodes 8 bytes, the size of `bits`; the kernel writes at most that.
    unsafe { ioctl(dev, Updater::<EVIOCGSW8, [u8; 8]>::new(&mut bits)) }?;
    Ok(bits)
}

/// `GNSS_IOCTL_RESET` of Samsung's `gnss_if` driver (`_IO('K', 0)`).
pub const GNSS_IOCTL_RESET: Opcode = opcode::none(b'K', 0x00);

/// Resets the GNSS processor behind `dev` (an open `/dev/gnss_ipc`).
pub fn gnss_reset(dev: &File) -> io::Result<()> {
    // SAFETY: `_IO` request without argument.
    unsafe { ioctl(dev, NoArg::<GNSS_IOCTL_RESET>::new()) }?;
    Ok(())
}

/// Highest signal number [`wake_on_signal`] accepts.
const MAX_SIGNAL: usize = 64;

#[allow(clippy::declare_interior_mutable_const)]
const NO_FD: AtomicI32 = AtomicI32::new(-1);
#[allow(clippy::declare_interior_mutable_const)]
const NO_FLAG: AtomicPtr<AtomicBool> = AtomicPtr::new(std::ptr::null_mut());
/// Per signal: the descriptor to write one byte to (a duplicate owned here forever).
static WAKE_FDS: [AtomicI32; MAX_SIGNAL + 1] = [NO_FD; MAX_SIGNAL + 1];
/// Per signal: the flag to set (a `&'static AtomicBool`).
static WAKE_FLAGS: [AtomicPtr<AtomicBool>; MAX_SIGNAL + 1] = [NO_FLAG; MAX_SIGNAL + 1];

extern "C" fn on_wake_signal(signal: libc::c_int) {
    let Some(n) = usize::try_from(signal).ok().filter(|n| *n <= MAX_SIGNAL) else {
        return;
    };
    let flag = WAKE_FLAGS[n].load(Ordering::SeqCst);
    // SAFETY: only `wake_on_signal` stores here, and only pointers from a `&'static AtomicBool`.
    if let Some(flag) = unsafe { flag.as_ref() } {
        flag.store(true, Ordering::SeqCst);
    }
    let fd = WAKE_FDS[n].load(Ordering::SeqCst);
    if fd >= 0 {
        let b = [1u8];
        // SAFETY: `write(2)` is async-signal-safe; `fd` is a duplicate this module owns and never
        // closes, `b` is a one-byte local array.
        unsafe { libc::write(fd, b.as_ptr().cast(), 1) };
    }
}

/// From now on, signal `signal` sets `flag` and writes one byte to (a duplicate of) `wake`,
/// e.g. the write end of a non-blocking pipe a poll loop watches. Interrupted system calls are
/// restarted (`SA_RESTART`). A later call for the same signal replaces flag and descriptor
/// (the earlier duplicate stays open).
pub fn wake_on_signal(signal: i32, flag: &'static AtomicBool, wake: impl AsFd) -> io::Result<()> {
    let n = usize::try_from(signal)
        .ok()
        .filter(|n| (1..=MAX_SIGNAL).contains(n))
        .ok_or_else(|| io::Error::from(Errno::INVAL))?;
    let dup = rustix::io::fcntl_dupfd_cloexec(wake, 3)?;
    WAKE_FLAGS[n].store((flag as *const AtomicBool).cast_mut(), Ordering::SeqCst);
    WAKE_FDS[n].store(dup.into_raw_fd(), Ordering::SeqCst);
    // SAFETY: `sigaction` with a zeroed `struct sigaction` (a valid "no flags, empty mask" value)
    // whose handler is `on_wake_signal`, an `extern "C"` function that only touches atomics and
    // calls `write(2)`; the structure is a local the kernel (libc) only reads.
    let r = unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = on_wake_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        action.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut action.sa_mask);
        libc::sigaction(signal, &action, std::ptr::null_mut())
    };
    if r != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Waits up to `timeout_ms` (negative: no limit) until one of `fds` is readable; returns for each
/// whether it is (all `false` after the timeout or when the wait fails).
pub fn wait_readable(fds: &[std::os::fd::BorrowedFd<'_>], timeout_ms: i32) -> Vec<bool> {
    use rustix::event::{poll, PollFd, PollFlags, Timespec};
    let mut pfds: Vec<PollFd<'_>> = fds
        .iter()
        .map(|fd| PollFd::new(fd, PollFlags::IN))
        .collect();
    let timeout = u64::try_from(timeout_ms)
        .ok()
        .and_then(|ms| Timespec::try_from(Duration::from_millis(ms)).ok());
    match poll(&mut pfds, timeout.as_ref()) {
        Ok(n) if n > 0 => pfds
            .iter()
            .map(|p| p.revents().contains(PollFlags::IN))
            .collect(),
        _ => vec![false; fds.len()],
    }
}

/// Makes `command` set the file mode creation mask to `mask` in the child, between `fork` and
/// `exec` (the parent's mask stays as it is).
pub fn set_child_umask(command: &mut std::process::Command, mask: u32) {
    use std::os::unix::process::CommandExt;
    let mask = (mask & 0o777) as libc::mode_t;
    let hook = move || {
        // SAFETY: `umask(2)` takes an integer and touches no memory.
        unsafe { libc::umask(mask) };
        Ok(())
    };
    // SAFETY: the hook runs in the child after `fork`; it only calls `umask(2)`, which is
    // async-signal-safe, does not allocate and takes no lock.
    unsafe { command.pre_exec(hook) };
}

/// Delivers `SIGALRM` to this process after `seconds` (0 cancels); returns the seconds that
/// were left of an earlier alarm.
pub fn alarm(seconds: u32) -> u32 {
    // SAFETY: `alarm(2)` takes an integer and touches no memory.
    unsafe { libc::alarm(seconds) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(tag: &str) -> (std::path::PathBuf, File) {
        let path = std::env::temp_dir().join(format!("hal-kernel-{tag}-{}", std::process::id()));
        std::fs::write(&path, b"").unwrap();
        let file = File::options().read(true).write(true).open(&path).unwrap();
        (path, file)
    }

    #[test]
    fn the_structures_and_opcodes_have_the_kernel_values() {
        assert_eq!(std::mem::size_of::<RtcTime>(), 36);
        assert_eq!(RTC_SET_TIME as u64, 0x4024_700a);
        assert_eq!(GNSS_IOCTL_RESET as u64, 0x4b00);
        assert_eq!(EVIOCGSW8 as u64, 0x8008_451b);
    }

    #[test]
    fn interface_names_are_checked_before_the_kernel_sees_them() {
        assert!(ifreq("").is_err());
        assert!(ifreq("a-name-that-is-too-long").is_err());
        assert!(ifreq("wl\0an").is_err());
        let r = ifreq("wlan0").unwrap();
        assert_eq!(&r[..6], b"wlan0\0");
        assert!(link_is_up("nonexistent-if0").is_err());
        assert!(set_link_up("nonexistent-if0", true).is_err());
    }

    #[test]
    fn the_loopback_link_is_read_where_there_is_one() {
        if std::path::Path::new("/sys/class/net/lo").exists() {
            assert!(link_is_up("lo").is_ok());
        }
    }

    #[test]
    fn device_calls_on_a_regular_file_fail_cleanly() {
        let (path, file) = temp_file("dev");
        assert!(rtc_set_time(&file, RtcTime::default()).is_err());
        assert!(gnss_reset(&file).is_err());
        assert!(switch_bits(&file).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_signal_sets_the_flag_and_wakes_the_pipe() {
        use std::io::Read;
        static FLAG: AtomicBool = AtomicBool::new(false);
        let (mut rd, wr) = std::os::unix::net::UnixStream::pair().unwrap();
        assert!(wake_on_signal(0, &FLAG, &wr).is_err());
        assert!(wake_on_signal(65, &FLAG, &wr).is_err());
        wake_on_signal(libc::SIGUSR2, &FLAG, &wr).unwrap();
        drop(wr);
        // SAFETY: `raise` sends a signal to this thread; the handler installed above only sets
        // the flag and writes one byte.
        assert_eq!(unsafe { libc::raise(libc::SIGUSR2) }, 0);
        assert!(FLAG.load(Ordering::SeqCst));
        let mut b = [0u8; 1];
        rd.read_exact(&mut b).unwrap();
        assert_eq!(b, [1]);
    }

    #[test]
    fn a_child_gets_the_mask_the_parent_keeps_its_own() {
        let before = own_umask();
        let mut cmd = std::process::Command::new("/bin/sh");
        cmd.args(["-c", "umask"]);
        set_child_umask(&mut cmd, 0o077);
        if let Ok(out) = cmd.output() {
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "0077");
        }
        assert_eq!(own_umask(), before);
    }

    /// Reads the mask without changing it (`Umask:` of `/proc/self/status`).
    fn own_umask() -> Option<String> {
        std::fs::read_to_string("/proc/self/status")
            .ok()?
            .lines()
            .find_map(|l| l.strip_prefix("Umask:").map(|v| v.trim().to_string()))
    }

    #[test]
    fn readable_descriptors_are_found() {
        use std::io::Write;
        let (a, _a2) = std::os::unix::net::UnixStream::pair().unwrap();
        let (b, mut b2) = std::os::unix::net::UnixStream::pair().unwrap();
        b2.write_all(b"x").unwrap();
        assert_eq!(
            wait_readable(&[a.as_fd(), b.as_fd()], 100),
            vec![false, true]
        );
        assert_eq!(wait_readable(&[a.as_fd()], 10), vec![false]);
    }

    #[test]
    fn an_alarm_is_set_and_cancelled() {
        assert_eq!(alarm(0), 0);
        alarm(100);
        assert!(alarm(0) >= 99);
    }

    #[test]
    fn a_bad_restart_argument_is_refused_before_the_call() {
        assert!(restart_with("bad\0argument").is_err());
    }

    #[test]
    fn the_kernel_log_is_read_or_refused() {
        let mut buf = vec![0u8; 4096];
        if let Ok(n) = kernel_log(&mut buf) {
            assert!(n <= buf.len());
        }
        let mut empty = [0u8; 0];
        let _ = kernel_log(&mut empty);
    }
}
