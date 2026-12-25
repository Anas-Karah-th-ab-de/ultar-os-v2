//! IPv6 (OFFEN-PLAN 3.18): switched by the setting `network.ipv6`, off by default. The kernel does
//! the rest – addresses from the router or a DHCPv6 server, the same firewall as for IPv4
//! (`docs/archiv/integration/ipv6.md`). This service passes the switch on (a line of the kernel's
//! firewall), sets fixed addresses again after a start, writes the name servers to `resolv.conf`
//! and says on the bus what there is (`net.ipv6`).

use serde::{Deserialize, Serialize};
use std::net::Ipv6Addr;
use std::path::{Path, PathBuf};
use ultar_bus::messages::net::{Ipv6Address, Ipv6Config, Ipv6Link, Ipv6Origin, Ipv6State};
use ultar_bus::messages::settings::SettingValue;
use ultar_hal_linux::net::Interface;
use ultar_hal_linux::net_ipv6::{self, Ipv6Request};

/// Setting: the device speaks IPv6.
pub const KEY: &str = "network.ipv6";
/// Most name servers beside a fixed address.
const MAX_DNS: usize = 4;

/// The IPv6 side of the service.
#[derive(Debug)]
pub struct Ipv6Side {
    /// The kernel's firewall: `ipv6 an|aus` is one of its lines.
    firewall: PathBuf,
    /// The setting (`None`: the settings service has not said yet, the kernel stays as it is).
    wanted: Option<bool>,
    last: Option<Ipv6State>,
}

/// Fixed addresses wanted per interface (kept below the service's directory).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Fixed {
    /// Interface name and its configuration (only `Static` entries are kept).
    pub entries: Vec<(String, Ipv6Config)>,
}

impl Fixed {
    /// Notes the wish for `name`; an automatic one is no entry.
    pub fn note(&mut self, name: &str, c: &Ipv6Config) {
        self.entries.retain(|(n, _)| n != name);
        if *c != Ipv6Config::Auto {
            self.entries.push((name.to_owned(), c.clone()));
        }
    }
}

/// The kernel request for a configuration (`None`: not valid).
pub fn request(c: &Ipv6Config) -> Option<Ipv6Request> {
    let Ipv6Config::Static {
        address,
        gateway,
        dns,
    } = c
    else {
        return Some(Ipv6Request::Auto);
    };
    let unicast = |a: &Ipv6Addr| {
        !a.is_unspecified() && !a.is_loopback() && !a.is_multicast() && a.to_ipv4_mapped().is_none()
    };
    let (ip, prefix) = address.split_once('/')?;
    let address: Ipv6Addr = ip.parse().ok().filter(unicast)?;
    if address.segments()[0] & 0xffc0 == 0xfe80 {
        return None; // the device has one of those by itself
    }
    let gateway = match gateway {
        Some(g) => Some(g.parse().ok().filter(unicast).filter(|g| *g != address)?),
        None => None,
    };
    let dns: Vec<Ipv6Addr> = dns
        .iter()
        .map(|d| d.parse().ok().filter(unicast))
        .collect::<Option<_>>()?;
    Some(Ipv6Request::Static {
        address,
        prefix: prefix.parse().ok().filter(|p| (1..=128).contains(p))?,
        gateway,
        dns: Some(dns).filter(|d| d.len() <= MAX_DNS)?,
    })
}

/// One interface as the bus shows it (`None`: it speaks no IPv6 now).
pub fn link(i: &Interface) -> Option<Ipv6Link> {
    let s = i.ipv6.as_ref().filter(|s| s.on)?;
    let origin = |a: &net_ipv6::Ipv6Address| match a.origin.as_str() {
        _ if a.link_local() => Ipv6Origin::LinkLocal,
        "dhcp" => Ipv6Origin::Dhcp,
        "static" => Ipv6Origin::Static,
        _ => Ipv6Origin::Auto,
    };
    let mut addresses: Vec<Ipv6Address> = s
        .addresses
        .iter()
        .filter(|a| a.usable() || a.state == "duplicate")
        .map(|a| Ipv6Address {
            address: a.address.clone(),
            origin: origin(a),
            duplicate: a.state == "duplicate",
        })
        .collect();
    addresses.sort_by_key(|a| a.origin == Ipv6Origin::LinkLocal);
    Some(Ipv6Link {
        interface: i.name.clone(),
        fixed: s.fixed,
        addresses,
        gateway: s.gateway.clone(),
        dns: dns(i),
    })
}

/// The addresses in use, for [`ultar_bus::messages::net::NetLink::ipv6`].
pub fn in_use(i: &Interface) -> Vec<String> {
    let link = link(i).unwrap_or_default();
    let used = link.addresses.into_iter().filter(|a| !a.duplicate);
    used.map(|a| a.address).collect()
}

/// The name servers of interface `i`; one that is only valid on its link carries its name, as the
/// resolvers read it (`fe80::1%eth0`).
pub fn dns(i: &Interface) -> Vec<String> {
    let s = i.ipv6.as_ref().filter(|s| s.on);
    let servers = s.map(|s| s.dns.as_slice()).unwrap_or_default();
    servers
        .iter()
        .filter_map(|d| d.parse::<Ipv6Addr>().ok())
        .map(|d| match d.segments()[0] & 0xffc0 {
            0xfe80 => format!("{d}%{}", i.name),
            _ => d.to_string(),
        })
        .collect()
}

impl Ipv6Side {
    /// The switch of the kernel below `root`.
    pub fn new(root: &Path) -> Ipv6Side {
        Ipv6Side {
            firewall: root.join(crate::firewall::FILE),
            wanted: None,
            last: None,
        }
    }

    /// The setting changed, or was read at the start.
    pub fn on_setting(&mut self, key: &str, value: &SettingValue) {
        if let (KEY, SettingValue::Flag(on)) = (key, value) {
            self.wanted = Some(*on);
        }
    }

    /// Whether the settings service has said what is wanted.
    pub fn known(&self) -> bool {
        self.wanted.is_some()
    }

    /// Whether the kernel speaks IPv6 (`None`: a kernel without this switch).
    fn kernel(&self) -> Option<bool> {
        let rules = std::fs::read_to_string(&self.firewall).ok()?;
        rules
            .starts_with("standard:")
            .then(|| rules.lines().any(|l| l.trim() == "ipv6 an"))
    }

    /// The kernel follows the setting, also after it was changed elsewhere. `Err`: it refused.
    pub fn apply(&self) -> std::io::Result<()> {
        match (self.wanted, self.kernel()) {
            (Some(on), Some(is)) if on != is => {
                std::fs::write(&self.firewall, if on { "ipv6 an" } else { "ipv6 aus" })
            }
            _ => Ok(()),
        }
    }

    /// The state when it changed since the last report.
    pub fn changed(&mut self, list: &[Interface]) -> Option<Ipv6State> {
        let kernel = self.kernel();
        let now = Ipv6State {
            possible: kernel.is_some(),
            on: kernel == Some(true),
            links: list.iter().filter_map(link).collect(),
        };
        (self.last.as_ref() != Some(&now)).then(|| {
            self.last = Some(now.clone());
            now
        })
    }
}

#[cfg(test)]
#[path = "ipv6_tests.rs"]
mod tests;
