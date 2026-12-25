//! What a person approves: named targets with their addresses and ports, a pace, a number of
//! requests, a time. A [`Draft`] is only a wish; [`Draft::check`] turns it into a [`Grant`] when
//! it stays inside the bounds below. The caller shows [`Grant::lines`] to the person and opens the
//! gate only after the yes.

use crate::place::{never, plain_addr, plain_host};
use std::net::IpAddr;
use std::ops::RangeInclusive;

/// Most targets of one grant.
pub const MAX_TARGETS: usize = 8;
/// Most address ranges and port ranges of one target.
pub const MAX_RANGES: usize = 8;
/// Largest address range: 256 addresses (one small network), IPv4 and IPv6.
pub const MAX_HOST_BITS: u8 = 8;
/// Fastest pace, requests a second.
pub const MAX_RATE: u32 = 50;
/// Most requests of one grant.
pub const MAX_REQUESTS: u32 = 100_000;
/// Longest grant, minutes.
pub const MAX_MINUTES: u32 = 480;

/// A range of addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Net {
    addr: IpAddr,
    prefix: u8,
}

fn bits(addr: IpAddr) -> (u128, u8) {
    match addr {
        IpAddr::V4(a) => (u128::from(u32::from(a)), 32),
        IpAddr::V6(a) => (u128::from(a), 128),
    }
}

impl Net {
    /// `10.0.0.7`, `10.0.0.0/24`, `fd00::/120`: at most 256 addresses, the start of the range
    /// written out, and nothing of [`never`].
    pub fn parse(text: &str) -> Option<Self> {
        let (addr, prefix) = match text.split_once('/') {
            Some((addr, prefix)) => (addr, Some(prefix)),
            None => (text, None),
        };
        let addr = plain_addr(addr.parse().ok()?);
        let (value, width) = bits(addr);
        let prefix = match prefix {
            Some(p) if p.bytes().all(|b| b.is_ascii_digit()) => p.parse::<u8>().ok()?,
            Some(_) => return None,
            None => width,
        };
        if prefix > width || width - prefix > MAX_HOST_BITS {
            return None;
        }
        let host = value & ((1u128 << (width - prefix)) - 1);
        (host == 0 && !never(addr)).then_some(Self { addr, prefix })
    }

    /// Whether `addr` lies in the range.
    pub fn holds(&self, addr: IpAddr) -> bool {
        let ((own, width), (other, other_width)) = (bits(self.addr), bits(plain_addr(addr)));
        width == other_width && own >> (width - self.prefix) == other >> (width - self.prefix)
    }
}

impl std::fmt::Display for Net {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.prefix == bits(self.addr).1 {
            return write!(f, "{}", self.addr);
        }
        write!(f, "{}/{}", self.addr, self.prefix)
    }
}

/// One application to test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Its exact host name or address – no pattern, no "and everything below".
    pub host: String,
    /// The addresses it may lead to.
    pub nets: Vec<Net>,
    /// The ports.
    pub ports: Vec<RangeInclusive<u16>>,
}

/// What someone would like to be allowed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Draft {
    /// The applications.
    pub targets: Vec<Target>,
    /// Requests a second.
    pub rate: u32,
    /// Requests in all.
    pub requests: u32,
    /// How long, in minutes.
    pub minutes: u32,
}

/// Why a draft is no grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bad {
    /// No target, or too many.
    Targets,
    /// This host is no plain name or address, or named twice.
    Host(String),
    /// This target has no address range, too many, or its own address is not in them.
    Addresses(String),
    /// This target has no port, too many ranges, an empty one, or port 0.
    Ports(String),
    /// Pace, number or time is zero or above the bound.
    Limits,
}

/// A checked approval. It can only come from [`Draft::check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant(Draft);

impl Draft {
    /// The grant, when everything is named and inside the bounds.
    pub fn check(mut self) -> Result<Grant, Bad> {
        if self.targets.is_empty() || self.targets.len() > MAX_TARGETS {
            return Err(Bad::Targets);
        }
        let within = |n: u32, max: u32| (1..=max).contains(&n);
        if !within(self.rate, MAX_RATE)
            || !within(self.requests, MAX_REQUESTS)
            || !within(self.minutes, MAX_MINUTES)
        {
            return Err(Bad::Limits);
        }
        let mut seen = Vec::new();
        for target in &mut self.targets {
            let host = plain_host(&target.host).filter(|h| !seen.contains(h));
            target.host = host.ok_or_else(|| Bad::Host(target.host.clone()))?;
            seen.push(target.host.clone());
            let own = target.host.parse::<IpAddr>().ok();
            let covered = own.is_none_or(|a| target.nets.iter().any(|n| n.holds(a)));
            if target.nets.is_empty() || target.nets.len() > MAX_RANGES || !covered {
                return Err(Bad::Addresses(target.host.clone()));
            }
            let ports = &target.ports;
            let wrong = |p: &RangeInclusive<u16>| p.is_empty() || *p.start() == 0;
            if ports.is_empty() || ports.len() > MAX_RANGES || ports.iter().any(wrong) {
                return Err(Bad::Ports(target.host.clone()));
            }
        }
        Ok(Grant(self))
    }
}

