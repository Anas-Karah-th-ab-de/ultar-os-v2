//! Which addresses a page may reach: `http` and `https` to the internet, never this device or
//! the local network (a page could otherwise talk to the system's own services, the router or
//! other devices: "nothing from the internet reaches the system"). Checked for every address
//! and every redirect.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Why an address is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// Not `http` or `https` (`file:`, `ftp:`, `javascript:` …).
    Scheme,
    /// This device or the local network.
    Local,
    /// Not a valid address.
    Invalid,
}

/// Checks `url` before it is fetched.
pub fn check(url: &str) -> Result<(), Blocked> {
    let lower = url.trim().to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .ok_or(Blocked::Scheme)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // user:pass@ in an address hides where it goes
    if authority.contains('@') || authority.is_empty() {
        return Err(Blocked::Invalid);
    }
    let host = host_of(authority).ok_or(Blocked::Invalid)?;
    if local_name(host) {
        return Err(Blocked::Local);
    }
    match parse_ip(host) {
        Some(ip) if local_ip(ip) => Err(Blocked::Local),
        _ => Ok(()),
    }
}

/// The host of `host[:port]` or `[v6][:port]`.
fn host_of(authority: &str) -> Option<&str> {
    if let Some(v6) = authority.strip_prefix('[') {
        return v6.split(']').next().filter(|h| !h.is_empty());
    }
    let host = authority.rsplit_once(':').map_or(authority, |(h, port)| {
        if port.chars().all(|c| c.is_ascii_digit()) {
            h
        } else {
            authority
        }
    });
    (!host.is_empty()).then_some(host.trim_end_matches('.'))
}

fn local_name(host: &str) -> bool {
    host == "localhost"
        || [
            ".localhost",
            ".local",
            ".lan",
            ".home",
            ".internal",
            ".arpa",
        ]
        .iter()
        .any(|s| host.ends_with(s))
        || !host.contains('.') && parse_ip(host).is_none()
}

/// IPv4 also in the forms browsers accept (`2130706433`, `0x7f.1`, `127.1`).
fn parse_ip(host: &str) -> Option<IpAddr> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Some(ip);
    }
    let parts: Vec<&str> = host.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let nums: Option<Vec<u64>> = parts.iter().map(|p| number(p)).collect();
    let nums = nums?;
    let (last, front) = nums.split_last()?;
    if front.iter().any(|n| *n > 255) {
        return None;
    }
    let mut value: u64 = 0;
    for n in front {
        value = (value << 8) | n;
    }
    let shift = 8 * (4 - nums.len() as u64 + 1);
    let full = (value << shift) | last;
    u32::try_from(full)
        .ok()
        .map(|v| IpAddr::V4(Ipv4Addr::from(v)))
}

fn number(p: &str) -> Option<u64> {
    if let Some(hex) = p.strip_prefix("0x") {
        u64::from_str_radix(hex, 16).ok()
    } else if p.len() > 1 && p.starts_with('0') {
        u64::from_str_radix(&p[1..], 8).ok()
    } else {
        p.parse().ok()
    }
}

/// An address of this device or the local network (never reached by a page). A public IPv6
/// address does not say it: the devices at home have those, too, and only the network knows
/// them ([`super::gate::home::Net::is_near`]).
pub fn local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => local_v4(v4),
        IpAddr::V6(v6) => {
            let seg = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg & 0xfe00) == 0xfc00 // unique local
                || (seg & 0xffc0) == 0xfe80 // link local
                || (seg & 0xffc0) == 0xfec0 // site local, as unique local was called before
                || carried_v4(v6).is_some_and(local_v4)
        }
    }
}

/// The IPv4 address an IPv6 address stands for: mapped (`::ffff:a.b.c.d`), in its first form
/// (`::a.b.c.d`), behind a translator (`64:ff9b::a.b.c.d`) or in a tunnel (`2002:a.b.c.d::`).
fn carried_v4(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    let [a, b, c, d, e, f, g, h] = v6.segments();
    let (high, low) = match [a, b, c, d, e, f] {
        [0, 0, 0, 0, 0, 0 | 0xffff] | [0x64, 0xff9b, 0, 0, 0, 0] => (g, h),
        [0x2002, high, low, ..] => (high, low),
        _ => return None,
    };
    Some(((u32::from(high) << 16) | u32::from(low)).into())
}

/// Whether `ip` is a public IPv6 address. Whether it belongs to a device at home, only the
/// network knows.
pub fn public_v6(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(_) => false,
        IpAddr::V6(v6) => (v6.segments()[0] & 0xe000) == 0x2000 && !local_ip(ip),
    }
}

