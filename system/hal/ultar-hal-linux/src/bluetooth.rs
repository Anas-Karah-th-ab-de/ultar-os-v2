//! Bluetooth controllers: the list (`sys/class/bluetooth/hciN`) and the raw HCI **user
//! channel** of one controller (`AF_BLUETOOTH`/`BTPROTO_HCI` bound to
//! `HCI_CHANNEL_USER`): the kernel's own host stack lets go of the controller and every
//! H4 packet goes to and from the one process holding the channel (needs
//! `CAP_NET_ADMIN`; the controller must be down – `EBUSY` otherwise).
//!
//! The Ultar kernel has no Bluetooth socket family (`socket()` fails there). It offers
//! each USB Bluetooth controller as a **raw HCI node** `dev/ultar/hciN` instead
//! ([`RawNode`]): the same H4 packets, one per `read`/`write`; only a process holding
//! the kernel right `bluetooth` opens it, one at a time.
#![allow(unsafe_code)]

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::net::addr::{SocketAddrArg, SocketAddrLen, SocketAddrOpaque};
use rustix::net::{AddressFamily, Protocol, SocketType};
use std::num::NonZeroU32;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// `BTPROTO_HCI`.
const BTPROTO_HCI: u32 = 1;
/// `HCI_CHANNEL_USER`.
const HCI_CHANNEL_USER: u16 = 1;
/// The longest H4 packet (ACL: 4 + 65535 is never used by controllers; events ≤ 258).
pub const MAX_PACKET: usize = 4096;

/// The controllers the kernel lists (`hci0` → 0), sorted.
pub fn controllers(root: &Path) -> Vec<u16> {
    let Ok(dir) = std::fs::read_dir(root.join("sys/class/bluetooth")) else {
        return Vec::new();
    };
    let mut out: Vec<u16> = dir
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_prefix("hci")?.parse().ok())
        .collect();
    out.sort_unstable();
    out
}

/// The raw HCI nodes of the Ultar kernel below `root` (`dev/ultar/hciN`), by number.
pub fn ultar_nodes(root: &Path) -> Vec<PathBuf> {
    let dir = root.join("dev/ultar");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut found: Vec<(u16, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_str()?.strip_prefix("hci")?.parse().ok()?;
            Some((n, e.path()))
        })
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, p)| p).collect()
}

