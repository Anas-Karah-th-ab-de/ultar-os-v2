//! Target `netlink`: what a process writes to a netlink socket of the kernel (OFFEN-PLAN 7.30 b) –
//! route requests (`rtnl.rs`: links, addresses, routes) and Generic Netlink (`genl.rs`: the
//! controller and nl80211 – scan, connect, SAE authentication, keys, EAPOL), both unchanged via
//! `ultar-fuzz-kern`; with them the events of a WLAN card (frames from the air: EAPOL,
//! authentication) that `genl::poll` hands to the sockets.
//!
//! The flags (first byte) choose the world: bit 0 the caller in the host's namespace (else in a
//! cell's own one), bit 1 a WLAN card is there, bit 2 its firmware answers nothing, bit 3 the scan
//! results carry the elements of the last piece. A sequence is `[control u8][length u16 LE][bytes]…`
//! as in `netproto`; the control byte of a piece:
//!
//! * bit 0: written to the Generic Netlink socket, else to the route socket;
//! * bit 1: the card reports an event first (bits 2–3: scan done, disconnected, EAPOL frame or
//!   authentication frame, the piece's bytes as the frame);
//! * bit 4: the piece is the scan results' elements only, not a request.
//!
//! Besides "no panic, no overflow", every packet the kernel puts into a socket is checked: whole
//! netlink messages, each attribute at least its header long and inside its message.

use std::collections::VecDeque;
use ultar_fuzz_kern::drivers::wlan::{Card, Event};
use ultar_fuzz_kern::netlink::{self, Card as NetCard};
use ultar_fuzz_kern::{dhcp, genl, rtnl};
use ultar_iwl::frame::Bss;

const GENERIC: u64 = 16;
const SOCK_RAW_CLOEXEC: u64 = 3 | 0x80000;
const GENL_ID_CTRL: u16 = 16;
const NL80211: u16 = 28;

/// The pieces of a sequence: (control, bytes).
fn pieces(mut data: &[u8]) -> Vec<(u8, &[u8])> {
    let mut out = Vec::new();
    while data.len() >= 3 && out.len() < 32 {
        let len = usize::from(u16::from_le_bytes([data[1], data[2]])).min(data.len() - 3);
        out.push((data[0], &data[3..3 + len]));
        data = &data[3 + len..];
    }
    out
}

fn sequence(items: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (control, bytes) in items {
        out.push(*control);
        out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(bytes);
    }
    out
}

/// The attributes of `d` are whole: each at least 4 bytes long and inside `d`.
fn check_attrs(d: &[u8], what: &str) {
    let mut d = d;
    while !d.is_empty() {
        assert!(
            d.len() >= 4,
            "{what}: {} bytes left after the last attribute",
            d.len()
        );
        let len = usize::from(u16::from_le_bytes([d[0], d[1]]));
        assert!(
            len >= 4 && len <= d.len(),
            "{what}: attribute of length {len} with {} bytes left",
            d.len()
        );
        d = &d[((len + 3) & !3).min(d.len())..];
    }
}

/// A packet the kernel put into a socket: whole messages, whole attributes.
fn check_packet(p: &[u8], generic: bool) {
    let mut off = 0;
    while off < p.len() {
        let h = &p[off..];
        assert!(h.len() >= 16, "message header cut: {} bytes", h.len());
        let len = u32::from_le_bytes([h[0], h[1], h[2], h[3]]) as usize;
        assert!(
            len >= 16 && len <= h.len(),
            "message of length {len} in {} bytes",
            h.len()
        );
        let typ = u16::from_le_bytes([h[4], h[5]]);
        let body = &h[16..len];
        // the fixed part before the attributes: genl header, ifinfomsg, ifaddrmsg, rtmsg
        let fixed = match (generic, typ) {
            (_, 2 | 3) => body.len(), // error, done
            (true, _) => 4,
            (false, 16) => 16,
            (false, 20) => 8,
            (false, 24) => 12,
            _ => body.len(),
        };
        assert!(
            body.len() >= fixed,
            "message {typ}: body {} < {fixed}",
            body.len()
        );
        check_attrs(&body[fixed..], &format!("message {typ}"));
        off += (len + 3) & !3;
    }
}