/// Where the devices of a home or an office are (a router, a printer, a store of files): private
/// networks, link-local without the address clouds answer on, unique local IPv6. The person can
/// let the browser open one of them ([`super::gate::home`]); nothing else that is
/// [`local_ip`] can ever be opened.
pub fn home_ip(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let metadata = v4 == Ipv4Addr::new(169, 254, 169, 254);
            v4.is_private() || (v4.is_link_local() && !metadata)
        }
        IpAddr::V6(v6) => (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

/// Whether `url` can lead to a device of the home network: it names the address of one, or it
/// has a name or a public IPv6 address – where that leads is found out when the person wants it
/// opened. This device itself is none of them.
pub fn may_be_home(url: &str) -> bool {
    match place_of(url) {
        Some(Place::Address(ip)) => home_ip(ip) || public_v6(ip),
        Some(Place::Name(name)) => name != "localhost" && !name.ends_with(".localhost"),
        None => false,
    }
}

/// Whether `url` names this device itself.
pub fn is_here(url: &str) -> bool {
    match place_of(url) {
        Some(Place::Address(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Some(Place::Name(name)) => name == "localhost" || name.ends_with(".localhost"),
        None => false,
    }
}

/// Whose address or name stands in a web address, in one spelling (`3232235521`, `192.168.1`
/// and `[::ffff:192.168.0.1]` are the same device).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// An address.
    Address(IpAddr),
    /// A name, in small letters.
    Name(String),
}

/// The place `url` names (`None`: it is no `http(s)` address).
pub fn place_of(url: &str) -> Option<Place> {
    let host = crate::url::host_of(url)?;
    let host = host.trim_matches(['[', ']']).trim_end_matches('.');
    Some(match parse_ip(host) {
        Some(ip) => Place::Address(ip.to_canonical()),
        None => Place::Name(host.to_owned()),
    })
}

fn local_v4(v4: Ipv4Addr) -> bool {
    let [a, b, ..] = v4.octets();
    v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_broadcast()
        || v4.is_multicast()
        || a == 0
        || (a == 100 && (64..128).contains(&b)) // shared address space (carrier NAT)
        || (a == 198 && (18..20).contains(&b)) // benchmarking
        || a >= 240
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_internet_is_allowed() {
        for ok in [
            "https://ar.wikipedia.org/wiki/سوريا",
            "http://example.com:8080/x",
            "https://8.8.8.8/",
            "https://[2606:4700::1111]/",
            "https://[64:ff9b::8.8.8.8]/",
            "https://[2002:808:808::1]/",
        ] {
            assert_eq!(check(ok), Ok(()), "{ok}");
        }
    }

    #[test]
    fn this_device_and_the_local_network_are_not() {
        for local in [
            "http://localhost/",
            "http://127.0.0.1:8080/",
            "http://2130706433/",
            "http://0x7f.1/",
            "http://127.1/",
            "http://0177.0.0.1/",
            "http://192.168.100.18/",
            "http://10.0.0.1/",
            "http://172.16.5.5/",
            "http://169.254.169.254/latest/meta-data",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[fe80::1]/",
            "http://[fd12:3456::1]/",
            "http://[fec0::1]/",
            // an address of the home network in the clothes of a public one
            "http://[::192.168.0.1]/",
            "http://[64:ff9b::192.168.0.1]/",
            "http://[64:ff9b::7f00:1]/",
            "http://[2002:c0a8:1::1]/",
            "http://router.local/",
            "http://printer/",
            "http://0.0.0.0/",
        ] {
            assert_eq!(check(local), Err(Blocked::Local), "{local}");
        }
        assert_eq!(check("file:///etc/passwd"), Err(Blocked::Scheme));
        assert_eq!(check("javascript:alert(1)"), Err(Blocked::Scheme));
        assert_eq!(
            check("https://user@evil.com@127.0.0.1/"),
            Err(Blocked::Invalid)
        );
    }

    #[test]
    fn a_device_of_the_home_network_is_not_this_device_and_not_the_internet() {
        let home = |ip: &str| home_ip(ip.parse().unwrap());
        for yes in [
            "10.0.0.1",
            "172.16.5.5",
            "192.168.178.1",
            "169.254.3.4",
            "fd00::1",
            "::ffff:192.168.0.1",
        ] {
            assert!(home(yes) && local_ip(yes.parse().unwrap()), "{yes}");
        }
        for no in [
            "127.0.0.1",
            "0.0.0.0",
            "169.254.169.254",
            "100.64.0.1",
            "224.0.0.251",
            "255.255.255.255",
            "172.32.0.1",
            "8.8.8.8",
            "::1",
            "fe80::1",
            "ff02::fb",
            "::ffff:127.0.0.1",
            "2606:4700::1111",
        ] {
            assert!(!home(no), "{no}");
        }
        for (url, may) in [
            ("http://192.168.0.1/", true),
            ("http://[fd00::1]:8080/x", true),
            ("https://fritz.box/", true),
            ("http://drucker/", true),
            ("http://127.0.0.1:8096/", false),
            ("http://127.1/", false),
            ("http://localhost:631/", false),
            ("http://a.localhost./", false),
            ("http://[::1]/", false),
            ("http://8.8.8.8/", false),
            // (the network has to say it)
            ("http://[2001:db8:77::1]/", true),
            ("http://[2002:7f00:1::1]/", false),
            ("http://[ff02::fb]/", false),
            ("file:///etc/passwd", false),
        ] {
            assert_eq!(may_be_home(url), may, "{url}");
        }
        for here in ["http://127.1/", "http://[::1]/", "http://a.localhost./"] {
            assert!(is_here(here), "{here}");
        }
        assert!(!is_here("http://192.168.0.1/") && !is_here("http://100.64.0.1/"));
        let router = Place::Address(Ipv4Addr::new(192, 168, 0, 1).into());
        for same in ["http://3232235521/", "https://[::ffff:c0a8:1]/x"] {
            assert_eq!(place_of(same).as_ref(), Some(&router), "{same}");
        }
    }
}
