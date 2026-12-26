//! Route netlink (`AF_NETLINK`/`NETLINK_ROUTE`), read only: the dumps of links, addresses and
//! routes that `ip addr`, `ip link` and `ip route` (busybox, iproute2) ask for. Changes over netlink
//! are refused (`EOPNOTSUPP`): addresses come from DHCP or the network settings (`netd`).
//!
//! The socket is a queue of datagrams (like the device-event socket): a request written to it is
//! answered at once by the replies put into its read queue.

use crate::pipe::Pipe;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::Ordering;
use spin::Mutex;

/// `NETLINK_ROUTE`.
pub const NETLINK_ROUTE: u64 = 0;
/// Room of one socket's read queue.
const QUEUE: u64 = 256 * 1024;
/// Most route sockets open at once.
const MAX_SOCKETS: usize = 64;

const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;
const NLM_F_MULTI: u16 = 2;
const NLM_F_ACK: u16 = 4;
const NLM_F_DUMP: u16 = 0x300;
const RTM_NEWLINK: u16 = 16;
const RTM_GETLINK: u16 = 18;
const RTM_NEWADDR: u16 = 20;
const RTM_GETADDR: u16 = 22;
const RTM_NEWROUTE: u16 = 24;
const RTM_GETROUTE: u16 = 26;
const EOPNOTSUPP: i32 = 95;
const AF_INET: u8 = 2;
const AF_INET6: u8 = 10;

/// An open netlink socket of this module: its queue, whether it speaks Generic Netlink (`genl.rs`)
/// and the multicast groups it joined (bit n = group n).
struct Sock {
    pipe: Weak<Pipe>,
    generic: bool,
    groups: u32,
}

impl Sock {
    fn live(&self) -> bool {
        self.pipe.upgrade().is_some_and(|p| p.readers.load(Ordering::SeqCst) > 0)
    }
}

static SOCKETS: Mutex<Vec<Sock>> = Mutex::new(Vec::new());

/// `socket(AF_NETLINK, SOCK_RAW|SOCK_DGRAM, NETLINK_ROUTE or NETLINK_GENERIC)`.
pub fn socket(typ: u64, proto: u64) -> i64 {
    use crate::proc::{Fd, FdKind};
    if !matches!(typ & 0xf, 2 | 3) {
        return -93;
    }
    let p = crate::heap::kernel(|| Pipe::packets(QUEUE));
    p.readers.store(1, Ordering::SeqCst);
    p.writers.store(1, Ordering::SeqCst);
    {
        let mut list = SOCKETS.lock();
        list.retain(Sock::live);
        if list.len() >= MAX_SOCKETS {
            return -105;
        }
        let generic = proto == crate::genl::NETLINK_GENERIC;
        crate::heap::kernel(|| list.push(Sock { pipe: Arc::downgrade(&p), generic, groups: 0 }));
    }
    let flags = 2 | (typ as u32 & 0x800);
    crate::syscall::with(|pr| pr.add_fd(Fd { kind: FdKind::PipeR(p), cloexec: typ & 0x80000 != 0, flags }, 0)).unwrap_or(-9)
}

/// The queue of `fd` if it is a route socket of the calling process.
pub fn route_fd(fd: u64) -> Option<Arc<Pipe>> {
    use crate::proc::FdKind;
    // the usual case – no route socket open anywhere – costs no look at the descriptors
    {
        let mut list = SOCKETS.lock();
        list.retain(Sock::live);
        if list.is_empty() {
            return None;
        }
    }
    let p = crate::syscall::with(|pr| match pr.fd(fd).map(|d| &d.kind) {
        Some(FdKind::PipeR(p)) => Some(p.clone()),
        _ => None,
    })??;
    SOCKETS.lock().iter().any(|s| core::ptr::eq(s.pipe.as_ptr(), Arc::as_ptr(&p))).then_some(p)
}

fn is_generic(p: &Arc<Pipe>) -> bool {
    SOCKETS.lock().iter().any(|s| s.generic && core::ptr::eq(s.pipe.as_ptr(), Arc::as_ptr(p)))
}

/// Whether any Generic Netlink socket is open (cheap check before building events).
pub fn any_generic() -> bool {
    SOCKETS.lock().iter().any(|s| s.generic && s.live())
}

