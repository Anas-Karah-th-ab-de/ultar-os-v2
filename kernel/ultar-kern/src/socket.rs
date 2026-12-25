//! Sockets für Programme (Linux-ABI): AF_INET und AF_INET6 (`socket/family.rs`, `ip6.rs`) mit UDP und TCP (Client und Server), Loopback 127.0.0.1.
//! Eigene TCP-Umsetzung: Drei-Wege-Handshake, Folgenummern, Bestätigungen, Wiederholung nach Zeitablauf,
//! FIN/RST, Annahme-Warteschlange. Fensterskalierung (RFC 7323) und Staukontrolle (RFC 5681, NewReno
//! RFC 6582) rechnet `ultar-tcp` (`drivers/kernel/tcp`); ein Empfangs- und Sendefenster ist bis 1 MiB groß. Der Netzwerkstapel wird vom Planer (≈100 Hz) und bei jedem Aufruf abgefragt.
//!
//! Network namespaces and the "internet only" barrier (`isolation::net`): every socket belongs to the namespace
//! of its creator and remembers whether the creator carried the barrier. Loopback frames carry the namespace
//! they were sent in and reach only sockets of that namespace; frames from the network card are the host's and
//! reach a socket of another namespace only as the answer to a connection or datagram that socket sent out.

use crate::driver::NET;
use crate::firewall::Ziel;
use crate::ip6;
use crate::isolation::net::{self as netns, Device, NetView};
use crate::net::{self, csum, eth, ipv4, CONFIG};
use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;
use ultar_tcp::checksum;
use ultar_tcp::congestion::{Act, Congestion};
use ultar_tcp::window::{self as tcpwin, Scale};
pub use ultar_firewall::Ip;
use ultar_tcp::MSS;

mod arp;
mod family;
mod icmp;
pub use arp::text as arp_text;
pub use family::{bind, is_v6, make_addr, only_v6, parse_addr, set_only_v6, tcp6_text, too_big};
pub use icmp::{create as icmp_socket, reply_in as icmp_reply, Icmp};

pub const EAGAIN: i64 = 11;
pub const ECONNREFUSED: i64 = 111;
pub const ENOTCONN: i64 = 107;
pub const ETIMEDOUT: i64 = 110;
pub const ECONNRESET: i64 = 104;
pub const EADDRINUSE: i64 = 98;
/// a firewall rule blocks the destination (as Linux answers for a packet its filter drops on the way out)
const EPERM: i64 = 1;
/// the VPN lock: nothing goes around the tunnel
const ENETUNREACH: i64 = 101;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tcp {
    Closed,
    Listen,
    SynSent,
    SynRcvd,
    Established,
    FinWait,
    CloseWait,
    LastAck,
}

pub struct Sock {
    pub udp: bool,
    /// an `AF_INET6` socket; with `only_v6` it takes no IPv4 (`IPV6_V6ONLY`)
    pub v6: bool,
    only_v6: bool,
    pub lip: Ip,
    pub lport: u16,
    pub rip: Ip,
    pub rport: u16,
    pub st: Tcp,
    snd_una: u32,
    snd_nxt: u32,
    rcv_nxt: u32,
    /// noch nicht bestätigte Daten (ab snd_una)
    unacked: VecDeque<u8>,
    fin_sent: bool,
    last_tx: u64,
    tries: u32,
    pub rx: VecDeque<u8>,
    /// TCP segments that arrived ahead of `rcv_nxt` (after a loss), kept until the gap is filled
    ooo: Vec<(u32, Vec<u8>)>,
    pub dgrams: VecDeque<(Ip, u16, Vec<u8>)>,
    pub fin_rcvd: bool,
    pub err: i64,
    pub backlog: VecDeque<usize>,
    parent: Option<usize>,
    /// a connection of a listener that a program took with `accept`: from then on it is that program's
    /// alone. Before, nobody but the listener knows it, and it ends with the listener ([`close`]).
    taken: bool,
    pub nonblock: bool,
    /// `SO_RCVTIMEO` and `SO_SNDTIMEO` in milliseconds (0: a blocking call waits without limit)
    timeouts: [u64; 2],
    peer_win: u32,
    /// UDP: Gegenstellen, an die dieses Socket gesendet hat (deren Antworten dürfen herein)
    peers: Vec<(Ip, u16)>,
    /// Resource group of the creator: the socket's buffers are charged to it
    owner: u16,
    /// Network namespace of the creator (0 = host)
    pub ns: u64,
    /// The creator carried the "internet only" barrier: it stays with the socket wherever it is passed
    guard: netns::Guard,
    /// Effective user id of the creator: a firewall rule `offen <port> nutzer <uid>` opens the port to it only
    uid: u32,
    /// ICMP-Echo-Socket für `ping` (`socket/icmp.rs`); `No` bei UDP und TCP
    pub icmp: Icmp,
    /// window scale shifts agreed in the handshake (none: both 0)
    scale: Scale,
    /// largest segment we send to this peer: its MSS option, at most our own (`tcpwin::send_mss`)
    smss: u32,
    /// congestion window and recovery state
    cong: Congestion,
    /// in-order data came in this round and is not acknowledged yet (see [`ACK_DUE`])
    ack_due: bool,
    /// round-trip time measured on this connection (RFC 6298): smoothed and variation in ms, 0 = none yet
    srtt: u32,
    rttvar: u32,
    /// the segment being timed: (sequence number its acknowledgement reaches, sent at ms); none
    /// while a repetition is out (Karn: an answer to a repeated segment measures nothing)
    timed: Option<(u32, u64)>,
}

impl Sock {
    fn new(udp: bool) -> Sock {
        Sock {
            udp,
            v6: false,
            only_v6: false,
            lip: Ip::ANY4,
            lport: 0,
            rip: Ip::ANY4,
            rport: 0,
            st: Tcp::Closed,
            snd_una: 0,
            snd_nxt: 0,
            rcv_nxt: 0,
            unacked: VecDeque::new(),
            fin_sent: false,
            last_tx: 0,
            tries: 0,
            rx: VecDeque::new(),
            ooo: Vec::new(),
            dgrams: VecDeque::new(),
            fin_rcvd: false,
            err: 0,
            backlog: VecDeque::new(),
            parent: None,
            taken: false,
            nonblock: false,
            timeouts: [0; 2],
            peer_win: 65535,
            peers: Vec::new(),
            owner: crate::heap::context(),
            ns: netns::HOST,
            guard: netns::Guard::Open,
            uid: 0,
            icmp: Icmp::No,
            scale: Scale::default(),
            smss: MSS,
            cong: Congestion::new(SND_MAX as u32),
            ack_due: false,
            srtt: 0,
            rttvar: 0,
            timed: None,
        }
    }

    /// A UDP socket (not an ICMP socket, which shares the datagram queue).
    fn is_udp(&self) -> bool {
        self.udp && self.icmp == Icmp::No
    }

    /// What this socket may reach: its namespace, and the barrier of its creator or of `caller`.
    fn view(&self, caller: NetView) -> NetView {
        NetView { ns: self.ns, guard: self.guard.max(caller.guard) }
    }

    /// Whether a frame received in namespace `frame` from `src` may reach this socket: a socket sees the
    /// frames of its own namespace; a socket of another namespace that went out through the barrier gets
    /// the answers from the network (never the host's loopback, never a new connection – see `tcp_in`).
    fn sees(&self, frame: u64, src: Ip) -> bool {
        self.ns == frame || frame == netns::HOST && self.guard.on() && !src.is_loopback()
    }

    /// Append received bytes to the stream buffer, charged to the socket's owner. `false`: the
    /// owner's group gets no memory – the segment is dropped (not acknowledged, the peer repeats it).
    fn take(&mut self, data: &[u8]) -> bool {
        let rx = &mut self.rx;
        let ok = crate::heap::scope(self.owner, || crate::heap::fallible(|| rx.try_reserve(data.len())).is_ok());
        if ok {
            rx.extend(data.iter().copied());
        }
        ok
    }

    /// Bytes the stream buffer can still take (segments kept ahead of a gap count as taken).
    fn rcv_free(&self) -> usize {
        let used = self.rx.len() + self.ooo.iter().map(|o| o.1.len()).sum::<usize>();
        TCP_RX.saturating_sub(used)
    }

    /// The window field of a segment: the free space, shifted as agreed (a SYN's is unshifted, at
    /// most 65535). The peer never sends more than fits – nothing has to be dropped for room.
    fn rcv_wnd(&self, syn: bool) -> u16 {
        self.scale.announce(self.rcv_free(), syn)
    }

    /// The window in bytes as the peer reads the field announcing `free` bytes.
    fn seen_window(&self, free: usize) -> usize {
        (self.scale.announce(free, false) as usize) << self.scale.rcv
    }

    /// Payload of a segment that starts at `seq`. The part at `rcv_nxt` goes into the stream, followed by
    /// whatever already waits behind it; a segment ahead of `rcv_nxt` (an earlier one was lost) is kept,
    /// bounded, until the gap is filled – otherwise one loss costs the whole window and a timeout of the
    /// peer. Old bytes (a repetition) are ignored.
    fn accept(&mut self, seq: u32, data: &[u8]) {
        let behind = self.rcv_nxt.wrapping_sub(seq);
        if behind < 0x8000_0000 {
            let skip = behind as usize;
            if skip < data.len() && self.rx.len() + data.len() - skip <= TCP_RX && self.take(&data[skip..]) {
                self.rcv_nxt = self.rcv_nxt.wrapping_add((data.len() - skip) as u32);
                self.drain_ooo();
            }
            return;
        }
        let ahead = seq.wrapping_sub(self.rcv_nxt) as usize;
        let room = TCP_RX.saturating_sub(self.rx.len());
        let kept: usize = self.ooo.iter().map(|o| o.1.len()).sum();
        if ahead + data.len() > room || kept + data.len() > room || self.ooo.len() >= MAX_OOO || self.ooo.iter().any(|o| o.0 == seq) {
            return;
        }
        let ooo = &mut self.ooo;
        crate::heap::scope(self.owner, || {
            if let Some(copy) = crate::mem::try_copy(data) {
                if crate::heap::fallible(|| ooo.try_reserve(1)).is_ok() {
                    ooo.push((seq, copy));
                }
            }
        });
    }

