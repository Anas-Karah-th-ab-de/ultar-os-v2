//! Which addresses the guests get: a small network of its own that is none of those this device is
//! in.

use std::net::Ipv4Addr;

/// Length of its prefix.
pub const PREFIX: u8 = 24;

/// `10.0.2.15/24`.
pub fn parse(text: &str) -> Option<(Ipv4Addr, u8)> {
    let (address, prefix) = text.split_once('/')?;
    Some((
        address.parse().ok()?,
        prefix.parse().ok().filter(|p| *p <= 32)?,
    ))
}

/// Whether two networks have an address in common.
pub fn clash(a: (Ipv4Addr, u8), b: (Ipv4Addr, u8)) -> bool {
    let shift = 32 - u32::from(a.1.min(b.1));
    let part = |ip: Ipv4Addr| u32::from(ip).checked_shr(shift).unwrap_or(0);
    part(a.0) == part(b.0)
}

/// This device's address among the guests: `before` (devices that come again find what they know)
/// unless one of the networks `taken` has it now, else the first that is free.
pub fn choose(before: Option<Ipv4Addr>, taken: &[(Ipv4Addr, u8)]) -> Option<Ipv4Addr> {
    let free = |a: &Ipv4Addr| !taken.iter().any(|t| clash(*t, (*a, PREFIX)));
    let tens = (0..=255).map(|n| Ipv4Addr::new(10, 42, n, 1));
    let others = (0..=255).map(|n| Ipv4Addr::new(172, 22, n, 1));
    let homes = (0..=255).map(|n| Ipv4Addr::new(192, 168, n, 1));
    before
        .into_iter()
        .chain(tens)
        .chain(others)
        .chain(homes)
        .find(free)
}

/// Whether `a` is one [`choose`] could have given out.
pub fn ours(a: Ipv4Addr) -> bool {
    matches!(
        a.octets(),
        [10, 42, _, 1] | [172, 22, _, 1] | [192, 168, _, 1]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> (Ipv4Addr, u8) {
        parse(text).unwrap()
    }

    #[test]
    fn the_guests_get_a_network_nobody_around_has() {
        let ip = |s: &str| Some(s.parse().unwrap());
        assert_eq!(choose(None, &[at("192.168.1.5/24")]), ip("10.42.0.1"));
        assert_eq!(choose(None, &[at("10.42.0.9/24")]), ip("10.42.1.1"));
        // a company with all of 10.0.0.0/8, and one with 172.16.0.0/12 besides
        assert_eq!(choose(None, &[at("10.1.2.3/8")]), ip("172.22.0.1"));
        let both = [at("10.1.2.3/8"), at("172.20.0.4/12")];
        assert_eq!(choose(None, &both), ip("192.168.0.1"));
        assert_eq!(choose(None, &[at("1.2.3.4/0")]), None);
        // the one from before, as long as it is free
        let before = ip("10.42.7.1");
        assert_eq!(choose(before, &[at("192.168.1.5/24")]), before);
        assert_eq!(choose(before, &[at("10.42.7.20/28")]), ip("10.42.0.1"));
        assert!(ours(Ipv4Addr::new(10, 42, 3, 1)) && !ours(Ipv4Addr::new(10, 0, 2, 15)));
    }

    #[test]
    fn networks_of_different_size_clash_where_they_overlap() {
        assert!(clash(at("10.42.0.1/24"), at("10.42.0.200/25")));
        assert!(!clash(at("10.42.0.1/25"), at("10.42.0.200/25")));
        assert!(clash(at("10.42.0.1/24"), at("0.0.0.0/0")));
        assert!(clash(at("10.42.0.1/32"), at("10.42.0.1/32")));
        for bad in ["10.0.0.1", "10.0.0.1/33", "x/24", "10.0.0.1/"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