/// Checks and empties the queue of `fd`.
fn drain(fd: i64, generic: bool) {
    if let Some(q) = netlink::queue(fd as u64) {
        for p in q.packets.lock().drain(..) {
            check_packet(&p, generic);
        }
    }
}

fn world(flags: u8) {
    let config = |last| dhcp::Config {
        ip: [192, 168, 7, last],
        mask: [255, 255, 255, 0],
        gw: [192, 168, 7, 1],
    };
    let cards = vec![
        (
            NetCard {
                name: "eth0".into(),
                mac: [2, 0, 0, 0, 0, 1],
                link: Some(true),
            },
            Some(config(20)),
        ),
        (
            NetCard {
                name: "wlan0".into(),
                mac: [2, 0, 0, 0, 0, 7],
                link: None,
            },
            None,
        ),
    ];
    let wlan = (flags & 2 != 0).then(|| Card {
        present: true,
        failing: flags & 4 != 0,
        mac: [2, 0, 0, 0, 0, 7],
        results: Vec::new(),
        events: VecDeque::new(),
        link: None,
        wish: Default::default(),
        country: None,
    });
    netlink::reset(cards, wlan, flags & 1 != 0);
}

fn bss(ies: &[u8]) -> Bss {
    Bss {
        bssid: [2, 0, 0, 0, 0, 9],
        channel: 36,
        capability: 0x11,
        beacon_interval: 100,
        ies: ies.to_vec(),
        signal_dbm: -48,
    }
}

fn event(control: u8, frame: &[u8]) -> Event {
    match (control >> 2) & 3 {
        0 => Event::ScanDone,
        1 => Event::Disconnected {
            reason: u16::from(frame.first().copied().unwrap_or(3)),
            by_ap: control & 0x20 != 0,
        },
        2 => Event::Eapol {
            from: [2, 0, 0, 0, 0, 9],
            frame: frame.to_vec(),
        },
        _ => Event::AuthFrame {
            frame: frame.to_vec(),
        },
    }
}

/// The kernel's netlink state is global (sockets, card): one run at a time, also among tests.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// See the module documentation.
pub fn run(data: &[u8]) {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let flags = data.first().copied().unwrap_or(0);
    world(flags);
    let route = rtnl::socket(SOCK_RAW_CLOEXEC, 0);
    let generic = rtnl::socket(SOCK_RAW_CLOEXEC, GENERIC);
    assert!(route >= 0 && generic >= 0, "sockets {route} {generic}");
    // the generic socket joins the groups scan (1) and mlme (2); from a cell it may not
    let joined = if flags & 1 != 0 { 0 } else { -1 };
    for group in [1u32, 2] {
        netlink::set_memory(&group.to_le_bytes());
        let answer = rtnl::setsockopt(generic as u64, 270, 1, 0x1000, 4);
        assert_eq!(answer, Some(joined));
    }
    for (control, bytes) in pieces(data.get(1..).unwrap_or_default()) {
        if control & 0x10 != 0 {
            if flags & 8 != 0 {
                ultar_fuzz_kern::drivers::wlan::set_results(vec![bss(bytes)]);
            }
            continue;
        }
        if control & 2 != 0 {
            ultar_fuzz_kern::drivers::wlan::push_event(event(control, bytes));
        }
        let fd = if control & 1 != 0 { generic } else { route };
        // both sockets stay open for the whole run
        let Some(q) = rtnl::route_fd(fd as u64) else {
            unreachable!("socket {fd} of this module is gone")
        };
        let taken = rtnl::request(&q, bytes);
        assert!(
            taken == bytes.len() as i64 || taken == -105,
            "request of {} bytes: {taken}",
            bytes.len()
        );
        genl::poll();
        drain(route, false);
        drain(generic, true);
    }
}

fn nl(typ: u16, flags: u16, seq: u32, body: &[u8]) -> Vec<u8> {
    let mut m = Vec::new();
    m.extend_from_slice(&((16 + body.len()) as u32).to_le_bytes());
    m.extend_from_slice(&typ.to_le_bytes());
    m.extend_from_slice(&flags.to_le_bytes());
    m.extend_from_slice(&seq.to_le_bytes());
    m.extend_from_slice(&0u32.to_le_bytes());
    m.extend_from_slice(body);
    m
}