    /// Move the kept segments that now reach `rcv_nxt` into the stream; drop the ones that are old.
    fn drain_ooo(&mut self) {
        loop {
            let nxt = self.rcv_nxt;
            // keep only segments that end after rcv_nxt
            self.ooo.retain(|o| (o.0.wrapping_add(o.1.len() as u32).wrapping_sub(nxt) as i32) > 0);
            let Some(i) = self.ooo.iter().position(|o| nxt.wrapping_sub(o.0) < 0x8000_0000) else { return };
            let (start, d) = self.ooo.swap_remove(i);
            let skip = nxt.wrapping_sub(start) as usize;
            if self.rx.len() + d.len() - skip > TCP_RX || !self.take(&d[skip..]) {
                return; // no room or memory: the peer repeats it
            }
            self.rcv_nxt = nxt.wrapping_add((d.len() - skip) as u32);
        }
    }
}

pub static SOCKS: Mutex<BTreeMap<usize, Sock>> = Mutex::new(BTreeMap::new());
/// Obergrenzen gegen Überflutung aus dem Netz
const MAX_SOCKS: usize = 4096;
/// The TCP sockets of network namespace `ns` as Linux lists them in `/proc/net/tcp` (addresses as
/// the bytes in memory read as a number of this machine, ports in hex, Linux's state numbers, the
/// creator's user id). The browser's gate reads it to serve only its own user (`ultar-hal-system`
/// `tcp_peers`).
pub fn tcp_text(ns: u64) -> Option<alloc::string::String> {
    tcp_table(|k| !k.v6 && k.ns == ns, |ip| match ip {
        Ip::V4(a) => alloc::format!("{:08X}", u32::from_ne_bytes(a)),
        Ip::V6(_) => alloc::string::String::new(),
    })
}

/// `None`: no memory for the table.
fn tcp_table(which: impl Fn(&Sock) -> bool, address: impl Fn(Ip) -> alloc::string::String) -> Option<alloc::string::String> {
    use core::fmt::Write;
    let mut t = crate::trybuf::Text::new();
    let _ = writeln!(t, "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode");
    let shown = crate::isolation::idmaps::user_names();
    let ss = SOCKS.lock();
    let tcp = ss.values().filter(|k| !k.udp && k.icmp == Icmp::No && which(k));
    for (i, k) in tcp.enumerate() {
        let st = match k.st {
            Tcp::Established => 0x01,
            Tcp::SynSent => 0x02,
            Tcp::SynRcvd => 0x03,
            Tcp::FinWait => 0x04,
            Tcp::Closed => 0x07,
            Tcp::CloseWait => 0x08,
            Tcp::LastAck => 0x09,
            Tcp::Listen => 0x0A,
        };
        let _ = writeln!(
            t,
            "{:4}: {}:{:04X} {}:{:04X} {:02X} {:08X}:{:08X} 00:00000000 00000000 {:5}        0 0",
            i,
            address(k.lip),
            k.lport,
            address(k.rip),
            k.rport,
            st,
            k.unacked.len(),
            k.rx.len(),
            shown(k.uid)
        );
    }
    t.done()
}

/// Sockets one group below `apps`/`cells` may hold (the rest of the table stays for the others)
const MAX_SOCKS_GROUP: usize = MAX_SOCKS / 8;
/// Bytes waiting in the send queue (packets for addresses that are still being resolved)
const MAX_TXQ_BYTES: usize = 4 << 20;
/// Largest UDP payload
const MAX_DGRAM: usize = 65507;
const MAX_HALBOFFEN: usize = 64;
/// Datagrams waiting in a UDP or ICMP socket, in bytes
const MAX_RX: usize = 256 * 1024;
/// Stream buffer of a TCP connection: with window scaling the peer may have this much in flight
/// (one round trip of 8 ms at 1 Gbit/s); charged to the socket's owner as it fills (`Sock::take`)
const TCP_RX: usize = 1 << 20;
/// The shift we offer in our SYN: 65535 << 5 covers `TCP_RX`
const RCV_SHIFT: u8 = 5;
/// Unacknowledged bytes a TCP connection keeps for repetition (charged to the sender)
const SND_MAX: usize = 1 << 20;
/// Segments kept ahead of a gap per socket (a full window of 1460-byte segments)
const MAX_OOO: usize = TCP_RX / MSS as usize + 1;
const MAX_ARP: usize = 256;
const MAX_TXQ: usize = 1024;

/// SYN-Cookies: ist die Warteschlange halboffener Verbindungen voll (SYN-Flut), wird kein Zustand mehr
/// angelegt – die Folgenummer der Antwort selbst trägt einen Prüfwert. Nur wer die Antwort wirklich
/// erhalten hat (echter Gegenüber), kann die Verbindung mit dem passenden ACK aufbauen.
static COOKIE_GEHEIM: AtomicU64 = AtomicU64::new(0);

fn cookie(src: Ip, sp: u16, dp: u16, fenster: u64) -> u32 {
    let mut g = COOKIE_GEHEIM.load(Ordering::Relaxed);
    if g == 0 {
        g = crate::arch::zufall() | 1;
        COOKIE_GEHEIM.store(g, Ordering::Relaxed);
    }
    // splitmix64 über Geheimnis, Adressen, Ports und Zeitfenster (64 s)
    let mut x = family::cookie_start(g, src) ^ (sp as u64) << 16 ^ dp as u64 ^ fenster.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for _ in 0..2 {
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
    }
    x as u32
}

fn cookie_fenster() -> u64 {
    crate::arch::uptime_ms() / 64_000
}
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static ARP: Mutex<Vec<([u8; 4], [u8; 6])>> = Mutex::new(Vec::new());
/// Loopback frames with the namespace they were sent in
static LOOP: Mutex<VecDeque<(u64, Vec<u8>)>> = Mutex::new(VecDeque::new());

/// Griff auf einen Socket im Dateideskriptor; schließt beim letzten Freigeben
pub struct Handle(pub usize);
impl Drop for Handle {
    fn drop(&mut self) {
        close(self.0);
    }
}

/// New socket for the calling process. `None`: the table is full, or the caller's group (a group
/// below `apps` or `cells`) already holds its share of it.
pub fn create(udp: bool, v6: bool) -> Option<usize> {
    let mut sock = Sock::new(udp);
    if v6 {
        (sock.v6, sock.lip, sock.rip) = (true, Ip::ANY6, Ip::ANY6);
    }
    let creator = NetView::current();
    sock.ns = creator.ns;
    sock.guard = creator.guard;
    sock.uid = crate::syscall::with(|p| p.g.iso.cred.euid()).unwrap_or(0);
    let mut ss = SOCKS.lock();
    let branch = crate::groups::branch_of(sock.owner);
    let limited = branch == crate::groups::APPS || branch == crate::groups::CELLS;
    let unit = crate::groups::top_of(sock.owner);
    if ss.len() >= MAX_SOCKS || limited && ss.values().filter(|s| crate::groups::top_of(s.owner) == unit).count() >= MAX_SOCKS_GROUP {
        return None;
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed) as usize;
    // the table is shared: its nodes belong to the kernel
    crate::heap::kernel(|| ss.insert(id, sock));
    Some(id)
}

/// Gives socket `id` a random free port 40000–59999 when it has none (not predictable – makes
/// injecting packets harder). The caller holds `SOCKS`: the table is passed in, so the check for
/// a port in use always runs (two connections on one port would see each other's segments).
fn give_port(ss: &mut BTreeMap<usize, Sock>, id: usize) {
    if ss.get(&id).is_none_or(|s| s.lport != 0) {
        return;
    }
    let mut p = (40000 + crate::arch::zufall() % 20000) as u16;
    for _ in 0..256 {
        // never the ports of the device group (`verbund`): while it is off, every segment and
        // datagram from or to them is dropped – a socket that drew one received nothing
        // (WECKZIEL-NETZ: one UDP reader in about 40 runs heard nothing at all)
        if !ss.values().any(|s| s.lport == p) && !crate::verbund::reserviert(p) {
            break;
        }
        p = (40000 + crate::arch::zufall() % 20000) as u16;
    }
    if let Some(s) = ss.get_mut(&id) {
        s.lport = p;
    }
}

fn my_ip() -> [u8; 4] {
    CONFIG.lock().map(|c| c.ip).unwrap_or([10, 0, 2, 15])
}

/// Whether a packet sent in namespace `ns` to `ip` stays on this device: the loopback, and on the host
/// also the device's own address.
fn is_local(ns: u64, ip: Ip) -> bool {
    ip.is_loopback() || ns == netns::HOST && own(ip)
}

/// Whether `ip` is an address of this device's cards.
pub fn own(ip: Ip) -> bool {
    match ip {
        Ip::V4(a) => crate::route::own(a),
        Ip::V6(a) => ip6::own(a),
    }
}

/// The address packets to `dst` carry as their sender: the one of the interface the route
/// leaves through (`::`: IPv6 has no way there).
fn src_for(dst: Ip) -> Ip {
    match dst {
        _ if dst.is_loopback() => dst.loopback(),
        Ip::V4(a) => Ip::V4(crate::route::lookup(a).map_or_else(my_ip, |h| h.cfg.ip)),
        Ip::V6(a) => ip6::source(a).map_or(Ip::ANY6, Ip::V6),
    }
}

