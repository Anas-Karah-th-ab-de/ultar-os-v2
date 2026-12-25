//! `/dev/net/tun`: a tunnel interface (Linux `TUNSETIFF` with `IFF_TUN | IFF_NO_PI`). Packets routed to it are
//! read by the program that opened it, packets it writes come in as if from a card – with the firewall's
//! default "closed" and the check of impossible senders like there. The VPN (`ultar-vpnd`) is the one user.
//!
//! * open: right `NET_ADMIN`; one tunnel at a time (`EBUSY`); it ends with the last descriptor, its
//!   address and routes with it;
//! * `read`: one packet per call, `write` takes one – IPv4, and IPv6 while that is switched on and the
//!   tunnel has an address of it;
//! * the interface has no link until it got its address (`static …` to `ultar_ipv4`, `tunnel …` to
//!   `ultar_ipv6`).
//!
//! The network layer knows Ethernet only. So the interface plays one: it answers every ARP question
//! itself, with one made-up neighbour, and strips and adds the frame head.

use super::pci::Io;
use super::{EAGAIN, EBUSY, EFAULT, EINVAL};
use crate::driver::{add_net, remove_net, NetDev, Result, NET};
use crate::proc::{self, FdKind};
use crate::syscall::{get, with};
use crate::waitkey::Key;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;

/// Name below `/dev/`.
pub const NODE: &str = "net/tun";
const TUNSETIFF: u64 = 0x4004_54ca;
/// `IFF_TUN | IFF_NO_PI`
const FLAGS: u16 = 0x1001;
const EBADFD: i64 = 77;
/// Packets waiting in each direction.
const MAX_WAITING: usize = 512;
/// Largest packet (the receive buffer of the network layer takes 2048 bytes).
const MAX_PACKET: usize = 1500;
/// The interface and the neighbour behind it.
const MAC: [u8; 6] = [2, 0, 0x55, 0x4c, 0, 1];
const PEER: [u8; 6] = [2, 0, 0x55, 0x4c, 0, 2];

/// The tunnel, shared by the descriptor and the interface.
struct Shared {
    name: String,
    up: AtomicBool,
    /// packets for the program
    out: Mutex<VecDeque<Vec<u8>>>,
    /// Ethernet frames for the network layer
    inward: Mutex<VecDeque<Vec<u8>>>,
}

/// An open descriptor of the node: without a tunnel until `TUNSETIFF`.
pub struct TunFd(Mutex<Option<Arc<Shared>>>);

impl Drop for TunFd {
    fn drop(&mut self) {
        if let Some(t) = self.0.lock().take() {
            let n = crate::vpn::tunnel();
            crate::vpn::set_tunnel(None);
            drop(remove_net(&t.name));
            if let Some(n) = n {
                crate::ip6::forget(n);
            }
        }
    }
}

impl TunFd {
    fn tunnel(&self) -> Option<Arc<Shared>> {
        self.0.lock().clone()
    }

    /// Whether a read would not wait (`poll`).
    pub fn ready(&self) -> bool {
        self.tunnel().is_none_or(|t| !t.out.lock().is_empty())
    }
}

struct Nic {
    shared: Arc<Shared>,
    /// the descriptor that waits for packets
    key: Key,
}

/// Puts `x` into `q` if there is room.
fn put(q: &Mutex<VecDeque<Vec<u8>>>, x: Vec<u8>) -> bool {
    let mut q = q.lock();
    let room = q.len() < MAX_WAITING && crate::heap::fallible(|| q.try_reserve(1)).is_ok();
    if room {
        q.push_back(x);
    }
    room
}

/// The answer to the ARP question in `f`: whatever is asked for is at [`PEER`].
fn arp_answer(f: &[u8]) -> Option<Vec<u8>> {
    let q = f.get(14..42).filter(|q| q[6..8] == [0, 1])?;
    let mut a = Vec::from([0u8, 1, 8, 0, 6, 4, 0, 2]);
    a.extend_from_slice(&PEER);
    a.extend_from_slice(&q[24..28]);
    a.extend_from_slice(&q[8..18]);
    Some(crate::net::eth(MAC, PEER, 0x0806, &a))
}

