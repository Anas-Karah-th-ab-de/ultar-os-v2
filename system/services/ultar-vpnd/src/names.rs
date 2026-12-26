//! Where the server is now. Until 26.12.2026 its name was looked for once, when the tunnel began: a
//! server at home, whose connection gets a new address every day, was gone after that, and with a full
//! tunnel the whole device was off the network until somebody switched the VPN off and on again.
//!
//! A server that does not answer is looked up anew ([`look_up`]), at the name servers of the networks
//! around the tunnel: its own are behind the server that is not there. The lock lets this one question
//! out and none of another program (`frage <server> <port>`, `ultar_firewall::vpn`).

use crate::conf::Endpoint;
use crate::tunnel::IFNAME;
use crate::ultar::control;
use std::hash::{BuildHasher, Hasher};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::path::Path;
use std::time::Duration;

/// The kinds of DNS records asked for: an IPv4 and an IPv6 address.
pub const A: u16 = 1;
/// See [`A`].
pub const AAAA: u16 = 28;
/// How long one name server has for its answer, and how often it is asked.
const WAIT: Duration = Duration::from_millis(1500);
const TRIES: usize = 2;

/// A DNS question for the records of `kind` of `name` (recursion desired) with id `id`.
pub fn query(name: &str, id: u16, kind: u16) -> Option<Vec<u8>> {
    let mut q = Vec::with_capacity(32 + name.len());
    q.extend_from_slice(&id.to_be_bytes());
    q.extend_from_slice(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 {
            return None;
        }
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.push(0);
    q.extend_from_slice(&kind.to_be_bytes());
    q.extend_from_slice(&[0, 1]);
    Some(q)
}

/// The position behind the name at `p`.
fn behind_name(reply: &[u8], mut p: usize) -> Option<usize> {
    loop {
        let l = usize::from(*reply.get(p)?);
        match l {
            0 => return Some(p + 1),
            _ if l & 0xc0 == 0xc0 => return Some(p + 2),
            _ => p += l + 1,
        }
    }
}

/// The record at `p`: its kind, its data and where the next one begins.
fn record(reply: &[u8], p: usize) -> Option<(u16, &[u8], usize)> {
    let p = behind_name(reply, p)?;
    let head = reply.get(p..p + 10)?;
    let len = usize::from(u16::from_be_bytes([head[8], head[9]]));
    let data = reply.get(p + 10..p + 10 + len)?;
    Some((u16::from_be_bytes([head[0], head[1]]), data, p + 10 + len))
}

/// The addresses in an answer to question `id` (none: no answer, an error, no record of `kind`).
pub fn answers(reply: &[u8], id: u16, kind: u16) -> Vec<IpAddr> {
    let mut found = Vec::new();
    let head = reply.get(..12).unwrap_or(&[0; 12]);
    if head[..2] != id.to_be_bytes() || head[2] & 0x80 == 0 || head[3] & 0x0f != 0 {
        return found;
    }
    let questions = u16::from_be_bytes([head[4], head[5]]);
    let mut at = Some(12);
    for _ in 0..questions {
        at = at.and_then(|p| behind_name(reply, p)).map(|p| p + 4);
    }
    for _ in 0..u16::from_be_bytes([head[6], head[7]]) {
        let Some((k, data, next)) = at.and_then(|p| record(reply, p)) else {
            break;
        };
        at = Some(next);
        found.extend(match (k == kind, kind) {
            (true, A) => <[u8; 4]>::try_from(data).ok().map(IpAddr::from),
            (true, _) => <[u8; 16]>::try_from(data).ok().map(IpAddr::from),
            _ => None,
        });
    }
    found
}

/// Asks `server` for `name`. `before` hears the port the question leaves from.
fn ask(server: IpAddr, name: &str, kind: u16, before: impl FnOnce(u16)) -> Option<Vec<IpAddr>> {
    let any = match server {
        IpAddr::V4(_) => IpAddr::from(Ipv4Addr::UNSPECIFIED),
        IpAddr::V6(_) => IpAddr::from(Ipv6Addr::UNSPECIFIED),
    };
    let socket = UdpSocket::bind((any, 0)).ok()?;
    before(socket.local_addr().ok()?.port());
    socket.set_read_timeout(Some(WAIT)).ok()?;
    socket.connect((server, 53)).ok()?;
    // (nobody can guess it: the standard library draws the keys of its hash tables at random)
    let id = std::hash::RandomState::new().build_hasher().finish() as u16;
    let q = query(name, id, kind)?;
    let mut buf = [0u8; 1500];
    for _ in 0..TRIES {
        socket.send(&q).ok()?;
        while let Ok(n) = socket.recv(&mut buf) {
            let found = answers(&buf[..n], id, kind);
            if !found.is_empty() {
                return Some(found);
            }
        }
    }
    None
}

/// The name servers of the networks this device is in, those of the one in use first.
fn servers(root: &Path) -> Vec<IpAddr> {
    let mut all: Vec<(bool, IpAddr)> = Vec::new();
    let cards = std::fs::read_dir(root.join("sys/class/net"));
    for card in cards.into_iter().flatten().flatten() {
        if card.file_name() == IFNAME {
            continue;
        }
        let text = std::fs::read_to_string(card.path().join("ultar_ipv4")).unwrap_or_default();
        let idle = !text.lines().any(|l| l == "active=1");
        let dns = text.lines().filter_map(|l| l.strip_prefix("dns="));
        let dns = dns.flat_map(str::split_whitespace);
        all.extend(dns.filter_map(|a| Some((idle, a.parse().ok()?))));
    }
    all.sort();
    all.dedup();
    all.into_iter().map(|a| a.1).collect()
}

/// The addresses the server's name has now, of the same family as before (`v6`).
pub fn look_up(root: &Path, at: &Endpoint, v6: bool) -> Vec<SocketAddr> {
    let lock = control(root);
    let place = |ip: IpAddr| SocketAddr::new(ip, at.port);
    if !lock.exists() {
        // another kernel: nothing is locked, the system's own way to names is asked
        let all = (at.host.as_str(), at.port).to_socket_addrs();
        return all
            .into_iter()
            .flatten()
            .filter(|a| a.is_ipv6() == v6)
            .collect();
    }
    let kind = if v6 { AAAA } else { A };
    let found = servers(root).into_iter().find_map(|server| {
        let one = |port| drop(std::fs::write(&lock, format!("frage {server} {port}")));
        let found = ask(server, &at.host, kind, one);
        let _ = std::fs::write(&lock, "frage aus");
        found
    });
    found.into_iter().flatten().map(place).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(a: &str) -> IpAddr {
        a.parse().unwrap()
    }

    #[test]
    fn every_address_of_an_answer() {
        let q = query("vpn.example.org", 0x1234, AAAA).unwrap();
        assert_eq!(q[q.len() - 4..], [0, 28, 0, 1]);
        assert!(query("bad..name", 1, A).is_none());
        // the question again, then records with compressed names
        let record = |kind: u16, data: &[u8]| {
            let mut r = vec![0xc0, 12];
            r.extend_from_slice(&kind.to_be_bytes());
            r.extend_from_slice(&[0, 1, 0, 0, 0, 60, 0, data.len() as u8]);
            r.extend_from_slice(data);
            r
        };
        let mut r = q.clone();
        (r[2], r[3], r[7]) = (0x81, 0x80, 4);
        r.extend(record(5, &[0xc0, 12]));
        r.extend(record(A, &[203, 0, 113, 7]));
        r.extend(record(AAAA, &[0x20; 16]));
        r.extend(record(A, &[203, 0, 113, 8]));
        let both = [ip("203.0.113.7"), ip("203.0.113.8")];
        assert_eq!(answers(&r, 0x1234, A), both);
        assert_eq!(answers(&r, 0x1234, AAAA).len(), 1);
        let other = answers(&r, 0x9999, A);
        assert!(other.is_empty(), "another question's answer");
        // cut anywhere: what was whole counts, and nothing breaks
        for n in 0..r.len() {
            assert!(answers(&r[..n], 0x1234, A).len() < 2);
        }
        r[3] = 0x83;
        assert!(answers(&r, 0x1234, A).is_empty(), "NXDOMAIN");
    }

    #[test]
    fn the_networks_name_servers_and_never_the_tunnels() {
        let root = std::env::temp_dir().join(format!("vpnd-names-{}", std::process::id()));
        let card = |name: &str, text: &str| {
            let d = root.join("sys/class/net").join(name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("ultar_ipv4"), text).unwrap();
        };
        card("eth0", "state=bound\nactive=0\ndns=10.0.0.1\n");
        card("wlan0", "state=bound\nactive=1\ndns=192.0.2.1 9.9.9.9\n");
        card(IFNAME, "state=static\nactive=0\ndns=10.9.0.1\n");
        card("eth1", "state=nolink\nactive=0\n");
        let all = [ip("9.9.9.9"), ip("192.0.2.1"), ip("10.0.0.1")];
        assert_eq!(servers(&root), all);
        let _ = std::fs::remove_dir_all(&root);
    }
}