/// This device's addresses as the barrier needs them.
pub fn device() -> Device {
    let c = *CONFIG.lock();
    match c {
        Some(c) => Device {
            ip: c.ip,
            broadcast: [c.ip[0] | !c.mask[0], c.ip[1] | !c.mask[1], c.ip[2] | !c.mask[2], c.ip[3] | !c.mask[3]],
            dns: [c.dns, c.dns2],
        },
        None => Device { ip: [0; 4], broadcast: [255; 4], dns: [[0; 4]; 2] },
    }
}

fn mac_of(nic: usize) -> Option<[u8; 6]> {
    NET.lock().get(nic).map(|d| d.mac())
}

/// Hand a frame to interface `nic`; `false`: refused.
fn raw_send(nic: usize, frame: &[u8]) -> bool {
    crate::net::send_on(nic, frame).is_ok()
}

/// Packets to send: queued at, destination, packet, namespace it was sent in
static TXQ: Mutex<VecDeque<(u64, Ip, Vec<u8>, u64)>> = Mutex::new(VecDeque::new());
static ARP_ASKED: Mutex<Vec<([u8; 4], u64)>> = Mutex::new(Vec::new());

/// IP-Paket zum Senden einreihen (gesendet wird in `flush`, ohne gehaltene Sperren); `ns`: namespace of the sender
fn send_ip(ns: u64, dst: Ip, proto: u8, payload: &[u8]) {
    send_ip_from(ns, src_for(dst), dst, proto, payload)
}

/// [`send_ip`] with the sender address given (a connection keeps the one it started with).
pub fn send_ip_from(ns: u64, src: Ip, dst: Ip, proto: u8, payload: &[u8]) {
    if (proto == 17 || proto == 6) && payload.len() >= 4 {
        let (sp, dp) = (u16::from_be_bytes([payload[0], payload[1]]), u16::from_be_bytes([payload[2], payload[3]]));
        if !crate::verbund::erlaubt(proto, sp, dp) {
            return; // Verbund AUS: nichts verlässt das Gerät
        }
    }
    // the queue is the kernel's (packets leave it within moments); it is bounded in count and bytes
    crate::heap::kernel(|| {
        let pkt = match (src, dst) {
            (Ip::V4(s), Ip::V4(d)) => ipv4(s, d, proto, payload),
            (Ip::V6(s), Ip::V6(d)) if !src.is_any() => ip6::packet(s, d, proto, payload),
            _ => return, // no way, or two families: nothing to send
        };
        let mut q = TXQ.lock();
        let mut bytes: usize = q.iter().map(|e| e.2.len()).sum::<usize>() + pkt.len();
        while q.len() >= MAX_TXQ || bytes > MAX_TXQ_BYTES && !q.is_empty() {
            bytes -= q.pop_front().map(|e| e.2.len()).unwrap_or(0);
        }
        q.push_back((crate::arch::uptime_ms(), dst, pkt, ns));
    });
}

/// Warteschlange senden; Ziele ohne bekannte MAC per ARP erfragen (bis 3 s)
pub fn flush() {
    // queues, ARP table and frames belong to the kernel, whoever happens to drive the network
    crate::heap::kernel(flush_queue)
}

/// Whether a packet does not leave through a card: it goes to the loopback, or nowhere.
fn stays(ns: u64, to: Ip, pkt: &[u8]) -> bool {
    if is_local(ns, to) {
        LOOP.lock().push_back((ns, eth([0; 6], [0; 6], if to.is_v6() { ip6::ETHERTYPE } else { 0x0800 }, pkt)));
        return true;
    }
    // a namespace never reaches the host through the device's address; and the VPN lock, for connections
    // from before it and what the kernel answers by itself
    ns != netns::HOST && own(to) || !crate::vpn::allows_packet(to, pkt)
}

fn flush_queue() {
    let now = crate::arch::uptime_ms();
    let q: Vec<(u64, Ip, Vec<u8>, u64)> = TXQ.lock().drain(..).collect();
    let mut keep = Vec::new();
    // interfaces whose send ring filled up in this round: their packets wait, in order, for the next
    // one (a burst of a large TCP window would otherwise lose what does not fit; Wi-Fi frees slots
    // only when the poll takes the firmware's reports)
    let mut full: Vec<usize> = Vec::new();
    for (t, to, pkt, ns) in q {
        if stays(ns, to, &pkt) {
            continue;
        }
        let Ip::V4(dst) = to else {
            if ip6::send(&pkt, now.saturating_sub(t), &mut full) {
                keep.push((t, to, pkt, ns));
            }
            continue;
        };
        // the route: the interface of the sender address while it reaches the destination (`way_out`)
        let src = [pkt[12], pkt[13], pkt[14], pkt[15]];
        let (limited, group) = (dst == [255; 4], dst[0] & 0xf0 == 224);
        let Some(way) = way_out(src, dst, limited, group) else { continue };
        let (cfg, nic, hop) = (way.cfg, way.nic, way.via);
        let Some(my) = mac_of(nic) else { continue };
        // Rundruf (255.255.255.255 oder Netz-Broadcast): an alle, ohne ARP
        let bc = [cfg.ip[0] | !cfg.mask[0], cfg.ip[1] | !cfg.mask[1], cfg.ip[2] | !cfg.mask[2], cfg.ip[3] | !cfg.mask[3]];
        if limited || dst == bc {
            raw_send(nic, &eth([0xff; 6], my, 0x0800, &pkt));
            continue;
        }
        // IPv4 multicast: no ARP – 01:00:5e and the low 23 bits of the group (RFC 1112 §6.4)
        if group {
            raw_send(nic, &eth([0x01, 0x00, 0x5e, dst[1] & 0x7f, dst[2], dst[3]], my, 0x0800, &pkt));
            continue;
        }
        let m = ARP.lock().iter().find(|e| e.0 == hop).map(|e| e.1);
        match m {
            Some(m) => {
                let wait = full.contains(&nic) || !raw_send(nic, &eth(m, my, 0x0800, &pkt)) && crate::net::tx_full(nic);
                if wait {
                    if !full.contains(&nic) {
                        full.push(nic);
                    }
                    // a packet that waited for a second is dropped (TCP repeats what it needs)
                    if now.saturating_sub(t) < 1000 {
                        keep.push((t, to, pkt, ns));
                    }
                }
            }
            None => {
                if now - t < 3000 {
                    ask_arp(nic, my, cfg.ip, hop, now);
                    keep.push((t, to, pkt, ns));
                }
            }
        }
    }
    let mut q = TXQ.lock();
    for k in keep.into_iter().rev() {
        q.push_front(k);
    }
}

/// The way out for a packet from `src` to `dst`: the limited broadcast leaves through the default
/// interface; IPv4 multicast (224.0.0.0/4, e.g. mDNS 224.0.0.251) too, unless a route names one.
fn way_out(src: [u8; 4], dst: [u8; 4], limited: bool, group: bool) -> Option<crate::route::Hop> {
    let default = || CONFIG.lock().map(|cfg| crate::route::Hop { nic: net::active_nic(), cfg, via: dst });
    if limited {
        default()
    } else if group {
        crate::route::lookup_from(src, dst).or_else(default)
    } else {
        crate::route::lookup_from(src, dst)
    }
}

/// Ask for the MAC address of `hop` on interface `nic` (at most every 300 ms per address).
fn ask_arp(nic: usize, my: [u8; 6], ip: [u8; 4], hop: [u8; 4], now: u64) {
    let mut asked = ARP_ASKED.lock();
    let last = asked.iter().find(|a| a.0 == hop).map(|a| a.1).unwrap_or(0);
    if now.saturating_sub(last) > 300 || last == 0 {
        asked.retain(|a| a.0 != hop);
        asked.push((hop, now));
        let mut a = vec![0, 1, 8, 0, 6, 4, 0, 1];
        a.extend_from_slice(&my);
        a.extend_from_slice(&ip);
        a.extend_from_slice(&[0; 6]);
        a.extend_from_slice(&hop);
        raw_send(nic, &eth([0xff; 6], my, 0x0806, &a));
    }
}

const FIN: u8 = 1;
const SYN: u8 = 2;
const RST: u8 = 4;
const PSH: u8 = 8;
const ACK: u8 = 16;

fn tcp_out(s: &Sock, seq: u32, flags: u8, data: &[u8]) {
    let mut t = vec![0u8; 20];
    t[0..2].copy_from_slice(&s.lport.to_be_bytes());
    t[2..4].copy_from_slice(&s.rport.to_be_bytes());
    t[4..8].copy_from_slice(&seq.to_be_bytes());
    t[8..12].copy_from_slice(&s.rcv_nxt.to_be_bytes());
    let syn = flags & SYN != 0;
    if syn {
        // MSS 1460; window scale in our SYN always, in a SYN-ACK only when the peer's SYN offered it
        let offer = if flags & ACK == 0 { Some(RCV_SHIFT) } else { (s.scale != Scale::default()).then_some(s.scale.rcv) };
        let (o, n) = tcpwin::syn_options_for(offer, family::own_mss(s.rip));
        t.extend_from_slice(&o[..n]);
    }
    t[12] = ((t.len() / 4) as u8) << 4;
    t[13] = flags;
    t[14..16].copy_from_slice(&s.rcv_wnd(syn).to_be_bytes());
    t.extend_from_slice(data);
    // a connection keeps the address it started with (`lip`), whatever the default route does later
    let src = s.source_to(s.rip);
    let c = match (src, s.rip) {
        (Ip::V4(a), Ip::V4(b)) => checksum::tcp(a, b, &t),
        (a, b) => checksum::tcp(a.to_mapped(), b.to_mapped(), &t),
    };
    t[16..18].copy_from_slice(&c.to_be_bytes());
    send_ip_from(s.ns, src, s.rip, 6, &t);
}

