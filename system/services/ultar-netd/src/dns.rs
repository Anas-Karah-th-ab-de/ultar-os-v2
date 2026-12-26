//! The DNS configuration of the device: `resolv.conf` written by this
//! service (atomically, mode 0644) from the VPN's servers first, then those
//! of the DHCP lease; at most three, as the resolver reads no more. An IPv6
//! server that is only valid on its link carries the interface (`fe80::1%eth0`).

use std::io::Write;
use std::net::{IpAddr, Ipv6Addr};
use std::path::Path;
use ultar_vpnd::names;

/// Most servers written.
pub const MAX_SERVERS: usize = 3;

/// One name server of the file: an address, with its interface where it needs one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Server {
    ip: IpAddr,
    interface: Option<String>,
}

impl Server {
    /// Reads `9.9.9.9`, `2001:db8::53` or `fe80::1%eth0`. A link-local address without an interface
    /// leads nowhere, one with a name that is none could change the file: `None`.
    pub fn parse(s: &str) -> Option<Server> {
        let (ip, interface) = match s.split_once('%') {
            Some((ip, i)) => (ip.parse().ok()?, Some(i.to_owned())),
            None => (s.parse().ok()?, None),
        };
        let local = matches!(ip, IpAddr::V6(a) if link_local(&a));
        let named = |i: &String| {
            (1..16).contains(&i.len()) && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        };
        (local == interface.as_ref().is_some_and(named) && local == interface.is_some())
            .then_some(Server { ip, interface })
    }
}

impl Server {
    /// Where it is asked; `index`: the number of an interface.
    pub fn socket(&self, index: impl Fn(&str) -> Option<u32>) -> Option<std::net::SocketAddr> {
        use std::net::{SocketAddr, SocketAddrV6};
        match (self.ip, &self.interface) {
            (IpAddr::V6(a), Some(i)) => Some(SocketAddrV6::new(a, 53, 0, index(i)?).into()),
            (ip, _) => (!ip.is_loopback()).then(|| SocketAddr::new(ip, 53)),
        }
    }

    /// The device's own name service ([`crate::names`]).
    pub fn own() -> Server {
        Server {
            ip: crate::names::SERVICE.ip(),
            interface: None,
        }
    }
}

fn link_local(a: &Ipv6Addr) -> bool {
    a.segments()[0] & 0xffc0 == 0xfe80
}

impl std::fmt::Display for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.ip)?;
        match &self.interface {
            Some(i) => write!(f, "%{i}"),
            None => Ok(()),
        }
    }
}

/// The servers to write: `first` (the VPN), then `then` (DHCP), without
/// repeats, only valid addresses, at most [`MAX_SERVERS`]. An IPv4 one is among them when there
/// is one: with IPv6 alone in the file a network whose IPv6 leads nowhere would have no names.
pub fn servers(first: &[String], then: &[String]) -> Vec<Server> {
    let mut all: Vec<Server> = Vec::new();
    for s in first.iter().chain(then).filter_map(|s| Server::parse(s)) {
        if !all.contains(&s) {
            all.push(s);
        }
    }
    let fourth = all.iter().skip(MAX_SERVERS).position(|s| s.ip.is_ipv4());
    if let (false, Some(i)) = (all.iter().take(MAX_SERVERS).any(|s| s.ip.is_ipv4()), fourth) {
        all.swap(MAX_SERVERS - 1, MAX_SERVERS + i);
    }
    all.truncate(MAX_SERVERS);
    all
}

/// The file's text.
pub fn render(servers: &[Server]) -> String {
    let mut text = String::from("# written by ultar-netd\n");
    for s in servers {
        text.push_str("nameserver ");
        text.push_str(&s.to_string());
        text.push('\n');
    }
    text
}

