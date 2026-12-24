//! A printer's address as the person types it, and whether it lies in the local network.
//!
//! Accepted: `192.168.1.20`, `192.168.1.20:631`, `drucker.fritz.box`, `[fd00::20]:631`,
//! `ipp://host[:port][/path]` (also `http://`), `ipps://…` (encrypted only, also `https://`,
//! there with port 443). Without a port 631, without a path `/ipp/print` (PWG 5100.14 §4.1). Names are resolved again before each connection, and every
//! address they give is checked: only private IPv4 networks (RFC 1918), IPv4 link-local
//! (without the cloud metadata address) and IPv6 unique local addresses count as local, so
//! the service cannot be used to reach the internet or – outside tests – this device.

use std::net::{IpAddr, SocketAddr, ToSocketAddrs};

/// The standard IPP port (also of IPPS, RFC 7472).
pub const IPP_PORT: u16 = 631;
/// The port of `https://`, where some printers answer IPPS.
pub const HTTPS_PORT: u16 = 443;
/// The path of IPP Everywhere printers.
pub const IPP_PATH: &str = "/ipp/print";
/// Longest host name.
const MAX_HOST: usize = 253;
/// Longest path.
const MAX_PATH: usize = 128;

/// Where a printer is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Host name or address literal (IPv6 without brackets).
    pub host: String,
    /// TCP port.
    pub port: u16,
    /// Path of the printer's IPP endpoint.
    pub path: String,
    /// Encrypted (`ipps://`).
    pub secure: bool,
}

impl Target {
    /// `host:port` as the HTTP `Host` header and the question show it.
    pub fn authority(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    /// `ipp://host:port/path`, encrypted `ipps://host:port/path`.
    pub fn uri(&self) -> String {
        let scheme = if self.secure { "ipps" } else { "ipp" };
        format!("{scheme}://{}{}", self.authority(), self.path)
    }

    /// The same printer, encrypted, at `port` and `path`.
    pub fn secured(&self, port: u16, path: &str) -> Target {
        Target {
            host: self.host.clone(),
            port,
            path: path.to_owned(),
            secure: true,
        }
    }

    /// The local addresses the host has now (resolved again each time); empty when none.
    pub fn resolve(&self, allow_loopback: bool) -> Vec<SocketAddr> {
        (self.host.as_str(), self.port)
            .to_socket_addrs()
            .map(|all| all.filter(|a| is_local(a.ip(), allow_loopback)).collect())
            .unwrap_or_default()
    }
}

fn host_ok(host: &str) -> bool {
    if host.parse::<IpAddr>().is_ok() {
        return true;
    }
    !host.is_empty()
        && host.len() <= MAX_HOST
        && !host.starts_with(['-', '.'])
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
}

fn path_ok(path: &str) -> bool {
    path.starts_with('/')
        && path.len() <= MAX_PATH
        && path
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'#' && b != b'?')
}

/// Schemes an address may start with: encrypted, and the port when it names none.
const SCHEMES: [(&str, bool, u16); 4] = [
    ("ipp://", false, IPP_PORT),
    ("http://", false, IPP_PORT),
    ("ipps://", true, IPP_PORT),
    ("https://", true, HTTPS_PORT),
];

/// Reads an address as the person typed it.
pub fn parse(input: &str) -> Option<Target> {
    let text = input.trim();
    let scheme = SCHEMES.iter().find_map(|(scheme, secure, port)| {
        let start = text.get(..scheme.len())?;
        let same = start.eq_ignore_ascii_case(scheme);
        same.then(|| (&text[scheme.len()..], *secure, *port))
    });
    let (rest, secure, standard) = scheme.unwrap_or((text, false, IPP_PORT));
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, IPP_PATH),
    };
    let path = if path == "/" { IPP_PATH } else { path };
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let (host, after) = inner.split_once(']')?;
        host.parse::<std::net::Ipv6Addr>().ok()?;
        (host, after.strip_prefix(':'))
    } else if authority.matches(':').count() > 1 {
        // an IPv6 address without brackets has no port
        authority.parse::<std::net::Ipv6Addr>().ok()?;
        (authority, None)
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    let port = match port {
        Some(p) => p.parse::<u16>().ok().filter(|p| *p != 0)?,
        None => standard,
    };
    (host_ok(host) && path_ok(path)).then(|| Target {
        host: host.to_ascii_lowercase(),
        port,
        path: path.to_owned(),
        secure,
    })
}