/// eingehende Rahmen verarbeiten, Wiederholungen senden
pub fn poll() {
    // USB hot-plug is looked at on the same paths (rate-limited there)
    crate::kernspeed::timed(1, crate::devices::poll);
    // a streaming camera has no interrupts either: its transfers are taken here between reads
    crate::kernspeed::timed(2, crate::drivers::gen_xhci::uvc::poll);
    // keyboards and pointers report without interrupts as well
    crate::drivers::gen_xhci::pump_input();
    // so do the PS/2 keyboard and mouse while a program reads them (`eingabe::pumpen` is a status
    // read when nothing waits; it moves the input nodes' wait key for what it queued)
    crate::eingabe::pumpen();
    // a running USB sound card is pumped the same way
    crate::drivers::gen_xhci::uac::poll();
    // the screens of a DisplayLink dock (with several cores an idle one does them, `proc::idle`)
    crate::drivers::gen_xhci::dl3::mirror(false);
    // Wi-Fi: notifications, EAPOL and scan results come in without interrupts as well
    crate::drivers::iwl_dev::poll();
    crate::genl::poll();
    // network cards without MSI driven by a process: their line interrupt is a bit looked at here,
    // as the kernel's own cards are polled (svcdev/pci/leitung.rs)
    crate::svcdev::pci::poll_lines();
    // see `flush`; received data is charged to the owner of the socket it lands in (`Sock::take`)
    crate::kernspeed::timed(3, || crate::heap::kernel(poll_network))
}

/// The interface a received frame came in on travels in the upper bits of the namespace word of the
/// frame list (0: none, the loopback).
const NIC_SHIFT: u32 = 56;

fn poll_network() {
    let mut frames: Vec<(u64, Vec<u8>)> = LOOP.lock().drain(..).collect();
    {
        let mut buf = [0u8; 2048];
        // every interface is read: each carries its own network (route.rs)
        let mut nl = NET.lock();
        for (nic, d) in nl.iter_mut().enumerate() {
            for _ in 0..64 {
                match d.recv(&mut buf) {
                    Some(n) => {
                        crate::net::count_rx(nic, n);
                        frames.push((netns::HOST | (nic as u64 + 1) << NIC_SHIFT, buf[..n].to_vec()))
                    }
                    None => break,
                }
            }
        }
    }
    crate::net::tick();
    ip6::tick();
    let had = !frames.is_empty();
    for (tagged, f) in frames {
        // the DHCP client and other kernel listeners see only the host's frames
        let (ns, nic) = (tagged & ((1 << NIC_SHIFT) - 1), ((tagged >> NIC_SHIFT) as usize).checked_sub(1));
        if let Some(nic) = nic {
            crate::net::overheard(nic, &f);
        }
        match nic {
            Some(nic) if crate::net::input(nic, &f) => {}
            _ => handle_on(ns, nic, &f),
        }
    }
    send_due_acks();
    retransmit();
    flush();
    if had || !LOOP.lock().is_empty() {
        // Loopback-Antworten sofort verarbeiten
        let more: Vec<(u64, Vec<u8>)> = LOOP.lock().drain(..).collect();
        for (ns, f) in more {
            handle(ns, &f);
        }
        send_due_acks();
        flush();
    }
}

/// One received frame; `ns`: the namespace it arrived in (the host's for the network card).
fn handle(ns: u64, f: &[u8]) {
    handle_on(ns, None, f)
}

/// [`handle`] for a frame that came in on interface `nic`.
fn handle_on(ns: u64, nic: Option<usize>, f: &[u8]) {
    if f.len() < 14 {
        return;
    }
    let typ = u16::from_be_bytes([f[12], f[13]]);
    if typ == 0x0806 && f.len() >= 42 && ns == netns::HOST {
        arp::input(nic, f);
        return;
    }
    if typ == ip6::ETHERTYPE {
        ip6::input(ns, nic, f);
        return;
    }
    if typ != 0x0800 || f.len() < 34 {
        return;
    }
    let ip = &f[14..];
    // not IPv4, a header that does not fit, a fragment (nothing here puts them together): dropped
    let Some(kopf) = crate::firewall::ipv4(ip) else { return };
    let (src, dst, tot) = (kopf.quelle, kopf.ziel, kopf.ende);
    // a frame from a card that claims the loopback, this device or nobody as its sender is forged:
    // it would reach what only this device sees
    if nic.is_some() && !crate::firewall::von_karte(src, dst) {
        return;
    }
    let body = &ip[kopf.inhalt..tot];
    match kopf.proto {
        // an echo request with at least its 8-byte header (type, code, checksum, id, sequence)
        1 if body.len() >= 8 && body[0] == 8 && (src[0] == 127 || crate::firewall::PING.load(Ordering::Relaxed)) => {
            // Echo-Antwort
            let mut r = body.to_vec();
            r[0] = 0;
            r[2] = 0;
            r[3] = 0;
            let c = csum(&r);
            r[2..4].copy_from_slice(&c.to_be_bytes());
            // the answer carries the address that was asked
            let from = if crate::route::own(dst) || dst[0] == 127 { Ip::V4(dst) } else { src_for(Ip::V4(src)) };
            send_ip_from(ns, from, Ip::V4(src), 1, &r);
        }
        // an echo reply: only to the ping sockets that sent the request (`socket/icmp.rs`)
        1 if body.len() >= 8 && body[0] == 0 && body[1] == 0 => icmp::reply_in(ns, Ip::V4(src), &ip[..tot], body),
        // "fragmentation needed": the segments of one connection get smaller at once (before 24.12.2026
        // the message was not read, and a way with a smaller MTU cost two timeouts per destination)
        1 if nic.is_some() && body.len() >= 8 && body[..2] == [3, 4] && csum(body) == 0 => {
            if let Some(t) = ultar_ip6::packet::fragmentation_needed(body) {
                family::too_big(&t);
            }
        }
        6 | 17 => transport_in(ns, nic, Ip::V4(src), Ip::V4(dst), kopf.proto, body),
        _ => {}
    }
}

/// A TCP segment or UDP datagram of either family; the addresses have passed the firewall's look at the
/// header. `nic`: the card it came from; `None`: this device sent it to itself, over the loopback or to one of
/// its own addresses. The firewall is for what comes from outside ([`fremd`]).
pub fn transport_in(ns: u64, nic: Option<usize>, src: Ip, dst: Ip, proto: u8, body: &[u8]) {
    match proto {
        17 => {
            let Some(body) = family::datagram(src, dst, body) else {
                crate::firewall::beschaedigt();
                return;
            };
            let sp = u16::from_be_bytes([body[0], body[1]]);
            let dp = u16::from_be_bytes([body[2], body[3]]);
            if !crate::verbund::erlaubt(17, sp, dp) {
                return;
            }
            let mut ss = SOCKS.lock();
            // a socket of the frame's own namespace first, then one that went out through the barrier
            let target = ss.iter().find(|(_, s)| s.is_udp() && s.lport == dp && s.ns == ns && s.bound_for(src, dst)).or_else(|| ss.iter().find(|(_, s)| s.is_udp() && s.lport == dp && s.sees(ns, src) && s.bound_for(src, dst))).map(|(k, _)| *k);
            if let Some((id, s)) = target.and_then(|k| ss.get_mut(&k).map(|s| (k, s))) {
                let antwort = s.peers.contains(&(src, sp)) || (s.rport != 0 && s.rip == src && s.rport == sp);
                let ziel = if antwort { Ziel::Antwort } else { Ziel::Dienst { nutzer: s.uid } };
                if (!antwort && s.ns != ns) || fremd(nic) && !crate::firewall::eingehend_erlaubt(17, src, dp, ziel) {
                    return; // Brandmauer: niemand hat diesen Port (für diesen Benutzer) geöffnet
                }
                // bounded in count and bytes; charged to the socket's owner, dropped if that group gets no memory
                let waiting: usize = s.dgrams.iter().map(|d| d.2.len()).sum();
                if s.dgrams.len() < 256 && waiting + (body.len() - 8) <= MAX_RX {
                    let owner = s.owner;
                    let dgrams = &mut s.dgrams;
                    let stored = crate::heap::scope(owner, || match crate::mem::try_copy(&body[8..]) {
                        Some(d) if crate::heap::fallible(|| dgrams.try_reserve(1)).is_ok() => {
                            dgrams.push_back((src, sp, d));
                            true
                        }
                        _ => false,
                    });
                    if stored {
                        key(id).changed(crate::kernspeed::Src::Udp);
                    }
                }
            } else if dp == crate::verbund::UDP_PORT && ns == netns::HOST {
                drop(ss);
                if let Ip::V4(a) = src {
                    crate::verbund::meldung(a, &body[8..]);
                }
            }
        }
        6 if body.len() >= 20 => {
            // (a segment of the loopback never left this memory)
            if nic.is_some() && !family::segment_ok(src, dst, body) {
                crate::firewall::beschaedigt();
                return;
            }
            let (sp, dp) = (u16::from_be_bytes([body[0], body[1]]), u16::from_be_bytes([body[2], body[3]]));
            if crate::verbund::erlaubt(6, sp, dp) {
                tcp_in(ns, nic, src, dst, body)
            }
        }
        _ => {}
    }
}

/// Whether a packet came from outside. One this device sent to its own address on the network never left it (a
/// card's frame with such a sender is forged and dropped before, `firewall::von_karte`): a service on that
/// address is reached from here as on `127.0.0.1`, also on a port that is closed to the outside. Cells do
/// not come this way: their barrier and `stays` refuse the device's addresses.
fn fremd(nic: Option<usize>) -> bool {
    nic.is_some()
}

/// The socket listening on TCP port `dp` in namespace `ns` for a segment from `src` to `dst`, and its
/// creator's user id.
fn listener(ss: &BTreeMap<usize, Sock>, ns: u64, src: Ip, dst: Ip, dp: u16) -> Option<(usize, u32)> {
    ss.iter().find(|(_, s)| !s.udp && s.st == Tcp::Listen && s.lport == dp && s.ns == ns && s.bound_for(src, dst)).map(|(k, s)| (*k, s.uid))
}