fn attr(typ: u16, data: &[u8]) -> Vec<u8> {
    let mut a = Vec::new();
    a.extend_from_slice(&((4 + data.len()) as u16).to_le_bytes());
    a.extend_from_slice(&typ.to_le_bytes());
    a.extend_from_slice(data);
    while a.len() % 4 != 0 {
        a.push(0);
    }
    a
}

/// A Generic Netlink request: command and attributes.
fn genl_req(family: u16, command: u8, seq: u32, attrs: &[Vec<u8>]) -> Vec<u8> {
    let mut body = vec![command, 1, 0, 0];
    for a in attrs {
        body.extend_from_slice(a);
    }
    nl(family, 5, seq, &body) // NLM_F_REQUEST | NLM_F_ACK
}

const RSN: [u8; 22] = [
    0x30, 0x14, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 2, 0, 0,
];
const AP: [u8; 6] = [2, 0, 0, 0, 0, 9];

/// The three route dumps and a request the kernel does not serve.
fn route_seed() -> Vec<u8> {
    const DUMP: u16 = 0x301;
    let mut route = vec![1];
    route.extend(sequence(&[
        (
            0,
            [
                nl(18, DUMP, 1, &[0; 16]),
                nl(22, DUMP, 2, &[0; 8]),
                nl(26, DUMP, 3, &[0; 12]),
            ]
            .concat(),
        ),
        (0, nl(16, 5, 4, &[0; 16])),
    ]));
    route
}

/// nl80211 as `ultar-netd` speaks it, with the events of a handshake.
fn wlan_seed() -> Vec<u8> {
    let mut ies = vec![0, 4];
    ies.extend_from_slice(b"cafe");
    ies.extend_from_slice(&RSN);
    let u32le = |v: u32| v.to_le_bytes();
    let mut wlan = vec![1 | 2 | 8];
    wlan.extend(sequence(&[
        (0x10, ies),
        (1, genl_req(GENL_ID_CTRL, 3, 1, &[attr(2, b"nl80211\0")])),
        (1, genl_req(NL80211, 5, 2, &[])),
        (1, genl_req(NL80211, 33, 3, &[attr(3, &u32le(4))])),
        (1 | 2, genl_req(NL80211, 32, 4, &[])), // scan done, then the results
        (
            1,
            genl_req(
                NL80211,
                46,
                5,
                &[attr(6, &AP), attr(52, b"cafe"), attr(42, &RSN)],
            ),
        ),
        (1 | 2 | 8, vec![2, 3, 0, 0x5f, 2, 0, 0x8a, 0, 16]), // EAPOL message 1 (start)
    ]));
    wlan.extend(sequence(&handshake()));
    wlan
}

/// The second half of the WLAN seed: EAPOL out, keys, port open, station, SAE, disconnect.
fn handshake() -> Vec<(u8, Vec<u8>)> {
    let u32le = |v: u32| v.to_le_bytes();
    vec![
        (
            1,
            genl_req(NL80211, 129, 6, &[attr(6, &AP), attr(51, &[2, 3, 0, 0x5f])]),
        ),
        (
            1,
            genl_req(
                NL80211,
                11,
                7,
                &[
                    attr(7, &[0x11; 16]),
                    attr(8, &[0]),
                    attr(6, &AP),
                    attr(55, &u32le(1)),
                ],
            ),
        ),
        (
            1,
            genl_req(NL80211, 18, 8, &[attr(67, &[2, 0, 0, 0, 2, 0, 0, 0])]),
        ),
        (1, genl_req(NL80211, 17, 9, &[])),
        (
            1,
            genl_req(
                NL80211,
                37,
                10,
                &[
                    attr(6, &AP),
                    attr(53, &u32le(4)),
                    attr(156, &[1, 0, 0, 0, 19, 0]),
                ],
            ),
        ),
        (1 | 2 | 4, vec![1]), // disconnected
        (
            1,
            genl_req(NL80211, 48, 11, &[attr(54, &3u16.to_le_bytes())]),
        ),
    ]
}