/// An event for every Generic Netlink socket that joined `group`.
pub fn multicast(group: u32, msg: &[u8]) {
    let targets: Vec<Arc<Pipe>> = SOCKETS.lock().iter().filter(|s| s.generic && s.groups & (1 << group) != 0).filter_map(|s| s.pipe.upgrade()).collect();
    for p in targets {
        p.push_packet(msg); // (wakes the receiver waiting in poll())
    }
}

/// `setsockopt(SOL_NETLINK, NETLINK_ADD_MEMBERSHIP/NETLINK_DROP_MEMBERSHIP, group)` on a socket of
/// this module. `None`: not one of them.
pub fn setsockopt(fd: u64, level: u64, opt: u64, val: u64, len: u64) -> Option<i64> {
    const SOL_NETLINK: u64 = 270;
    let p = route_fd(fd)?;
    if level != SOL_NETLINK || !matches!(opt, 1 | 2) {
        return Some(crate::sockopt::ignored(crate::sockopt::Family::Kernel, level, opt).map_or_else(|e| e, |()| 0));
    }
    if len < 4 {
        return Some(-22);
    }
    let Some(v) = crate::syscall::get(val, 4) else { return Some(-14) };
    let group = u32::from_le_bytes([v[0], v[1], v[2], v[3]]);
    if !(1..32).contains(&group) {
        return Some(-22);
    }
    if opt == 1 && is_generic(&p) && !crate::genl::may_listen() {
        return Some(-1); // EPERM
    }
    for s in SOCKETS.lock().iter_mut().filter(|s| core::ptr::eq(s.pipe.as_ptr(), Arc::as_ptr(&p))) {
        if opt == 1 {
            s.groups |= 1 << group;
        } else {
            s.groups &= !(1 << group);
        }
    }
    Some(0)
}

/// The socket's own address (`getsockname`, the sender of every reply): `sockaddr_nl` with the port id.
pub fn own_addr() -> [u8; 12] {
    let mut a = [0u8; 12];
    a[0..2].copy_from_slice(&16u16.to_le_bytes());
    a[4..8].copy_from_slice(&port().to_le_bytes());
    a
}

/// The kernel's address (`recvmsg` names it as the sender).
pub fn kernel_addr() -> [u8; 12] {
    let mut a = [0u8; 12];
    a[0..2].copy_from_slice(&16u16.to_le_bytes());
    a
}

fn port() -> u32 {
    crate::syscall::with(|p| p.tgid as u32).unwrap_or(0)
}

/// One message: header, fixed part, attributes; aligned to 4 bytes.
struct Msg(Vec<u8>);

impl Msg {
    fn new(typ: u16, flags: u16, seq: u32, body: &[u8]) -> Msg {
        let mut v = Vec::with_capacity(64);
        v.extend_from_slice(&0u32.to_le_bytes());
        v.extend_from_slice(&typ.to_le_bytes());
        v.extend_from_slice(&flags.to_le_bytes());
        v.extend_from_slice(&seq.to_le_bytes());
        v.extend_from_slice(&port().to_le_bytes());
        v.extend_from_slice(body);
        Msg(v)
    }
    fn attr(mut self, typ: u16, data: &[u8]) -> Msg {
        let len = 4 + data.len();
        self.0.extend_from_slice(&(len as u16).to_le_bytes());
        self.0.extend_from_slice(&typ.to_le_bytes());
        self.0.extend_from_slice(data);
        while !self.0.len().is_multiple_of(4) {
            self.0.push(0);
        }
        self
    }
    fn finish(mut self, out: &mut Vec<u8>) {
        let len = self.0.len() as u32;
        self.0[0..4].copy_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&self.0);
    }
}

/// Writes the messages of one dump.
type Dump = fn(u32, &mut Vec<u8>);

fn cstr(s: &str) -> Vec<u8> {
    let mut v = Vec::from(s.as_bytes());
    v.push(0);
    v
}

/// Whether the caller lives in the host's network namespace. The network cards, their addresses
/// and the routes belong to it; every other namespace has only its own loopback (isolation/net.rs).
fn host_namespace() -> bool {
    crate::isolation::net::NetView::current().ns == crate::isolation::net::HOST
}

/// The links of the caller's network namespace: (index, name, mac, loopback, up).
fn links() -> Vec<(u32, alloc::string::String, [u8; 6], bool, bool)> {
    let mut v = alloc::vec![(1, alloc::string::String::from("lo"), [0u8; 6], true, true)];
    if !host_namespace() {
        return v;
    }
    // (not one that was pulled out, as in `net::dev_text`)
    for (i, d) in crate::driver::NET.lock().iter().enumerate().filter(|(_, d)| !d.detached()) {
        v.push((i as u32 + 2, d.name(), d.mac(), false, d.link().unwrap_or(true)));
    }
    v
}