/// One H4 packet from `fd`, waiting at most `timeout`; `None` when none came.
fn read_packet(fd: &OwnedFd, timeout: Duration) -> std::io::Result<Option<Vec<u8>>> {
    let ts = Timespec {
        tv_sec: timeout.as_secs() as _,
        tv_nsec: timeout.subsec_nanos() as _,
    };
    let mut fds = [PollFd::new(fd, PollFlags::IN)];
    if poll(&mut fds, Some(&ts))? == 0 {
        return Ok(None);
    }
    let mut buf = vec![0u8; MAX_PACKET];
    let n = match rustix::io::read(fd, &mut buf) {
        Ok(n) => n,
        Err(rustix::io::Errno::AGAIN) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if n == 0 {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    buf.truncate(n);
    Ok(Some(buf))
}

/// What waiting on a transport and a [`Waker`] together brought.
#[derive(Debug, PartialEq, Eq)]
pub enum Wait {
    /// A packet came.
    Packet(Vec<u8>),
    /// Somebody called [`WakeHandle::wake`] (the wake is taken).
    Woken,
    /// The time ran out.
    Timeout,
}

/// The waiting side of a wake-up pipe: a thread that waits for packets also wakes when another
/// thread has news for it (a wish from the service), without waking on a timer for it.
pub struct Waker {
    read: OwnedFd,
    handle: WakeHandle,
}

/// The waking side of a [`Waker`] (clonable, for other threads).
#[derive(Clone)]
pub struct WakeHandle(Arc<OwnedFd>);

impl WakeHandle {
    /// Wakes the waiter (a full pipe already wakes it: then nothing is written).
    pub fn wake(&self) {
        let _ = rustix::io::write(&*self.0, &[1]);
    }
}

impl Waker {
    /// A new pipe, both ends non-blocking and closed on exec.
    pub fn new() -> std::io::Result<Self> {
        use rustix::pipe::{pipe_with, PipeFlags};
        let (read, write) = pipe_with(PipeFlags::NONBLOCK | PipeFlags::CLOEXEC)?;
        Ok(Self {
            read,
            handle: WakeHandle(Arc::new(write)),
        })
    }

    /// The waking side.
    pub fn handle(&self) -> WakeHandle {
        self.handle.clone()
    }

    /// Takes every wake waiting; whether there was one.
    pub fn take(&self) -> bool {
        let mut buf = [0u8; 64];
        let mut any = false;
        while let Ok(n) = rustix::io::read(&self.read, &mut buf) {
            if n == 0 {
                break;
            }
            any = true;
        }
        any
    }

    /// Waits for a wake alone, at most `timeout` (`None`: without end); whether one came.
    pub fn wait(&self, timeout: Option<Duration>) -> std::io::Result<bool> {
        let ts = timeout.map(timespec);
        let mut fds = [PollFd::new(&self.read, PollFlags::IN)];
        poll(&mut fds, ts.as_ref())?;
        Ok(self.take())
    }
}

fn timespec(d: Duration) -> Timespec {
    Timespec {
        tv_sec: d.as_secs() as _,
        tv_nsec: d.subsec_nanos() as _,
    }
}

/// One H4 packet from `fd` or a wake of `waker`, waiting at most `timeout` (`None`: without end).
/// A packet wins over a wake that came at the same time (the wake stays for the next call).
pub fn read_or_wake(
    fd: impl AsFd,
    waker: &Waker,
    timeout: Option<Duration>,
) -> std::io::Result<Wait> {
    let fd = fd.as_fd();
    let ts = timeout.map(timespec);
    let mut fds = [
        PollFd::new(&fd, PollFlags::IN),
        PollFd::new(&waker.read, PollFlags::IN),
    ];
    if poll(&mut fds, ts.as_ref())? == 0 {
        return Ok(Wait::Timeout);
    }
    let (packet, woken) = (!fds[0].revents().is_empty(), !fds[1].revents().is_empty());
    if packet {
        let mut buf = vec![0u8; MAX_PACKET];
        match rustix::io::read(fd, &mut buf) {
            Ok(0) => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                buf.truncate(n);
                return Ok(Wait::Packet(buf));
            }
            Err(rustix::io::Errno::AGAIN) => {}
            Err(e) => return Err(e.into()),
        }
    }
    if woken && waker.take() {
        return Ok(Wait::Woken);
    }
    Ok(Wait::Timeout)
}

/// Writes one H4 packet to `fd` (all of it or an error).
fn write_packet(fd: &OwnedFd, packet: &[u8]) -> std::io::Result<()> {
    let n = rustix::io::write(fd, packet)?;
    if n != packet.len() {
        return Err(std::io::ErrorKind::WriteZero.into());
    }
    Ok(())
}

/// An open raw HCI node of the Ultar kernel (`dev/ultar/hciN`).
pub struct RawNode {
    fd: OwnedFd,
}

impl RawNode {
    /// Opens the node at `path` (`EACCES` without the right, `EBUSY` when open elsewhere).
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let fd = rustix::fs::open(
            path,
            rustix::fs::OFlags::RDWR | rustix::fs::OFlags::CLOEXEC | rustix::fs::OFlags::NONBLOCK,
            rustix::fs::Mode::empty(),
        )?;
        Ok(Self { fd })
    }

    /// One H4 packet, waiting at most `timeout`; `None` when none came.
    pub fn read(&self, timeout: Duration) -> std::io::Result<Option<Vec<u8>>> {
        read_packet(&self.fd, timeout)
    }

    /// One H4 packet or a wake of `waker`, waiting at most `timeout` (`None`: without end).
    pub fn read_or_wake(&self, waker: &Waker, timeout: Option<Duration>) -> std::io::Result<Wait> {
        read_or_wake(&self.fd, waker, timeout)
    }

    /// Writes one H4 packet.
    pub fn write(&self, packet: &[u8]) -> std::io::Result<()> {
        write_packet(&self.fd, packet)
    }
}

/// `struct sockaddr_hci { sa_family_t hci_family; unsigned short hci_dev, hci_channel; }`.
#[repr(C)]
struct SockaddrHci {
    family: u16,
    dev: u16,
    channel: u16,
}

// SAFETY: `with_sockaddr` hands out a pointer to a live, fully initialised
// `sockaddr_hci` with its exact size, valid for the duration of the closure.
unsafe impl SocketAddrArg for SockaddrHci {
    unsafe fn with_sockaddr<R>(
        &self,
        f: impl FnOnce(*const SocketAddrOpaque, SocketAddrLen) -> R,
    ) -> R {
        let len = std::mem::size_of::<SockaddrHci>() as SocketAddrLen;
        f((self as *const SockaddrHci).cast(), len)
    }
}

/// An open HCI user channel.
pub struct UserChannel {
    fd: OwnedFd,
}