/// The card as an access point (what it can, beacon, a guest, its frames), and what it does beside
/// connecting: power saving, the rules of the country.
fn host_seed() -> Vec<u8> {
    let u32le = |v: u32| v.to_le_bytes();
    let beacon = [
        attr(38, &u32le(2412)),
        attr(12, &u32le(100)),
        attr(13, &u32le(2)),
        attr(14, &[0x80; 60]),
        attr(15, &[48, 2, 1, 0]),
    ];
    let guest = [
        attr(6, &AP),
        attr(16, &[1, 0]),
        attr(19, &[0x82, 0x84]),
        attr(67, &[0xa0, 0, 0, 0, 0xa0, 0, 0, 0]),
    ];
    let country = [
        attr(195, &u32le(0x02_554c)),
        attr(196, &u32le(1)),
        attr(197, &[1]),
    ];
    let all: [(u8, &[Vec<u8>]); 11] = [
        (1, &[]),
        (6, &[attr(5, &u32le(3))]),
        (15, &beacon),
        (19, &guest),
        (59, &[attr(51, &[0xd0; 28])]),
        (17, &[]),
        (61, &[attr(93, &u32le(1))]),
        (62, &[]),
        (103, &country),
        (1, &[]),
        (16, &[]),
    ];
    let asks = (1u32..).zip(all);
    let asks: Vec<_> = asks
        .map(|(seq, (command, attrs))| (1, genl_req(NL80211, command, seq, attrs)))
        .collect();
    [vec![1 | 2], sequence(&asks)].concat()
}

/// Start inputs: the route dumps; nl80211 as `ultar-netd` speaks it (family, interface, scan,
/// connect with an RSN element, keys, port open, station) with the events of a handshake, and as an
/// access point.
pub fn seeds() -> Vec<Vec<u8>> {
    vec![route_seed(), wlan_seed(), host_seed()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seeds_reach_the_dumps_and_nl80211() {
        for seed in seeds() {
            run(&seed);
        }
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        // the family answer names nl80211 and both groups; GET_INTERFACE answers with wlan0
        world(1 | 2);
        let generic = rtnl::socket(SOCK_RAW_CLOEXEC, GENERIC);
        let q = rtnl::route_fd(generic as u64).unwrap();
        rtnl::request(&q, &genl_req(GENL_ID_CTRL, 3, 1, &[attr(2, b"nl80211\0")]));
        rtnl::request(&q, &genl_req(NL80211, 5, 2, &[]));
        let packets: Vec<Vec<u8>> = q.packets.lock().drain(..).collect();
        let all = packets.concat();
        assert!(
            all.windows(5).any(|w| w == b"mlme\0"),
            "groups in the family answer"
        );
        assert!(all.windows(6).any(|w| w == b"wlan0\0"), "interface answer");
        for p in &packets {
            check_packet(p, true);
        }
        // the route dump lists both cards
        world(1);
        let route = rtnl::socket(SOCK_RAW_CLOEXEC, 0);
        let q = rtnl::route_fd(route as u64).unwrap();
        rtnl::request(&q, &nl(18, 0x301, 1, &[0; 16]));
        let all = q.packets.lock().drain(..).collect::<Vec<_>>().concat();
        assert!(all.windows(5).any(|w| w == b"eth0\0") && all.windows(6).any(|w| w == b"wlan0\0"));
    }

    /// Without a fuzzer at hand: seeds with changed bytes. `ULTAR_FUZZ_ROUNDS` for more.
    #[test]
    fn many_inputs_run() {
        let rounds = std::env::var("ULTAR_FUZZ_ROUNDS").ok();
        let rounds = rounds.and_then(|r| r.parse().ok()).unwrap_or(4000u64);
        let seeds = seeds();
        for round in 0..rounds {
            let mut d = crate::tcp::way::Dice(round);
            let mut s = seeds[d.roll() as usize % seeds.len()].clone();
            for _ in 0..d.roll() % 24 {
                let at = d.roll() as usize % s.len();
                s[at] = d.roll() as u8;
            }
            let run = std::panic::catch_unwind(|| run(&s));
            assert!(run.is_ok(), "round {round}: {s:?}");
        }
    }
}
