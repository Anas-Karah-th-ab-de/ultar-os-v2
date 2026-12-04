//! The form of a fixed IPv4 address (address, prefix length, router, two name servers): what
//! is wrong at which field, or the configuration for `net.try_ipv4`. The same rules as the
//! network service's: a unicast address, a prefix of 1–32, the router inside that network.

use std::net::Ipv4Addr;
use ultar_bus::messages::net::{Ipv4Config, NetLink};

/// A field of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ipv4Field {
    /// The address.
    Address,
    /// The prefix length.
    Prefix,
    /// The router (may stay empty: local network only).
    Router,
    /// The first name server (may stay empty).
    Dns1,
    /// The second name server (may stay empty).
    Dns2,
}

/// The fields in the order shown.
pub const IPV4_FIELDS: [Ipv4Field; 5] = [
    Ipv4Field::Address,
    Ipv4Field::Prefix,
    Ipv4Field::Router,
    Ipv4Field::Dns1,
    Ipv4Field::Dns2,
];

/// What is wrong at a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ipv4Problem {
    /// Required and empty.
    Missing,
    /// Not of the form `a.b.c.d` (or not 1–32 for the prefix).
    Malformed,
    /// No address of one device (0.0.0.0, broadcast, multicast, loopback, the network
    /// itself or its broadcast).
    NotUsable,
    /// The router is not inside the network of the address.
    OtherNetwork,
}

/// The typed texts, in the order of [`IPV4_FIELDS`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ipv4Form {
    /// The texts.
    pub texts: [String; 5],
}

impl Ipv4Form {
    /// The form filled from what an interface has now (empty where it has nothing).
    pub fn of(link: &NetLink) -> Ipv4Form {
        let (address, prefix) = match link.address.as_deref().and_then(|a| a.split_once('/')) {
            Some((a, p)) => (a.to_owned(), p.to_owned()),
            None => (String::new(), "24".to_owned()),
        };
        let dns = |i: usize| link.dns.get(i).cloned().unwrap_or_default();
        Ipv4Form {
            texts: [
                address,
                prefix,
                link.gateway.clone().unwrap_or_default(),
                dns(0),
                dns(1),
            ],
        }
    }

    fn text(&self, f: Ipv4Field) -> &str {
        let i = IPV4_FIELDS.iter().position(|x| *x == f).unwrap_or(0);
        self.texts[i].trim()
    }
}

fn usable(a: Ipv4Addr) -> bool {
    !(a.is_unspecified() || a.is_broadcast() || a.is_multicast() || a.is_loopback())
}

fn mask(prefix: u8) -> u32 {
    u32::MAX.checked_shl(32 - u32::from(prefix)).unwrap_or(0)
}

/// An optional address field: empty, or a usable address.
fn optional(text: &str) -> Result<Option<Ipv4Addr>, Ipv4Problem> {
    if text.is_empty() {
        return Ok(None);
    }
    let a: Ipv4Addr = text.parse().map_err(|_| Ipv4Problem::Malformed)?;
    usable(a).then_some(Some(a)).ok_or(Ipv4Problem::NotUsable)
}

/// The address and prefix, checked together (a host address of its network).
fn host(form: &Ipv4Form, problems: &mut Vec<(Ipv4Field, Ipv4Problem)>) -> Option<(Ipv4Addr, u8)> {
    let prefix = match form.text(Ipv4Field::Prefix).parse::<u8>() {
        Ok(p) if (1..=32).contains(&p) => Some(p),
        _ => {
            problems.push((Ipv4Field::Prefix, Ipv4Problem::Malformed));
            None
        }
    };
    let text = form.text(Ipv4Field::Address);
    let address = match (text.is_empty(), text.parse::<Ipv4Addr>()) {
        (true, _) => Err(Ipv4Problem::Missing),
        (false, Err(_)) => Err(Ipv4Problem::Malformed),
        (false, Ok(a)) if !usable(a) => Err(Ipv4Problem::NotUsable),
        (false, Ok(a)) => Ok(a),
    };
    let address = address
        .map_err(|p| problems.push((Ipv4Field::Address, p)))
        .ok()?;
    let p = prefix?;
    let bits = u32::from(address);
    let edge = p < 31 && (bits & !mask(p) == 0 || bits | mask(p) == u32::MAX);
    if edge {
        problems.push((Ipv4Field::Address, Ipv4Problem::NotUsable));
        return None;
    }
    Some((address, p))
}

