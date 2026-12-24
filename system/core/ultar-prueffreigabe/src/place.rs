//! Where a request goes: scheme, host and port of an `http`/`https` address, read strictly. What
//! two programs could read differently (a user part, a number that is an address, a backslash) is
//! refused instead of guessed.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Longest address looked at.
const MAX_URL: usize = 2048;

/// A host and a port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// Lower case, without the dot at the end; an IPv6 address without brackets.
    pub host: String,
    /// The port.
    pub port: u16,
    /// `https`.
    pub secure: bool,
}

/// `host` as this crate compares it; `None`: no host name and no address in its plain form.
pub fn plain_host(host: &str) -> Option<String> {
    let host = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    if host.parse::<IpAddr>().is_ok() {
        return Some(host);
    }
    let label = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    // "2130706433", "0x7f.1", "127.1": addresses in another form, which some programs accept
    let last = host.rsplit('.').next().unwrap_or_default();
    let number = last.bytes().all(|b| b.is_ascii_digit()) || last.starts_with("0x");
    (host.len() <= 253 && host.split('.').all(label) && !number).then_some(host)
}

/// An IPv4 address inside IPv6 (`::ffff:a.b.c.d`) is that IPv4 address.
pub fn plain_addr(addr: IpAddr) -> IpAddr {
    match addr {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(addr, IpAddr::V4),
        IpAddr::V4(_) => addr,
    }
}

/// Addresses that are never one application on one computer: nobody, everybody, and the
/// link-local range, where clouds answer with the keys of the machine (169.254.169.254).
pub fn never(addr: IpAddr) -> bool {
    match plain_addr(addr) {
        IpAddr::V4(a) => {
            a.octets()[0] == 0 || a.is_multicast() || a.is_link_local() || a == Ipv4Addr::BROADCAST
        }
        IpAddr::V6(a) => {
            let link_local = a.segments()[0] & 0xffc0 == 0xfe80;
            a == Ipv6Addr::UNSPECIFIED || a.is_multicast() || link_local
        }
    }
}

impl Place {
    /// Host and port of an absolute `http://` or `https://` address.
    pub fn of_url(url: &str) -> Option<Self> {
        let clean = |b: u8| b.is_ascii_graphic() && b != b'\\';
        if url.len() > MAX_URL || !url.bytes().all(clean) {
            return None;
        }
        let (scheme, rest) = url.split_once("://")?;
        let secure = match scheme.to_ascii_lowercase().as_str() {
            "https" => true,
            "http" => false,
            _ => return None,
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..end];
        if authority.contains('@') {
            return None;
        }
        let (host, port) = match authority.strip_prefix('[') {
            Some(v6) => {
                let (host, port) = v6.split_once(']')?;
                host.parse::<Ipv6Addr>().ok()?;
                (
                    host,
                    port.strip_prefix(':').or(port.is_empty().then_some("")),
                )
            }
            None => match authority.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (authority, Some("")),
            },
        };
        let port = match port? {
            "" => 443 * u16::from(secure) + 80 * u16::from(!secure),
            said if said.bytes().all(|b| b.is_ascii_digit()) => said.parse().ok()?,
            _ => return None,
        };
        Some(Self {
            host: plain_host(host)?,
            port: Some(port).filter(|p| *p != 0)?,
            secure,
        })
    }

    /// Where a redirect from here leads: an absolute address, `//host/…`, or another path of the
    /// same place.
    pub fn follow(&self, location: &str) -> Option<Self> {
        if location.starts_with("//") {
            let scheme = if self.secure { "https:" } else { "http:" };
            return Self::of_url(&format!("{scheme}{location}"));
        }
        let head = location.split(['/', '?', '#']).next().unwrap_or_default();
        if head.contains(':') {
            return Self::of_url(location);
        }
        let clean = |b: u8| b.is_ascii_graphic() && b != b'\\';
        (location.len() <= MAX_URL && location.bytes().all(clean)).then(|| self.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(host: &str, port: u16, secure: bool) -> Option<Place> {
        Some(Place {
            host: host.into(),
            port,
            secure,
        })
    }

    #[test]
    fn addresses_are_read_one_way_or_not_at_all() {
        for (url, want) in [
            (
                "https://Shop.Example./a?b",
                place("shop.example", 443, true),
            ),
            (
                "http://shop.example:8080",
                place("shop.example", 8080, false),
            ),
            ("http://[::1]:81/x", place("::1", 81, false)),
            ("HTTPS://10.0.0.7", place("10.0.0.7", 443, true)),
        ] {
            assert_eq!(Place::of_url(url), want, "{url}");
        }
        for bad in [
            "https://shop.example@evil.example/",
            "https://shop.example\\@evil.example/",
            "http://2130706433/",
            "http://0x7f.1/",
            "http://127.1/",
            "http://a:0/",
            "http://a:+80/",
            "http://a:99999/",
            "http://[::1]x/",
            "http://a b/",
            "ftp://a/",
            "file:///etc/passwd",
            "http:///x",
            "shop.example",
        ] {
            assert_eq!(Place::of_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_redirect_leads_to_a_place_of_its_own() {
        let from = Place::of_url("https://shop.example:8443/login").unwrap();
        assert_eq!(from.follow("/home?u=http://x"), Some(from.clone()));
        assert_eq!(from.follow("next"), Some(from.clone()));
        assert_eq!(
            from.follow("//evil.example/x"),
            place("evil.example", 443, true)
        );
        assert_eq!(
            from.follow("http://evil.example"),
            place("evil.example", 80, false)
        );
        assert_eq!(from.follow("javascript:alert(1)"), None);
        assert_eq!(from.follow("/\\evil.example"), None);
    }
}