/// Whether `ip` lies in the local network (see the module documentation).
pub fn is_local(ip: IpAddr, allow_loopback: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, d] = v4.octets();
            let private = a == 10 || (a == 172 && (16..32).contains(&b)) || (a == 192 && b == 168);
            let link = a == 169 && b == 254 && !(c == 169 && d == 254);
            private || link || (allow_loopback && v4.is_loopback())
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_local(IpAddr::V4(v4), allow_loopback);
            }
            let unique_local = (v6.segments()[0] & 0xfe00) == 0xfc00;
            unique_local || (allow_loopback && v6.is_loopback())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(host: &str, port: u16, path: &str) -> Option<Target> {
        Some(Target {
            host: host.into(),
            port,
            path: path.into(),
            secure: false,
        })
    }

    #[test]
    fn typed_addresses_are_read_with_ipp_defaults() {
        assert_eq!(
            parse(" 192.168.1.20 "),
            target("192.168.1.20", 631, "/ipp/print")
        );
        assert_eq!(
            parse("192.168.1.20:8631"),
            target("192.168.1.20", 8631, "/ipp/print")
        );
        assert_eq!(
            parse("Drucker.fritz.box"),
            target("drucker.fritz.box", 631, "/ipp/print")
        );
        assert_eq!(
            parse("IPP://10.0.0.7/ipp/print/1"),
            target("10.0.0.7", 631, "/ipp/print/1")
        );
        assert_eq!(
            parse("http://10.0.0.7:80/"),
            target("10.0.0.7", 80, "/ipp/print")
        );
        assert_eq!(
            parse("[fd00::20]:632"),
            target("fd00::20", 632, "/ipp/print")
        );
        assert_eq!(parse("fd00::20"), target("fd00::20", 631, "/ipp/print"));
        assert_eq!(
            parse("[fd00::20]:632").unwrap().uri(),
            "ipp://[fd00::20]:632/ipp/print"
        );
        let secure = parse("IPPS://Drucker.fritz.box").unwrap();
        assert_eq!(secure.uri(), "ipps://drucker.fritz.box:631/ipp/print");
        assert!(secure.secure && parse(&secure.uri()) == Some(secure.clone()));
        let web = parse("https://10.0.0.7/ipp/print").unwrap();
        assert_eq!((web.port, web.secure), (443, true));
        assert_eq!(
            parse("10.0.0.7").unwrap().secured(443, "/ipp").uri(),
            "ipps://10.0.0.7:443/ipp"
        );
        for bad in [
            "",
            "ipp://",
            "ipps://",
            "a b",
            "host:0",
            "host:99999",
            "host:x",
            "-host",
            "ipp://host/a b",
            "host/x?y",
            "[nope]:631",
            "user@host",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_the_local_network_counts() {
        let local = |s: &str| is_local(s.parse().unwrap(), false);
        for yes in [
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.0.10",
            "169.254.3.4",
            "fd12::1",
        ] {
            assert!(local(yes), "{yes}");
        }
        for no in [
            "8.8.8.8",
            "172.32.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "0.0.0.0",
            "255.255.255.255",
            "224.0.0.251",
            "::1",
            "2001:db8::1",
            "fe80::1",
            "::ffff:8.8.8.8",
        ] {
            assert!(!local(no), "{no}");
        }
        assert!(local("::ffff:192.168.1.2"));
        assert!(is_local("127.0.0.1".parse().unwrap(), true), "tests only");
        let t = parse("127.0.0.1:9").unwrap();
        assert!(t.resolve(false).is_empty());
        assert_eq!(t.resolve(true).len(), 1);
        assert!(parse("8.8.8.8").unwrap().resolve(false).is_empty());
    }
}