impl NetDev for Nic {
    fn name(&self) -> String {
        self.shared.name.clone()
    }
    fn mac(&self) -> [u8; 6] {
        MAC
    }
    fn send(&mut self, f: &[u8]) -> Result<()> {
        match f.get(12..14) {
            Some([8, 6]) => {
                if let Some(a) = arp_answer(f) {
                    put(&self.shared.inward, a);
                }
            }
            Some(kind @ ([8, 0] | [0x86, 0xdd])) => {
                // without the filling of a short frame
                let p = &f[14..];
                let end = if kind[0] == 8 { crate::firewall::ipv4(p).map(|k| k.ende) } else { ultar_ip6::packet::parse(p).map(|h| h.end) };
                let Some(p) = end.and_then(|e| p.get(..e)) else { return Ok(()) };
                // waits like a full ring: the network layer keeps the packet (`tx_full`)
                if !put(&self.shared.out, Vec::from(p)) {
                    return Err(String::from("tunnel full"));
                }
                self.key.changed(crate::kernspeed::Src::Udp);
            }
            _ => {}
        }
        Ok(())
    }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        let f = self.shared.inward.lock().pop_front()?;
        let n = f.len().min(buf.len());
        buf[..n].copy_from_slice(&f[..n]);
        Some(n)
    }
    fn link(&self) -> Option<bool> {
        Some(self.shared.up.load(Ordering::Relaxed))
    }
    fn driver(&self) -> &'static str {
        "tun"
    }
    fn tx_full(&self) -> bool {
        self.shared.out.lock().len() >= MAX_WAITING
    }
    fn tunnel(&self) -> bool {
        true
    }
    fn set_up(&mut self) {
        self.shared.up.store(true, Ordering::Relaxed);
    }
}

/// Opens the node (the caller holds the right).
pub fn open() -> FdKind {
    FdKind::Tun(Arc::new(TunFd(Mutex::new(None))))
}

/// The descriptor `fd` and whether it is non-blocking.
fn handle(fd: u64) -> Option<(Arc<TunFd>, bool)> {
    with(|p| match p.fd(fd) {
        Some(proc::Fd { kind: FdKind::Tun(t), flags, .. }) => Some((t.clone(), *flags & 0x800 != 0)),
        _ => None,
    })
    .flatten()
}

/// `ioctl` on the node; `None`: `fd` is not one, or a request every descriptor knows.
pub fn sys_ioctl(fd: u64, req: u64, arg: u64) -> Option<i64> {
    let (t, _) = handle(fd)?;
    (req & 0xffff_ffff == TUNSETIFF).then(|| make(&t, arg).map_or_else(|e| e, |()| 0))
}

/// The interface name in a `struct ifreq`: letters of the names the system itself gives.
fn wished_name(b: &[u8]) -> Option<String> {
    let end = b.iter().position(|c| *c == 0).filter(|n| *n > 0)?;
    let ok = b[..end].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-');
    (ok && b[0].is_ascii_lowercase()).then(|| b[..end].iter().map(|c| *c as char).collect())
}

/// `TUNSETIFF`: the interface comes into being.
fn make(fd: &Arc<TunFd>, arg: u64) -> core::result::Result<(), i64> {
    let b = get(arg, 18).ok_or(-EFAULT)?;
    let name = wished_name(&b[..16]).filter(|_| u16::from_le_bytes([b[16], b[17]]) == FLAGS).ok_or(-EINVAL)?;
    let mut slot = fd.0.lock();
    if slot.is_some() {
        return Err(-EINVAL);
    }
    if NET.lock().iter().any(|d| !d.detached() && (d.tunnel() || d.name() == name)) {
        return Err(-EBUSY);
    }
    crate::heap::kernel(|| {
        let shared = Arc::new(Shared { name, up: AtomicBool::new(false), out: Mutex::new(VecDeque::new()), inward: Mutex::new(VecDeque::new()) });
        *slot = Some(shared.clone());
        let n = add_net(Box::new(Nic { shared, key: Key::of(fd) }));
        crate::net::set_mtu(n, MAX_PACKET as u32);
        crate::vpn::set_tunnel(Some(n));
    });
    Ok(())
}

/// `read` on the node; `None` if `fd` is not one.
pub fn sys_read(fd: u64, buf: u64, n: u64) -> Option<Io> {
    let (h, nonblock) = handle(fd)?;
    let Some(t) = h.tunnel() else { return Some(Io::Val(-EBADFD)) };
    // read before the look at the queue: a packet that comes right after still ends the wait
    let seen = Key::of(&h).seen();
    let Some(p) = t.out.lock().pop_front() else {
        return Some(if nonblock { Io::Val(-EAGAIN) } else { Io::Block(seen) });
    };
    // like Linux: a buffer too small gets the beginning
    let p = &p[..p.len().min(n as usize)];
    let ok = with(|q| proc::write_user(q.space(), buf, p)).unwrap_or(false);
    Some(Io::Val(if ok { p.len() as i64 } else { -EFAULT }))
}

/// `write` on the node; `None` if `fd` is not one.
pub fn sys_write(fd: u64, buf: u64, n: u64) -> Option<i64> {
    let (h, _) = handle(fd)?;
    let Some(t) = h.tunnel() else { return Some(-EBADFD) };
    if n == 0 || n as usize > MAX_PACKET {
        return Some(-EINVAL);
    }
    let Some(p) = get(buf, n as usize) else { return Some(-EFAULT) };
    let kind = match p[0] >> 4 {
        4 => 0x0800,
        6 => crate::ip6::ETHERTYPE,
        _ => return Some(n as i64),
    };
    // (only while it has its address)
    if t.up.load(Ordering::Relaxed) {
        crate::heap::kernel(|| put(&t.inward, crate::net::eth(MAC, PEER, kind, &p)));
        crate::socket::poll();
    }
    Some(n as i64)
}