fn tcp_in(ns: u64, nic: Option<usize>, src: Ip, dst: Ip, seg: &[u8]) {
    // a segment shorter than its header, or whose data offset points into the header, is dropped
    let Some(h) = crate::le::arr::<20>(seg, 0) else { return };
    let off = ((h[12] >> 4) as usize * 4).min(seg.len());
    if off < 20 {
        return;
    }
    let sp = u16::from_be_bytes([h[0], h[1]]);
    let dp = u16::from_be_bytes([h[2], h[3]]);
    let seq = u32::from_be_bytes([h[4], h[5], h[6], h[7]]);
    let ack = u32::from_be_bytes([h[8], h[9], h[10], h[11]]);
    let fl = h[13];
    let win = u16::from_be_bytes([h[14], h[15]]);
    let opts = seg.get(20..off).unwrap_or_default();
    let data = seg.get(off..).unwrap_or_default();
    let mut ss = SOCKS.lock();
    // (each change below is reported at the socket it changed, under `SOCKS`: a waiter that looks
    // at the socket after reading its key sees the change or the moved key)
    let id = ss.iter().find(|(_, s)| !s.udp && s.lport == dp && s.rport == sp && s.rip == src && s.st != Tcp::Listen && s.sees(ns, src)).map(|(k, _)| *k);
    let Some(id) = id else {
        let offen = |l: Option<(usize, u32)>| !fremd(nic) || crate::firewall::eingehend_erlaubt(6, src, dp, l.map_or(Ziel::Niemand, |(_, uid)| Ziel::Dienst { nutzer: uid }));
        // neue Verbindung an einem lauschenden Socket?
        if fl & SYN != 0 && fl & ACK == 0 {
            let lauscher = listener(&ss, ns, src, dst, dp);
            if !offen(lauscher) {
                return; // Brandmauer: still verwerfen – von außen sieht der Port „gefiltert“ aus
            }
            if let Some((lid, _)) = lauscher {
                let halboffen = ss.values().filter(|s| s.parent == Some(lid) && s.st == Tcp::SynRcvd).count();
                if halboffen >= MAX_HALBOFFEN || ss.len() >= MAX_SOCKS {
                    // SYN-Flut: zustandslos mit Cookie antworten
                    let mut t = Sock::new(false);
                    t.ns = ns;
                    t.lport = dp;
                    t.rport = sp;
                    t.rip = src;
                    t.lip = family::answer_from(dst);
                    t.rcv_nxt = seq.wrapping_add(1);
                    tcp_out(&t, cookie(src, sp, dp, cookie_fenster()), SYN | ACK, &[]);
                    return;
                }
                if ss[&lid].backlog.len() < 64 {
                    let nid = NEXT_ID.fetch_add(1, Ordering::Relaxed) as usize;
                    let mut c = Sock::new(false);
                    c.lip = family::local_end(dst);
                    c.v6 = ss[&lid].v6;
                    c.lport = dp;
                    c.rip = src;
                    c.rport = sp;
                    c.st = Tcp::SynRcvd;
                    c.owner = ss[&lid].owner;
                    c.ns = ss[&lid].ns;
                    c.guard = ss[&lid].guard;
                    c.uid = ss[&lid].uid;
                    c.rcv_nxt = seq.wrapping_add(1);
                    c.scale = Scale::agreed(Some(RCV_SHIFT), tcpwin::scale_option(opts));
                    c.smss = family::segment(c.rip, opts);
                    c.peer_win = c.scale.peer_window(win, true);
                    let iss = crate::arch::zufall() as u32;
                    c.snd_una = iss;
                    c.snd_nxt = iss.wrapping_add(1);
                    c.parent = Some(lid);
                    c.last_tx = crate::arch::uptime_ms();
                    tcp_out(&c, iss, SYN | ACK, &[]);
                    ss.insert(nid, c);
                }
                return;
            }
        }
        // ACK auf eine Cookie-Antwort: Verbindung jetzt anlegen
        if fl & ACK != 0 && fl & (SYN | RST) == 0 && offen(listener(&ss, ns, src, dst, dp)) {
            let f = cookie_fenster();
            let gueltig = [f, f.wrapping_sub(1)].iter().any(|&w| ack.wrapping_sub(1) == cookie(src, sp, dp, w));
            if gueltig && ss.len() < MAX_SOCKS {
                if let Some((lid, _)) = listener(&ss, ns, src, dst, dp) {
                    if ss[&lid].backlog.len() < 64 {
                        let nid = NEXT_ID.fetch_add(1, Ordering::Relaxed) as usize;
                        let mut c = Sock::new(false);
                        c.lip = family::local_end(dst);
                    c.v6 = ss[&lid].v6;
                        c.lport = dp;
                        c.rip = src;
                        c.rport = sp;
                        c.st = Tcp::Established;
                        c.rcv_nxt = seq;
                        c.snd_una = ack;
                        c.snd_nxt = ack;
                        c.parent = Some(lid);
                        c.last_tx = crate::arch::uptime_ms();
                        c.peer_win = win as u32; // the cookie answer offered no scaling
                        // the connection belongs to whoever listens
                        c.owner = ss[&lid].owner;
                        c.ns = ss[&lid].ns;
                        c.guard = ss[&lid].guard;
                        c.uid = ss[&lid].uid;
                        if !data.is_empty() && c.take(data) {
                            c.rcv_nxt = seq.wrapping_add(data.len() as u32);
                            tcp_out(&c, ack, ACK, &[]);
                        }
                        ss.insert(nid, c);
                        if let Some(l) = ss.get_mut(&lid) {
                            l.backlog.push_back(nid);
                            key(lid).changed(crate::kernspeed::Src::Tcp);
                        }
                        return;
                    }
                }
            }
        }
        if fl & RST == 0 && !fremd(nic) {
            // unbekannt: nur lokal zurücksetzen – nach außen keine Antwort (verrät nichts)
            let mut t = Sock::new(false);
            t.ns = ns;
            t.lport = dp;
            t.rport = sp;
            t.rip = src;
            t.rcv_nxt = seq.wrapping_add(data.len() as u32 + (fl & SYN != 0) as u32);
            tcp_out(&t, if fl & ACK != 0 { ack } else { 0 }, RST | ACK, &[]);
        }
        return;
    };
    // found above under the same lock: present (dropped like an unknown segment otherwise)
    let Some(s) = ss.get_mut(&id) else { return };
    let old_win = s.peer_win;
    s.peer_win = s.scale.peer_window(win, fl & SYN != 0);
    if fl & RST != 0 {
        // nur echte RST annehmen (passende Folgenummer bzw. Bestätigung) – gegen blind eingeschleuste Abbrüche
        let echt = if s.st == Tcp::SynSent { fl & ACK != 0 && ack == s.snd_nxt } else { seq == s.rcv_nxt };
        if !echt {
            return;
        }
        // a half-open connection of a listener (not yet in its accept queue): nobody will ever
        // accept or close it – it goes away, as in RFC 9293 3.10.7.3 (back to LISTEN). Kept, it
        // stayed CLOSE until the next start and a SYN+RST pair per socket filled the table (N-12).
        if s.st == Tcp::SynRcvd && s.parent.is_some_and(|p| p != usize::MAX) {
            ss.remove(&id);
            return;
        }
        s.err = if s.st == Tcp::SynSent { -ECONNREFUSED } else { -ECONNRESET };
        s.st = Tcp::Closed;
        s.fin_rcvd = true;
        key(id).changed(crate::kernspeed::Src::Tcp);
        return;
    }
    match s.st {
        Tcp::SynSent => {
            if fl & SYN != 0 && fl & ACK != 0 && ack == s.snd_nxt {
                // the SYN-ACK says whether scaling holds (our SYN offered it); its own window is unshifted
                s.scale = Scale::agreed(Some(RCV_SHIFT), tcpwin::scale_option(opts));
                s.smss = family::segment(s.rip, opts);
                s.rcv_nxt = seq.wrapping_add(1);
                s.snd_una = ack;
                s.st = Tcp::Established;
                s.sample_rtt(ack);
                tcp_out(s, s.snd_nxt, ACK, &[]);
                key(id).changed(crate::kernspeed::Src::Tcp);
            }
            return;
        }
        Tcp::SynRcvd => {
            // no data and no FIN from a peer that has not shown it got our SYN-ACK
            if !ultar_tcp::completes_handshake(fl & ACK != 0, ack, s.snd_nxt) {
                return;
            }
            s.snd_una = ack;
            s.st = Tcp::Established;
            if let Some(p) = s.parent {
                if let Some(l) = ss.get_mut(&p) {
                    l.backlog.push_back(id);
                    key(p).changed(crate::kernspeed::Src::Tcp);
                }
            }
            if data.is_empty() {
                return;
            }
        }
        _ => {}
    }
    let Some(s) = ss.get_mut(&id) else { return };
    // whether a waiter of this socket has something new to see (data, its end, room to send, closed)
    let mut news = false;
    // Bestätigung eigener Daten
    if fl & ACK != 0 {
        news |= s.acked(ack, old_win, data.is_empty() && fl & (SYN | FIN) == 0);
    }
    // Daten annehmen (in Reihenfolge, Vorauseilendes bis zum Schließen der Lücke aufbewahrt). Was der
    // Reihe nach kam, bestätigt eine Bestätigung am Ende der Runde (`ACK_DUE`); ein Segment nach einer
    // Lücke, eine Wiederholung oder das Schließen einer Lücke sofort – doppelte Bestätigungen lösen beim
    // Sender die schnelle Wiederholung aus (RFC 5681 §4.2)
    let mut need_ack = false;
    if !data.is_empty() {
        let (had, nxt, gap) = (s.rx.len(), s.rcv_nxt, !s.ooo.is_empty());
        s.accept(seq, data);
        news |= s.rx.len() != had;
        if seq == nxt && s.rcv_nxt != nxt && !gap && fl & FIN == 0 {
            if !core::mem::replace(&mut s.ack_due, true) {
                crate::heap::kernel(|| ACK_DUE.lock().push(id));
            }
        } else {
            need_ack = true;
        }
    }
    if fl & FIN != 0 && seq.wrapping_add(data.len() as u32) == s.rcv_nxt {
        s.rcv_nxt = s.rcv_nxt.wrapping_add(1);
        s.fin_rcvd = true;
        s.st = match s.st {
            Tcp::Established | Tcp::SynRcvd => Tcp::CloseWait,
            Tcp::FinWait => Tcp::Closed,
            x => x,
        };
        need_ack = true;
        news = true;
    }
    if need_ack {
        s.ack_due = false;
        tcp_out(s, s.snd_nxt, ACK, &[]);
    }
    if news {
        key(id).changed(crate::kernspeed::Src::Tcp);
    }
}