fn dump_links(seq: u32, out: &mut Vec<u8>) {
    for (index, name, mac, lo, up) in links() {
        // IFF_UP | IFF_RUNNING | IFF_LOWER_UP, loopback or broadcast + multicast
        let flags: u32 = if lo { 0x1 | 0x8 | 0x40 | 0x10000 } else { 0x1 | 0x2 | 0x1000 | if up { 0x40 | 0x10000 } else { 0 } };
        let mut body = [0u8; 16];
        body[2..4].copy_from_slice(&(if lo { 772u16 } else { 1 }).to_le_bytes());
        body[4..8].copy_from_slice(&index.to_le_bytes());
        body[8..12].copy_from_slice(&flags.to_le_bytes());
        let mtu: u32 = if lo { 65536 } else { crate::net::mtu(index as usize - 2) };
        let oper: u8 = if up { 6 } else { 2 };
        Msg::new(RTM_NEWLINK, NLM_F_MULTI, seq, &body)
            .attr(3, &cstr(&name))
            .attr(4, &mtu.to_le_bytes())
            .attr(13, &1000u32.to_le_bytes())
            .attr(16, &[oper])
            .attr(1, &mac)
            .attr(2, &if lo { [0u8; 6] } else { [0xff; 6] })
            .finish(out);
    }
}

fn prefix(mask: [u8; 4]) -> u8 {
    u32::from_be_bytes(mask).count_ones() as u8
}

fn dump_addrs(seq: u32, out: &mut Vec<u8>) {
    let addr = |out: &mut Vec<u8>, index: u32, ip: [u8; 4], plen: u8, scope: u8, label: &str, brd: Option<[u8; 4]>| {
        let mut body = [0u8; 8];
        body[0] = AF_INET;
        body[1] = plen;
        body[3] = scope;
        body[4..8].copy_from_slice(&index.to_le_bytes());
        let mut m = Msg::new(RTM_NEWADDR, NLM_F_MULTI, seq, &body).attr(1, &ip).attr(2, &ip);
        if let Some(b) = brd {
            m = m.attr(4, &b);
        }
        m.attr(3, &cstr(label)).finish(out);
    };
    addr(out, 1, [127, 0, 0, 1], 8, 254, "lo", None);
    // every interface with an address (route.rs)
    let all = links();
    for (nic, c, _) in crate::dhcp::configs() {
        if let Some((index, name, ..)) = all.iter().find(|l| l.0 == nic as u32 + 2) {
            let m = u32::from_be_bytes(c.mask);
            let brd = (u32::from_be_bytes(c.ip) & m | !m).to_be_bytes();
            addr(out, *index, c.ip, prefix(c.mask), 0, name, Some(brd));
        }
    }
}

fn dump_routes(seq: u32, out: &mut Vec<u8>) {
    if !host_namespace() {
        return;
    }
    // the whole table: connected networks, default routes by metric, routes of the network service
    for r in crate::route::table() {
        let Some(c) = crate::dhcp::if_config(r.nic) else { continue };
        let len = prefix(r.mask);
        let (scope, proto) = if r.gw == [0; 4] { (253, 2) } else { (0, 16) };
        // family, dst_len, src_len, tos, table main, protocol, scope, type unicast; flags
        let body = [AF_INET, len, 0, 0, 254, proto, scope, 1, 0, 0, 0, 0];
        let mut m = Msg::new(RTM_NEWROUTE, NLM_F_MULTI, seq, &body).attr(15, &254u32.to_le_bytes());
        if len != 0 {
            m = m.attr(1, &r.dst);
        }
        m = if r.gw == [0; 4] { m.attr(7, &c.ip) } else { m.attr(5, &r.gw) };
        m.attr(6, &r.metric.to_le_bytes()).attr(4, &(r.nic as u32 + 2).to_le_bytes()).finish(out);
    }
}