/// The configuration of a filled form, or every field with what is wrong there.
pub fn static_config(form: &Ipv4Form) -> Result<Ipv4Config, Vec<(Ipv4Field, Ipv4Problem)>> {
    let mut problems = Vec::new();
    let host = host(form, &mut problems);
    let mut field = |f: Ipv4Field| {
        optional(form.text(f))
            .map_err(|p| problems.push((f, p)))
            .ok()
            .flatten()
    };
    let router = field(Ipv4Field::Router);
    let dns: Vec<Ipv4Addr> = [field(Ipv4Field::Dns1), field(Ipv4Field::Dns2)]
        .into_iter()
        .flatten()
        .collect();
    if let (Some((a, p)), Some(r)) = (host, router) {
        if u32::from(a) & mask(p) != u32::from(r) & mask(p) {
            problems.push((Ipv4Field::Router, Ipv4Problem::OtherNetwork));
        }
    }
    let Some((address, prefix)) = host.filter(|_| problems.is_empty()) else {
        return Err(problems);
    };
    Ok(Ipv4Config::Static {
        address: format!("{address}/{prefix}"),
        gateway: router.map(|r| r.to_string()),
        dns: dns.iter().map(ToString::to_string).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(texts: [&str; 5]) -> Ipv4Form {
        Ipv4Form {
            texts: texts.map(str::to_owned),
        }
    }

    #[test]
    fn a_good_form_is_the_configuration_of_the_service() {
        let ok = static_config(&form(["192.168.1.20", "24", "192.168.1.1", "9.9.9.9", ""]));
        assert_eq!(
            ok,
            Ok(Ipv4Config::Static {
                address: "192.168.1.20/24".into(),
                gateway: Some("192.168.1.1".into()),
                dns: vec!["9.9.9.9".into()],
            })
        );
        // no router, no name server: the local network only
        let local = static_config(&form(["10.0.0.5", " 8 ", "", "", ""]));
        assert!(matches!(
            local,
            Ok(Ipv4Config::Static { gateway: None, .. })
        ));
    }

    #[test]
    fn every_wrong_field_says_what_is_wrong() {
        use Ipv4Field::*;
        use Ipv4Problem::*;
        let e = static_config(&form(["", "33", "x", "224.0.0.1", "1.1.1.1"]));
        assert_eq!(
            e,
            Err(vec![
                (Prefix, Malformed),
                (Address, Missing),
                (Router, Malformed),
                (Dns1, NotUsable)
            ])
        );
        let e = static_config(&form(["192.168.1.0", "24", "", "", ""]));
        assert_eq!(e, Err(vec![(Address, NotUsable)]), "the network itself");
        let e = static_config(&form(["192.168.1.20", "24", "192.168.2.1", "", ""]));
        assert_eq!(e, Err(vec![(Router, OtherNetwork)]));
        let e = static_config(&form(["127.0.0.1", "8", "", "", ""]));
        assert_eq!(e, Err(vec![(Address, NotUsable)]));
    }

    #[test]
    fn the_form_starts_with_what_the_interface_has() {
        let link = NetLink {
            address: Some("10.0.2.15/24".into()),
            gateway: Some("10.0.2.2".into()),
            dns: vec!["10.0.2.3".into()],
            ..NetLink::default()
        };
        let f = Ipv4Form::of(&link);
        assert_eq!(
            f.texts,
            ["10.0.2.15", "24", "10.0.2.2", "10.0.2.3", ""].map(String::from)
        );
        assert_eq!(Ipv4Form::of(&NetLink::default()).texts[1], "24");
    }
}