/// Connections that took in-order data this round and owe the peer an acknowledgement: one per
/// connection and round of [`poll_network`] (like a receiver that merges segments) instead of one
/// per segment – on Wi-Fi every acknowledgement costs a slot of the send ring and air time.
static ACK_DUE: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Send the acknowledgements [`ACK_DUE`] collected.
fn send_due_acks() {
    let due = core::mem::take(&mut *ACK_DUE.lock());
    if due.is_empty() {
        return;
    }
    let mut ss = SOCKS.lock();
    for id in due {
        if let Some(s) = ss.get_mut(&id).filter(|s| s.ack_due) {
            s.ack_due = false;
            tcp_out(s, s.snd_nxt, ACK, &[]);
        }
    }
}

impl Sock {
    /// An acknowledgement `ack` came in (`old_win`: the peer's window before this segment; `pure`:
    /// no data, no SYN or FIN). Frees what it acknowledges, feeds the congestion control and sends
    /// a segment again where it asks for it. Whether a writer has something new to see (room).
    fn acked(&mut self, ack: u32, old_win: u32, pure: bool) -> bool {
        let acked = ack.wrapping_sub(self.snd_una);
        let flight = self.snd_nxt.wrapping_sub(self.snd_una);
        let act = if acked > 0 && acked <= flight {
            let n = (acked as usize).min(self.unacked.len());
            self.unacked.drain(..n);
            self.snd_una = ack;
            self.sample_rtt(ack);
            self.tries = 0;
            // the retransmission timer starts again for what is still unacknowledged
            self.last_tx = crate::arch::uptime_ms();
            if self.fin_sent && self.snd_una == self.snd_nxt && self.st == Tcp::LastAck {
                self.st = Tcp::Closed;
            }
            self.cong.acked(acked, ack)
        } else if acked == 0 && pure && !self.unacked.is_empty() && self.peer_win == old_win && old_win != 0 {
            self.cong.duplicate(self.unacked.len() as u32, self.snd_nxt)
        } else {
            Act::Nothing
        };
        if acked == 0 && self.peer_win == 0 && !self.unacked.is_empty() {
            // the peer answers our probes of its closed window: it is alive, keep probing (at most
            // every 6.4 s) instead of giving up after eight repetitions
            self.tries = self.tries.min(4);
        }
        if act == Act::Resend {
            self.resend_first();
        }
        acked > 0 && acked <= flight || self.peer_win > old_win
    }

    /// `ack` reaches the timed segment: one measurement of the round-trip time (RFC 6298 §2).
    fn sample_rtt(&mut self, ack: u32) {
        let Some((end, sent)) = self.timed else { return };
        if (ack.wrapping_sub(end) as i32) < 0 {
            return;
        }
        self.timed = None;
        let r = crate::arch::uptime_ms().saturating_sub(sent).min(60_000) as u32;
        if self.srtt == 0 {
            self.srtt = r.max(1);
            self.rttvar = r / 2;
        } else {
            self.rttvar = (3 * self.rttvar + self.srtt.abs_diff(r)) / 4;
            self.srtt = ((7 * self.srtt + r) / 8).max(1);
        }
    }

    /// Time until the first repetition: SRTT + 4·RTTVAR (RFC 6298), never below the 400 ms the
    /// stack always used. A fixed 400 ms repeated every segment on a path with a longer round trip
    /// and each repetition shrank the congestion window to one segment (HW-9 T1: Tor relays abroad,
    /// Arti gives a link 5 s for TCP, TLS and the Tor handshake together).
    fn rto(&self) -> u64 {
        u64::from(self.srtt.saturating_add(4 * self.rttvar.max(5))).clamp(RTO_MIN, RTO_MAX)
    }

    /// Send the oldest unacknowledged segment again.
    fn resend_first(&mut self) {
        self.timed = None;
        let n = self.unacked.len().min(self.smss as usize);
        let d: Vec<u8> = self.unacked.range(..n).copied().collect();
        self.last_tx = crate::arch::uptime_ms();
        tcp_out(self, self.snd_una, ACK | PSH, &d);
    }
}

/// Bounds of the retransmission timeout in ms (the lower one: what the stack always used).
const RTO_MIN: u64 = 400;
const RTO_MAX: u64 = 3_000;
/// Longest wait between two repetitions once backed off (the old timer reached 12.8 s).
const RTO_BACKOFF_MAX: u64 = 20_000;

/// Segment size after a suspected path-MTU black hole: a path with a smaller MTU (PPPoE, tunnels)
/// that neither lowers the MSS in the SYN-ACK nor lets "fragmentation needed" through drops every
/// full-size segment, also each repetition – the connection hangs until the peer gives up. Linux
/// gets past it with the ICMP message; here a full-size first segment that was repeated twice
/// without an answer is sent again in segments of this size (RFC 4821 §7.1: 1024 and above are
/// safe for IPv4; 1200 fits every tunnel in practice). G1 17.12.2026: YouTube through the
/// browser's gate – its requests of about 1500 bytes left as one 1460-byte segment and never
/// arrived; the site waited 64 s and closed (the network at the test place drops 1500-byte packets).
const BLACKHOLE_MSS: u32 = 1200;
/// Destinations with a lowered segment size, so the next connection starts with it at once.
static PATH_MSS: Mutex<Vec<(Ip, u32, u64)>> = Mutex::new(Vec::new());
const PATH_MSS_ENTRIES: usize = 64;
/// How long a lowered size is kept for a destination (then the full size is tried again).
const PATH_MSS_MS: u64 = 10 * 60_000;

/// The segment size learned for `ip`, if lower than `mss`.
fn path_mss(ip: Ip, mss: u32) -> u32 {
    let now = crate::arch::uptime_ms();
    PATH_MSS.lock().iter().find(|e| e.0 == ip && now < e.2 + PATH_MSS_MS).map_or(mss, |e| mss.min(e.1))
}

/// The segments of `s` go on with at most `mss` bytes, the first unanswered one at once.
fn resend_smaller(s: &mut Sock, mss: u32) {
    s.smss = mss;
    learn_path_mss(s.rip, mss);
    crate::kprintln!("[tcp] segments of a connection lowered to {mss} bytes (a router said so)");
    if !s.unacked.is_empty() {
        s.cong.too_big(s.snd_nxt);
        s.resend_first();
    }
}

/// Keeps the lowered segment size of `ip` (oldest entry out when full).
fn learn_path_mss(ip: Ip, mss: u32) {
    let now = crate::arch::uptime_ms();
    crate::heap::kernel(|| {
        let mut list = PATH_MSS.lock();
        list.retain(|e| e.0 != ip && now < e.2 + PATH_MSS_MS);
        if list.len() >= PATH_MSS_ENTRIES {
            list.remove(0);
        }
        if list.try_reserve(1).is_ok() {
            list.push((ip, mss, now));
        }
    });
}

/// The timer of `s` ran out: send what is unanswered again (SYN, SYN-ACK, the first segment or the FIN).
fn resend(s: &mut Sock) {
    match s.st {
        Tcp::SynSent => tcp_out(s, s.snd_una, SYN, &[]),
        Tcp::SynRcvd => tcp_out(s, s.snd_una, SYN | ACK, &[]),
        _ => {
            if !s.unacked.is_empty() {
                // a timeout: the path is congested – unless the peer's window is closed and this is a probe
                if s.peer_win != 0 {
                    s.cong.timeout(s.unacked.len() as u32, s.snd_nxt);
                }
                // a full-size segment unanswered twice: maybe a path-MTU black hole
                if s.tries >= 2 && s.smss > BLACKHOLE_MSS && s.unacked.len() > BLACKHOLE_MSS as usize {
                    s.smss = BLACKHOLE_MSS;
                    learn_path_mss(s.rip, BLACKHOLE_MSS);
                    // no address in the log: where the person connects is theirs
                    crate::kprintln!("[tcp] segments of a connection lowered to {BLACKHOLE_MSS} bytes (no answer to full-size segments)");
                }
                s.resend_first();
            } else if s.fin_sent {
                tcp_out(s, s.snd_nxt.wrapping_sub(1), FIN | ACK, &[]);
            }
        }
    }
}