/// The IPv6 addresses (`ip6.rs`).
fn dump_addrs6(seq: u32, out: &mut Vec<u8>) {
    let addr = |out: &mut Vec<u8>, index: u32, ip: [u8; 16], plen: u8, scope: u8| {
        let mut body = [AF_INET6, plen, 0x80, scope, 0, 0, 0, 0];
        body[4..8].copy_from_slice(&index.to_le_bytes());
        Msg::new(RTM_NEWADDR, NLM_F_MULTI, seq, &body).attr(1, &ip).finish(out);
    };
    addr(out, 1, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], 128, 254);
    for (index, _, _, lo, _) in links() {
        if !lo {
            for (ip, plen, link_local) in crate::ip6::addresses(index as usize - 2) {
                addr(out, index, ip, plen, if link_local { 253 } else { 0 });
            }
        }
    }
}

fn dump_routes6(seq: u32, out: &mut Vec<u8>) {
    if !host_namespace() {
        return;
    }
    for (dst, len, via, nic) in crate::ip6::routes() {
        // learned from a router (RTPROT_RA)
        let body = [AF_INET6, len, 0, 0, 254, 9, 0, 1, 0, 0, 0, 0];
        let mut m = Msg::new(RTM_NEWROUTE, NLM_F_MULTI, seq, &body).attr(15, &254u32.to_le_bytes());
        if len != 0 {
            m = m.attr(1, &dst);
        }
        if via != [0; 16] {
            m = m.attr(5, &via);
        }
        m.attr(4, &(nic as u32 + 2).to_le_bytes()).finish(out);
    }
}

/// A request written to a route socket (`send`, `sendto`, `sendmsg`, `write`); the replies go into
/// the socket's read queue. Returns the bytes taken.
pub fn request(p: &Arc<Pipe>, data: &[u8]) -> i64 {
    if is_generic(p) {
        return generic_request(p, data);
    }
    let mut off = 0usize;
    while off + 16 <= data.len() {
        let h = &data[off..];
        let len = u32::from_le_bytes([h[0], h[1], h[2], h[3]]) as usize;
        if len < 16 || off + len > data.len() {
            break;
        }
        let typ = u16::from_le_bytes([h[4], h[5]]);
        let flags = u16::from_le_bytes([h[6], h[7]]);
        let seq = u32::from_le_bytes([h[8], h[9], h[10], h[11]]);
        let mut out = Vec::new();
        let dump = flags & NLM_F_DUMP != 0;
        // the family asked for (0: all); IPv6 only while it is switched on
        let family = h[..len].get(16).copied().unwrap_or(0);
        let v4 = family != AF_INET6;
        let v6 = matches!(family, 0 | AF_INET6) && crate::ip6::on();
        match typ {
            RTM_GETLINK if dump => dump_links(seq, &mut out),
            RTM_GETADDR | RTM_GETROUTE if dump => {
                let (four, six): (Dump, Dump) = if typ == RTM_GETADDR { (dump_addrs, dump_addrs6) } else { (dump_routes, dump_routes6) };
                if v4 {
                    four(seq, &mut out);
                }
                if v6 {
                    six(seq, &mut out);
                }
            }
            _ => {
                // nlmsgerr: the error and the request's header
                let err = if matches!(typ, RTM_GETLINK | RTM_GETADDR | RTM_GETROUTE) { -EOPNOTSUPP } else if typ < 16 { 0 } else { -EOPNOTSUPP };
                if err != 0 || flags & NLM_F_ACK != 0 {
                    let mut body = Vec::from(err.to_le_bytes());
                    body.extend_from_slice(&h[..16]);
                    Msg::new(NLMSG_ERROR, 0, seq, &body).finish(&mut out);
                }
                if !out.is_empty() && !p.push_packet(&out) {
                    return -105;
                }
                off += (len + 3) & !3;
                continue;
            }
        }
        Msg::new(NLMSG_DONE, NLM_F_MULTI, seq, &0i32.to_le_bytes()).finish(&mut out);
        if !p.push_packet(&out) {
            return -105;
        }
        off += (len + 3) & !3;
    }
    data.len() as i64
}

/// Requests to a Generic Netlink socket: each message answered by `genl::request`.
fn generic_request(p: &Arc<Pipe>, data: &[u8]) -> i64 {
    let mut off = 0usize;
    while off + 16 <= data.len() {
        let len = u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]) as usize;
        if len < 16 || off + len > data.len() {
            break;
        }
        let mut out = Vec::new();
        crate::genl::request(p, &data[off..off + len], port(), &mut out);
        if !out.is_empty() && !p.push_packet(&out) {
            return -105;
        }
        off += (len + 3) & !3;
    }
    data.len() as i64
}