/// Writes `path` atomically (temporary file, fsync, rename, directory fsync).
pub fn write(path: &Path, servers: &[Server]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    let tmp = dir.join(".resolv.conf.tmp");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o644)
        .open(&tmp)?;
    // readable for every program whatever the service's umask (077): the resolver of each
    // program reads it (G1 14.12.2026: 0600, no name resolution outside netd)
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o644))?;
    }
    f.write_all(render(servers).as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    std::fs::File::open(dir)?.sync_all()
}

/// A DNS question for the A record of `name` (recursion desired) with id `id`.
pub fn query(name: &str, id: u16) -> Option<Vec<u8>> {
    names::query(name, id, names::A)
}

/// The first A record of an answer to question `id` (`None`: no answer, an error, no A).
pub fn first_a(reply: &[u8], id: u16) -> Option<std::net::Ipv4Addr> {
    let four = |a: IpAddr| match a {
        IpAddr::V4(a) => Some(a),
        IpAddr::V6(_) => None,
    };
    names::answers(reply, id, names::A)
        .into_iter()
        .find_map(four)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_and_its_answer() {
        let q = query("ultar.code-craft.tech", 0x1234).unwrap();
        assert_eq!(&q[..4], &[0x12, 0x34, 1, 0]);
        assert_eq!(q[12], 5);
        assert_eq!(&q[13..18], b"ultar");
        assert!(query("bad..name", 1).is_none());
        // the answer: header, the question again, a CNAME, then the A record (compressed names)
        let mut r = q.clone();
        r[2] = 0x81;
        r[3] = 0x80;
        r[7] = 2;
        r.extend_from_slice(&[0xc0, 12, 0, 5, 0, 1, 0, 0, 0, 60, 0, 2, 0xc0, 12]);
        r.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 203, 0, 113, 7]);
        assert_eq!(
            first_a(&r, 0x1234),
            Some(std::net::Ipv4Addr::new(203, 0, 113, 7))
        );
        assert_eq!(first_a(&r, 0x9999), None, "another question's answer");
        let mut nx = r.clone();
        nx[3] = 0x83;
        assert_eq!(first_a(&nx, 0x1234), None, "NXDOMAIN");
        assert_eq!(first_a(&r[..r.len() - 2], 0x1234), None, "cut short");
    }

    #[test]
    fn vpn_first_no_repeats_at_most_three() {
        let list = servers(
            &["10.8.0.1".into(), "bad".into()],
            &[
                "192.168.1.1".into(),
                "10.8.0.1".into(),
                "1.1.1.1".into(),
                "9.9.9.9".into(),
            ],
        );
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].to_string(), "10.8.0.1");
        let text = render(&list);
        assert!(text.contains("nameserver 192.168.1.1\n"));
        let dir = std::env::temp_dir().join(format!("netd-dns-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("resolv.conf");
        write(&path, &list).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        // readable by every program, whatever the umask of the service
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644);
        assert!(write(Path::new("/"), &list).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ipv6_servers_and_the_interface_of_a_local_one() {
        let text = |list: &[&str]| -> Vec<String> {
            let list: Vec<String> = list.iter().map(|s| (*s).to_owned()).collect();
            servers(&[], &list).iter().map(Server::to_string).collect()
        };
        assert_eq!(
            text(&["192.168.1.1", "2001:db8::53", "fe80::1%eth0"]),
            ["192.168.1.1", "2001:db8::53", "fe80::1%eth0"]
        );
        for bad in [
            "fe80::1",
            "fe80::1%",
            "fe80::1%eth0\nnameserver 6.6.6.6",
            "2001:db8::53%eth0",
            "9.9.9.9%eth0",
            "x",
        ] {
            assert!(text(&[bad]).is_empty(), "{bad}");
        }
        // never without an IPv4 server when there is one
        let many = [
            "2001:db8::1",
            "2001:db8::2",
            "2001:db8::3",
            "::4",
            "10.0.0.1",
        ];
        assert_eq!(text(&many), ["2001:db8::1", "2001:db8::2", "10.0.0.1"]);
    }
}