fn retransmit() {
    let now = crate::arch::uptime_ms();
    let mut ss = SOCKS.lock();
    let mut dead = Vec::new();
    for (id, s) in ss.iter_mut() {
        if s.udp || matches!(s.st, Tcp::Closed | Tcp::Listen) {
            continue;
        }
        let pending = s.st == Tcp::SynSent || s.st == Tcp::SynRcvd || !s.unacked.is_empty() || (s.fin_sent && s.snd_una != s.snd_nxt);
        if !pending || now < s.last_tx + (s.rto() << s.tries.min(5)).min(RTO_BACKOFF_MAX.max(RTO_MIN << s.tries.min(5))) {
            continue;
        }
        s.timed = None;
        s.tries += 1;
        s.last_tx = now;
        if s.tries > 8 {
            s.err = -ETIMEDOUT;
            s.st = Tcp::Closed;
            s.fin_rcvd = true;
            key(*id).changed(crate::kernspeed::Src::TcpTimeout);
            // nobody holds it: it goes. One a program took stays until that program closes it – it
            // reads ETIMEDOUT there (gone from the table, its descriptor answered EBADF)
            if s.parent.is_some() && !s.taken {
                dead.push(*id);
            }
            continue;
        }
        // a connection that took another way than the best one (spread) and got no answer to two
        // SYNs: that way does not reach the peer – it pauses, the SYN goes the best way
        if s.st == Tcp::SynSent && s.tries == 2 {
            let best = src_for(s.rip);
            if let Ip::V4(was) = s.lip {
                if s.lip != best && crate::route::own(was) {
                    crate::route::no_way(was);
                    s.lip = best;
                }
            }
        }
        resend(s);
    }
    // geschlossene Sockets ohne Besitzer entfernen
    for (id, s) in ss.iter() {
        if s.parent == Some(usize::MAX) && (s.st == Tcp::Closed || now > s.last_tx + 10_000) {
            dead.push(*id);
        }
    }
    for id in dead {
        ss.remove(&id);
    }
}

// ------------------------------------------------------------------ Aufrufe der Programme

pub fn listen(id: usize) -> i64 {
    let caller = NetView::current();
    let mut ss = SOCKS.lock();
    let Some(s) = ss.get_mut(&id) else { return -9 };
    if let Err(e) = s.view(caller).may_listen() {
        return e;
    }
    give_port(&mut ss, id);
    let Some(s) = ss.get_mut(&id) else { return -9 };
    s.st = Tcp::Listen;
    0
}

/// Verbindung aufbauen; Ok(true) = fertig, Ok(false) = noch im Aufbau
pub fn connect(id: usize, ip: Ip, port: u16) -> Result<bool, i64> {
    let ip = ip.or_loopback();
    let caller = NetView::current();
    let dev = device();
    let mut ss = SOCKS.lock();
    let Some(s) = ss.get_mut(&id) else { return Err(-9) };
    s.view(caller).may_reach(ip, port, &dev)?;
    s.takes(ip)?;
    give_port(&mut ss, id);
    let Some(s) = ss.get_mut(&id) else { return Err(-9) };
    if s.udp {
        s.rip = ip;
        s.rport = port;
        return Ok(true);
    }
    match s.st {
        Tcp::Established | Tcp::CloseWait => return Ok(true),
        Tcp::SynSent => return Ok(false),
        Tcp::Closed if s.err != 0 => return Err(core::mem::replace(&mut s.err, 0)),
        _ => {}
    }
    if !crate::firewall::ausgehend_erlaubt(6, ip, port) {
        return Err(-EPERM);
    }
    if !crate::vpn::allows(6, ip, port) {
        return Err(-ENETUNREACH);
    }
    s.rip = ip;
    s.rport = port;
    let iss = crate::arch::zufall() as u32;
    s.snd_una = iss;
    s.snd_nxt = iss.wrapping_add(1);
    s.st = Tcp::SynSent;
    s.last_tx = crate::arch::uptime_ms();
    s.tries = 0;
    s.timed = Some((s.snd_nxt, s.last_tx));
    if s.lip.is_any() {
        // the connection stays on this interface; with several ways to the internet new
        // connections take them in turn (route::spread_from)
        let spread = if let Ip::V4(a) = ip { crate::route::spread_from(a).map(Ip::V4) } else { None };
        s.lip = spread.unwrap_or_else(|| src_for(ip));
    }
    tcp_out(s, iss, SYN, &[]);
    drop(ss);
    poll();
    // a local peer may already have answered inside poll(): accepted, or refused (RST)
    let mut ss = SOCKS.lock();
    match ss.get_mut(&id) {
        Some(s) if s.st == Tcp::Established => Ok(true),
        Some(s) if s.st == Tcp::Closed && s.err != 0 => Err(core::mem::replace(&mut s.err, 0)),
        _ => Ok(false),
    }
}

pub fn accept(id: usize) -> Option<usize> {
    let mut ss = SOCKS.lock();
    loop {
        let child = ss.get_mut(&id)?.backlog.pop_front()?;
        // one that timed out while it waited in the queue is gone (`retransmit`): the next one
        if let Some(c) = ss.get_mut(&child) {
            c.taken = true;
            return Some(child);
        }
    }
}

/// The listener `id` is gone: its connections that nobody accepted (complete ones in the queue,
/// half-open ones) are reset and forgotten. Kept, no program could ever reach or close them, the
/// peer waited for an answer until it gave up, and their buffers and places in the table (counted
/// against the owner's group) stayed until the next start.
fn end_unaccepted(ss: &mut BTreeMap<usize, Sock>, id: usize) {
    ss.retain(|_, c| {
        let unaccepted = c.parent == Some(id) && !c.taken;
        if unaccepted && c.st != Tcp::Closed {
            tcp_out(c, c.snd_nxt, RST | ACK, &[]);
        }
        !unaccepted
    });
}

/// Daten senden; Anzahl oder Fehler
/// Build the UDP datagram `s` sends to `to` (or its connected peer) and remember the peer, whose
/// answers may come in. Returns the destination and the datagram, or the negative error number.
/// `view`/`dev`: what the sender may reach (checked before anything is sent or remembered).
fn udp_datagram(s: &mut Sock, data: &[u8], to: Option<(Ip, u16)>, view: NetView, dev: &Device) -> Result<(Ip, Vec<u8>), i64> {
    let (ip, port) = to.unwrap_or((s.rip, s.rport));
    if port == 0 {
        return Err(-89); // EDESTADDRREQ
    }
    if data.len() > MAX_DGRAM {
        return Err(-90); // EMSGSIZE
    }
    let ip = ip.or_loopback();
    view.may_reach(ip, port, dev)?;
    s.takes(ip)?;
    if matches!(ip, Ip::V6(a) if data.len() > ip6::room(a)) {
        return Err(-90); // EMSGSIZE: nothing here takes a datagram apart
    }
    if !crate::firewall::ausgehend_erlaubt(17, ip, port) {
        return Err(-EPERM);
    }
    if !crate::vpn::allows(17, ip, port) {
        return Err(-ENETUNREACH);
    }
    if !s.peers.contains(&(ip, port)) {
        if s.peers.len() >= 16 {
            s.peers.remove(0);
        }
        s.peers.push((ip, port));
    }
    let mut u = Vec::with_capacity(8 + data.len());
    u.extend_from_slice(&s.lport.to_be_bytes());
    u.extend_from_slice(&port.to_be_bytes());
    u.extend_from_slice(&((8 + data.len()) as u16).to_be_bytes());
    u.extend_from_slice(&[0, 0]);
    u.extend_from_slice(data);
    Ok((ip, u))
}

pub fn send(id: usize, data: &[u8], to: Option<(Ip, u16)>) -> i64 {
    let caller = NetView::current();
    let dev = device();
    let mut ss = SOCKS.lock();
    let Some(s) = ss.get_mut(&id) else { return -9 };
    if s.icmp != Icmp::No {
        drop(ss);
        return icmp::send(id, data, to.map(|t| t.0));
    }
    if s.udp {
        let (view, ns) = (s.view(caller), s.ns);
        give_port(&mut ss, id);
        let Some(s) = ss.get_mut(&id) else { return -9 };
        let (ip, u) = match udp_datagram(s, data, to, view, &dev) {
            Ok(d) => d,
            Err(e) => return e,
        };
        // (over IPv4 a datagram always left with the address of its way)
        let from = if ip.is_v6() { s.source_to(ip) } else { src_for(ip) };
        drop(ss);
        send_ip_from(ns, from, ip, 17, &u);
        flush();
        poll();
        return data.len() as i64;
    }
    if !matches!(s.st, Tcp::Established | Tcp::CloseWait) {
        return if s.err != 0 { s.err } else { -32 };
    }
    if data.is_empty() {
        return 0;
    }
    let n = data.len().min(s.send_room());
    if n == 0 {
        return -EAGAIN;
    }
    // room for the copy kept until the peer acknowledges (charged to the sender)
    let unacked = &mut s.unacked;
    if crate::heap::fallible(|| unacked.try_reserve(n)).is_err() {
        return -105; // ENOBUFS
    }
    if s.unacked.is_empty() {
        s.last_tx = crate::arch::uptime_ms(); // the retransmission timer starts
    }
    // in segments of the size the peer accepts (`smss`)
    let smss = s.smss as usize;
    if s.timed.is_none() {
        s.timed = Some((s.snd_nxt.wrapping_add(n.min(smss) as u32), crate::arch::uptime_ms()));
    }
    for part in data[..n].chunks(smss) {
        let seq = s.snd_nxt;
        s.unacked.extend(part.iter().copied());
        s.snd_nxt = s.snd_nxt.wrapping_add(part.len() as u32);
        tcp_out(s, seq, ACK | PSH, part);
    }
    drop(ss);
    flush();
    n as i64
}

impl Sock {
    /// Bytes a write may send now: the congestion window, the peer's window and the send buffer,
    /// less what is in flight. Nothing in flight: at least one byte, which probes a closed window
    /// (RFC 9293 §3.8.6.1). Less than a segment while data is in flight: nothing, the writer waits
    /// for the acknowledgement (no small segments, RFC 9293 §3.8.6.2.1).
    fn send_room(&self) -> usize {
        let limit = self.cong.limit(self.peer_win) as usize;
        match self.unacked.len() {
            0 => limit.max(1),
            flight => match limit.saturating_sub(flight) {
                room if room < self.smss as usize => 0,
                room => room,
            },
        }
    }
}