impl UserChannel {
    /// Opens the user channel of controller `dev`.
    pub fn open(dev: u16) -> std::io::Result<Self> {
        let proto = NonZeroU32::new(BTPROTO_HCI).map(Protocol::from_raw);
        let fd = rustix::net::socket_with(
            AddressFamily::BLUETOOTH,
            SocketType::RAW,
            rustix::net::SocketFlags::CLOEXEC,
            proto,
        )?;
        let addr = SockaddrHci {
            family: AddressFamily::BLUETOOTH.as_raw(),
            dev,
            channel: HCI_CHANNEL_USER,
        };
        rustix::net::bind(&fd, &addr)?;
        Ok(Self { fd })
    }

    /// One H4 packet, waiting at most `timeout`; `None` when none came.
    pub fn read(&self, timeout: Duration) -> std::io::Result<Option<Vec<u8>>> {
        read_packet(&self.fd, timeout)
    }

    /// One H4 packet or a wake of `waker`, waiting at most `timeout` (`None`: without end).
    pub fn read_or_wake(&self, waker: &Waker, timeout: Option<Duration>) -> std::io::Result<Wait> {
        read_or_wake(&self.fd, waker, timeout)
    }

    /// Writes one H4 packet.
    pub fn write(&self, packet: &[u8]) -> std::io::Result<()> {
        write_packet(&self.fd, packet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wake_ends_the_wait_and_a_packet_wins() {
        use std::time::Instant;
        // a pair of sockets: `shutdown` ends the stream even while a program that another test
        // is just starting still holds a copy of the descriptor (a pipe would stay open)
        let (hci_read, hci_write) = std::os::unix::net::UnixStream::pair().unwrap();
        let waker = Waker::new().unwrap();
        // nothing: the wait runs its time
        let t = Instant::now();
        assert_eq!(
            read_or_wake(&hci_read, &waker, Some(Duration::from_millis(60))).unwrap(),
            Wait::Timeout
        );
        assert!(t.elapsed() >= Duration::from_millis(50));
        // a wake from another thread ends a wait without end at once
        let h = waker.handle();
        let other = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            h.wake();
        });
        let t = Instant::now();
        assert_eq!(read_or_wake(&hci_read, &waker, None).unwrap(), Wait::Woken);
        assert!(t.elapsed() < Duration::from_secs(2));
        other.join().unwrap();
        assert!(!waker.take());
        // two wakes before the look are taken together
        waker.handle().wake();
        waker.handle().wake();
        assert_eq!(read_or_wake(&hci_read, &waker, None).unwrap(), Wait::Woken);
        assert!(!waker.take());
        // a packet and a wake: the packet first, the wake stays
        rustix::io::write(&hci_write, &[4, 0x0e, 1, 0]).unwrap();
        waker.handle().wake();
        assert_eq!(
            read_or_wake(&hci_read, &waker, Some(Duration::ZERO)).unwrap(),
            Wait::Packet(vec![4, 0x0e, 1, 0])
        );
        assert!(waker.wait(Some(Duration::ZERO)).unwrap());
        // the other end gone: an error, not a loop
        hci_write.shutdown(std::net::Shutdown::Write).unwrap();
        assert!(read_or_wake(&hci_read, &waker, Some(Duration::ZERO)).is_err());
    }

    #[test]
    fn controllers_are_listed_from_sysfs() {
        let root = std::env::temp_dir().join(format!("hal-bt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert!(controllers(&root).is_empty());
        for n in ["hci1", "hci0", "hci0:12", "rfkill"] {
            std::fs::create_dir_all(root.join("sys/class/bluetooth").join(n)).unwrap();
        }
        assert_eq!(controllers(&root), vec![0, 1]);
        assert_eq!(std::mem::size_of::<SockaddrHci>(), 6);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ultar_nodes_are_listed_by_number() {
        let root = std::env::temp_dir().join(format!("hal-bt-node-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert!(ultar_nodes(&root).is_empty());
        std::fs::create_dir_all(root.join("dev/ultar/part")).unwrap();
        for n in ["hci2", "hci0", "uinput", "hcix", "hci10"] {
            std::fs::write(root.join("dev/ultar").join(n), b"").unwrap();
        }
        let names: Vec<String> = ultar_nodes(&root)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["hci0", "hci2", "hci10"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_raw_node_carries_whole_packets_and_times_out() {
        let root = std::env::temp_dir().join(format!("hal-bt-fifo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let fifo = root.join("hci0");
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &fifo,
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::from_raw_mode(0o600),
            0,
        )
        .unwrap();
        let node = RawNode::open(&fifo).unwrap();
        assert!(node.read(Duration::from_millis(20)).unwrap().is_none());
        node.write(&[1, 3, 0x0c, 0]).unwrap();
        let got = node.read(Duration::from_millis(500)).unwrap();
        assert_eq!(got.as_deref(), Some(&[1u8, 3, 0x0c, 0][..]));
        assert!(RawNode::open(&root.join("missing")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