impl Grant {
    /// What was approved.
    pub fn draft(&self) -> &Draft {
        &self.0
    }

    /// One line a target, for the question to the person: host, addresses, ports.
    pub fn lines(&self) -> Vec<String> {
        let port = |p: &RangeInclusive<u16>| match (p.start(), p.end()) {
            (a, b) if a == b => a.to_string(),
            (a, b) => format!("{a}-{b}"),
        };
        let line = |t: &Target| {
            let nets: Vec<String> = t.nets.iter().map(Net::to_string).collect();
            let ports: Vec<String> = t.ports.iter().map(port).collect();
            format!("{} ({}) :{}", t.host, nets.join(", "), ports.join(","))
        };
        self.0.targets.iter().map(line).collect()
    }

    /// The target with exactly this host.
    pub(crate) fn target(&self, host: &str) -> Option<&Target> {
        self.0.targets.iter().find(|t| t.host == host)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(host: &str, nets: &[&str], ports: &[RangeInclusive<u16>]) -> Draft {
        Draft {
            targets: vec![Target {
                host: host.into(),
                nets: nets.iter().map(|n| Net::parse(n).unwrap()).collect(),
                ports: ports.to_vec(),
            }],
            rate: 5,
            requests: 100,
            minutes: 30,
        }
    }

    #[test]
    fn ranges_are_small_and_start_where_they_say() {
        for good in [
            "10.0.0.7",
            "10.0.0.0/24",
            "127.0.0.1",
            "fd00::/120",
            "203.0.113.8/29",
        ] {
            assert_eq!(Net::parse(good).unwrap().to_string(), good);
        }
        for bad in [
            "10.0.0.0/8",
            "0.0.0.0/0",
            "::/0",
            "10.0.0.7/24",
            "10.0.0.0/33",
            "10.0.0.0/+24",
            "169.254.169.254",
            "fe80::1",
            "224.0.0.1",
            "255.255.255.255",
            "0.0.0.0",
            "fd00::/64",
            "example.org",
        ] {
            assert!(Net::parse(bad).is_none(), "{bad}");
        }
        let net = Net::parse("10.0.0.0/24").unwrap();
        assert!(net.holds("10.0.0.255".parse().unwrap()));
        assert!(net.holds("::ffff:10.0.0.9".parse().unwrap()));
        assert!(!net.holds("10.0.1.0".parse().unwrap()));
        assert!(!net.holds("fd00::1".parse().unwrap()));
    }

    #[test]
    fn a_grant_names_everything_and_stays_in_bounds() {
        let good = draft(
            "Shop.Test",
            &["10.0.0.0/30", "::1"],
            &[80..=80, 8000..=8009],
        );
        let grant = good.clone().check().unwrap();
        assert_eq!(
            grant.lines(),
            ["shop.test (10.0.0.0/30, ::1) :80,8000-8009"]
        );
        let with = |change: fn(&mut Draft)| {
            let mut d = good.clone();
            change(&mut d);
            d.check().unwrap_err()
        };
        assert_eq!(with(|d| d.targets.clear()), Bad::Targets);
        assert_eq!(with(|d| d.rate = MAX_RATE + 1), Bad::Limits);
        assert_eq!(with(|d| d.requests = 0), Bad::Limits);
        assert_eq!(with(|d| d.minutes = MAX_MINUTES + 1), Bad::Limits);
        assert!(matches!(
            with(|d| d.targets[0].host = "*.test".into()),
            Bad::Host(_)
        ));
        assert!(matches!(
            with(|d| d.targets.push(d.targets[0].clone())),
            Bad::Host(_)
        ));
        assert!(matches!(
            with(|d| d.targets[0].nets.clear()),
            Bad::Addresses(_)
        ));
        assert!(matches!(
            with(|d| d.targets[0].host = "10.9.9.9".into()),
            Bad::Addresses(_)
        ));
        assert!(matches!(
            with(|d| d.targets[0].ports = vec![0..=80]),
            Bad::Ports(_)
        ));
    }
}