pub enum Recv {
    Data(Vec<u8>, Option<(Ip, u16)>),
    Eof,
    Wait,
    Err(i64),
}

/// Bytes the next receive finds at most (of a datagram: the first one).
pub fn waiting(id: usize) -> usize {
    SOCKS.lock().get(&id).map_or(0, |s| if s.udp { s.dgrams.front().map_or(0, |d| d.2.len()) } else { s.rx.len() })
}

pub fn recv(id: usize, max: usize, peek: bool) -> Recv {
    poll();
    let mut ss = SOCKS.lock();
    let Some(s) = ss.get_mut(&id) else { return Recv::Err(-9) };
    if s.udp {
        return match if peek { s.dgrams.front().cloned() } else { s.dgrams.pop_front() } {
            Some((ip, port, mut d)) => {
                d.truncate(max);
                Recv::Data(d, Some((ip, port)))
            }
            None => Recv::Wait,
        };
    }
    if !s.rx.is_empty() {
        let n = max.min(s.rx.len());
        let Some(mut d) = crate::mem::try_with_capacity::<u8>(n) else { return Recv::Err(-12) };
        if peek {
            d.extend(s.rx.iter().take(n).copied());
        } else {
            let before = s.seen_window(s.rcv_free());
            d.extend(s.rx.drain(..n));
            // the window had shrunk below a quarter and opened again: tell the peer now, not at its
            // next window probe
            let quarter = s.seen_window(TCP_RX) / 4;
            if before < quarter && s.seen_window(s.rcv_free()) >= quarter && matches!(s.st, Tcp::Established | Tcp::FinWait) {
                tcp_out(s, s.snd_nxt, ACK, &[]);
            }
        }
        return Recv::Data(d, None);
    }
    if s.fin_rcvd || s.st == Tcp::Closed {
        if s.err != 0 && s.err != -ECONNREFUSED {
            return Recv::Err(core::mem::replace(&mut s.err, 0));
        }
        return Recv::Eof;
    }
    if matches!(s.st, Tcp::Listen | Tcp::Closed) && s.rport == 0 {
        return Recv::Err(-ENOTCONN);
    }
    Recv::Wait
}

pub fn shutdown_write(id: usize) {
    let mut ss = SOCKS.lock();
    if let Some(s) = ss.get_mut(&id) {
        if !s.udp && !s.fin_sent && matches!(s.st, Tcp::Established | Tcp::CloseWait) {
            s.fin_sent = true;
            let seq = s.snd_nxt;
            s.snd_nxt = s.snd_nxt.wrapping_add(1);
            s.st = if s.st == Tcp::CloseWait { Tcp::LastAck } else { Tcp::FinWait };
            s.last_tx = crate::arch::uptime_ms();
            tcp_out(s, seq, FIN | ACK, &[]);
        }
    }
    drop(ss);
    flush();
}

pub fn close(id: usize) {
    shutdown_write(id);
    let mut ss = SOCKS.lock();
    let gone = match ss.get(&id) {
        Some(s) => s.udp || matches!(s.st, Tcp::Closed | Tcp::Listen | Tcp::SynSent),
        None => false,
    };
    if gone {
        let listened = ss.remove(&id).is_some_and(|s| !s.udp && s.st == Tcp::Listen);
        if listened {
            end_unaccepted(&mut ss, id);
            drop(ss);
            flush();
        }
    } else if let Some(s) = ss.get_mut(&id) {
        // wird nach FIN-Austausch/Zeitablauf entfernt
        s.parent = Some(usize::MAX);
    }
}

/// Lesebereit (Daten, Verbindung zum Annehmen, Ende), schreibbereit
pub fn readiness(id: usize) -> (bool, bool) {
    let ss = SOCKS.lock();
    let Some(s) = ss.get(&id) else { return (true, true) };
    if s.udp {
        return (!s.dgrams.is_empty(), true);
    }
    let r = !s.rx.is_empty() || !s.backlog.is_empty() || s.fin_rcvd || s.st == Tcp::Closed;
    let w = matches!(s.st, Tcp::Established | Tcp::CloseWait) && s.send_room() > 0 || s.st == Tcp::Closed;
    (r, w)
}

/// Whether an upload could go on over this socket: room for a whole segment. Stricter than being writable: a
/// peer whose window is shut lets one byte through as the probe (`send_room`), and that is not worth waking a
/// held program for.
pub fn takes_segment(id: usize) -> bool {
    let ss = SOCKS.lock();
    let Some(s) = ss.get(&id) else { return true };
    let open = matches!(s.st, Tcp::Established | Tcp::CloseWait);
    s.udp || s.st == Tcp::Closed || open && s.send_room() >= s.smss as usize
}

/// What `poll` reports besides reading and writing, as Linux does: POLLERR while an error waits for
/// `SO_ERROR`, POLLHUP once a TCP connection that had a peer is closed. A non-blocking `connect` learns its
/// end there: a refused, reset or timed-out attempt is writable *and* in error – writable alone means
/// "connected" to its caller (Rust's `connect_timeout`, mio, tokio), so a refused attempt read as a
/// connection.
pub fn error_hangup(id: usize) -> (bool, bool) {
    let ss = SOCKS.lock();
    let Some(s) = ss.get(&id) else { return (false, false) };
    (s.err != 0, !s.udp && s.st == Tcp::Closed && s.rport != 0)
}

pub fn names(id: usize) -> Option<((Ip, u16), (Ip, u16))> {
    let ss = SOCKS.lock();
    let s = ss.get(&id)?;
    let lip = match s.lip {
        Ip::ANY4 => Ip::V4(my_ip()),
        // connected: the address it sends from (the C library orders a name's addresses by it)
        Ip::ANY6 if !s.rip.is_any() => src_for(s.rip),
        lip => lip,
    };
    Some(((lip, s.lport), (s.rip, s.rport)))
}

pub fn set_nonblock(id: usize, nb: bool) {
    if let Some(s) = SOCKS.lock().get_mut(&id) {
        s.nonblock = nb;
    }
}

pub fn is_nonblock(id: usize) -> bool {
    SOCKS.lock().get(&id).map(|s| s.nonblock).unwrap_or(false)
}

/// Longest a blocking call on the socket waits, in milliseconds (0: without limit); `send`: `SO_SNDTIMEO`
/// (sending, connecting), else `SO_RCVTIMEO` (receiving, accepting).
pub fn timeout(id: usize, send: bool) -> u64 {
    SOCKS.lock().get(&id).map_or(0, |s| s.timeouts[send as usize])
}

pub fn set_timeout(id: usize, send: bool, ms: u64) {
    if let Some(s) = SOCKS.lock().get_mut(&id) {
        s.timeouts[send as usize] = ms;
    }
}

/// Whether the socket is a TCP one (else UDP or ICMP), and whether it listens.
pub fn kind(id: usize) -> (bool, bool) {
    SOCKS.lock().get(&id).map_or((false, false), |s| (!s.udp, !s.udp && s.st == Tcp::Listen))
}

/// `shutdown` for reading on a listener: it stops listening, its connections nobody accepted end, and
/// a thread waiting in `accept` wakes up.
pub fn stop_listening(id: usize) {
    let mut ss = SOCKS.lock();
    let Some(s) = ss.get_mut(&id).filter(|s| !s.udp && s.st == Tcp::Listen) else { return };
    s.st = Tcp::Closed;
    s.backlog.clear();
    end_unaccepted(&mut ss, id);
    drop(ss);
    key(id).changed(crate::kernspeed::Src::Tcp);
    flush();
}

pub fn pending_error(id: usize) -> i64 {
    SOCKS.lock().get_mut(&id).map(|s| core::mem::replace(&mut s.err, 0)).unwrap_or(0)
}

/// Anzeige für `netz`: offene Verbindungen
pub fn list() -> Vec<alloc::string::String> {
    SOCKS
        .lock()
        .values()
        .map(|s| {
            alloc::format!(
                "{} {}:{} -> {}:{} {:?}",
                match (s.icmp, s.udp) {
                    (Icmp::No, true) => "udp",
                    (Icmp::No, false) => "tcp",
                    _ => "icmp",
                },
                s.lip, s.lport, s.rip, s.rport, s.st
            )
        })
        .collect()
}

/// The key threads waiting for socket `id` watch (`waitkey`): moved by every change a waiter can
/// see – data or a datagram in, a connection to accept, the connection up, acknowledged (room to
/// send), ended, reset or timed out. A segment for one socket wakes the waiters of that socket only.
pub fn key(id: usize) -> crate::waitkey::Key {
    crate::waitkey::Key::of_id(id as u64)
}

/// Events of streaming devices passed on and held back by [`bump_paced`].
static PACED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// A streaming device (sound card, camera) finished a packet. Each report makes the threads waiting
/// for `key` look again and a wake pass run, and a stream brings a packet each millisecond or more: passed
/// on at most once in `ms` (`last`: the device class's time of the last one, in ms since start).
/// The stream goes on, so what is held back is seen with the next packet after that time.
pub fn bump_paced(last: &AtomicU64, ms: u64, key: crate::waitkey::Key, src: crate::kernspeed::Src) {
    let now = crate::arch::uptime_ms();
    let was = last.load(Ordering::Relaxed);
    let pass = now.saturating_sub(was) >= ms && last.compare_exchange(was, now, Ordering::Relaxed, Ordering::Relaxed).is_ok();
    PACED[!pass as usize].fetch_add(1, Ordering::Relaxed);
    if pass {
        key.changed(src);
    }
}

/// Stream events passed on and held back since the start (`/proc/ultar/zeitplan`).
pub fn paced() -> (u64, u64) {
    (PACED[0].load(Ordering::Relaxed), PACED[1].load(Ordering::Relaxed))
}

/// How socket `id` stands (`waitkey`): what a wait for it remembers before it looks at the socket.
pub fn gen(id: usize) -> crate::waitkey::Seen {
    key(id).seen()
}
