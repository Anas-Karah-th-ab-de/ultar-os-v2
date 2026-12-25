//! The IPv6 state of an interface as the Ultar kernel reports it (`ultar_ipv6` beside `ultar_ipv4`,
//! see [`crate::net`]): its addresses with where they are from, router and name servers; and what
//! is written there: `auto`, or `static <address>/<nn> [router|-] [dns[,dns…]]`. Whether the kernel
//! speaks IPv6 at all is a line of its firewall.

use std::net::Ipv6Addr;

/// One address.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Ipv6Address {
    /// Address with prefix (`2001:db8::5/64`).
    pub address: String,
    /// The kernel's word for its state (`preferred`, `deprecated`, `tentative`, `duplicate`).
    pub state: String,
    /// The kernel's word for where it is from (`auto`, `dhcp`, `static`).
    pub origin: String,
}

impl Ipv6Address {
    /// In use: neither still looked for in the network nor somebody else's.
    pub fn usable(&self) -> bool {
        matches!(self.state.as_str(), "preferred" | "deprecated")
    }

    /// Means something on its own link only (`fe80::/10`).
    pub fn link_local(&self) -> bool {
        let ip = self.address.split('/').next().unwrap_or_default();
        ip.parse::<Ipv6Addr>()
            .is_ok_and(|a| a.segments()[0] & 0xffc0 == 0xfe80)
    }
}

/// The IPv6 state of an interface.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Ipv6State {
    /// The interface speaks IPv6 (`state=on`): it is switched on and the link is up.
    pub on: bool,
    /// A fixed address (`mode=static`).
    pub fixed: bool,
    /// Its addresses.
    pub addresses: Vec<Ipv6Address>,
    /// The router in use.
    pub gateway: Option<String>,
    /// Name servers.
    pub dns: Vec<String>,
}

impl Ipv6State {
    /// Reads the `key=value` text of `ultar_ipv6`.
    pub fn parse(text: &str) -> Ipv6State {
        let mut s = Ipv6State::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let v = v.trim();
            match k.trim() {
                "state" => s.on = v == "on",
                "mode" => s.fixed = v == "static",
                "address" => {
                    let mut w = v.split_whitespace().map(str::to_owned);
                    let mut next = || w.next().unwrap_or_default();
                    s.addresses.push(Ipv6Address {
                        address: next(),
                        state: next(),
                        origin: next(),
                    });
                }
                "gateway" if s.gateway.is_none() => s.gateway = Some(v.to_owned()),
                "dns" => s.dns.push(v.to_owned()),
                _ => {}
            }
        }
        s
    }
}

/// What [`crate::net::Interfaces::set_ipv6`] asks the kernel for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ipv6Request {
    /// What the network says (router advertisements, DHCPv6).
    Auto,
    /// A fixed address.
    Static {
        /// Address.
        address: Ipv6Addr,
        /// Prefix length, 1–128.
        prefix: u8,
        /// Router.
        gateway: Option<Ipv6Addr>,
        /// Name servers (at most four are used).
        dns: Vec<Ipv6Addr>,
    },
}

impl Ipv6Request {
    /// The command line written to `ultar_ipv6`.
    pub fn command(&self) -> String {
        match self {
            Ipv6Request::Auto => "auto".into(),
            Ipv6Request::Static {
                address,
                prefix,
                gateway,
                dns,
            } => {
                let gateway = gateway.map_or_else(|| "-".to_owned(), |g| g.to_string());
                let dns: Vec<String> = dns.iter().take(4).map(Ipv6Addr::to_string).collect();
                format!("static {address}/{prefix} {gateway} {}", dns.join(","))
                    .trim_end()
                    .to_owned()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernels_text_is_read() {
        let s = Ipv6State::parse(
            "state=on\nmtu=1500\nneighbours=2\nmanaged=1\nduplicates=0\nmode=auto\ndhcp=bound\n\
             address=fe80::1a2b/64 preferred auto\naddress=2001:db8::d6/128 preferred dhcp\n\
             address=2001:db8::7/64 tentative auto\naddress=2001:db8::8/64 duplicate static\n\
             gateway=fe80::fe\ngateway=fe80::fd\nprefix=2001:db8::/64\n\
             dns=2001:db8::53\ndns=fe80::53\n",
        );
        assert!(s.on && !s.fixed);
        assert_eq!(
            s.gateway.as_deref(),
            Some("fe80::fe"),
            "the first is in use"
        );
        assert_eq!(s.dns, ["2001:db8::53", "fe80::53"]);
        let in_use: Vec<_> = s.addresses.iter().filter(|a| a.usable()).collect();
        assert_eq!(in_use.len(), 2);
        assert!(in_use[0].link_local() && !in_use[1].link_local());
        assert_eq!(in_use[1].origin, "dhcp");
        let off = Ipv6State::parse("state=off\n");
        assert_eq!(off, Ipv6State::default());
        // an older kernel names no origin
        let old = Ipv6State::parse("state=on\naddress=fe80::1/64 preferred\n");
        assert!(old.addresses[0].usable() && old.addresses[0].origin.is_empty());
    }

    #[test]
    fn what_is_written() {
        assert_eq!(Ipv6Request::Auto.command(), "auto");
        let ip = |s: &str| s.parse::<Ipv6Addr>().unwrap();
        let mut r = Ipv6Request::Static {
            address: ip("2001:db8::5"),
            prefix: 64,
            gateway: Some(ip("fe80::1")),
            dns: vec![ip("2001:db8::53"), ip("2606:4700::1111")],
        };
        assert_eq!(
            r.command(),
            "static 2001:db8::5/64 fe80::1 2001:db8::53,2606:4700::1111"
        );
        if let Ipv6Request::Static { gateway, dns, .. } = &mut r {
            *gateway = None;
            dns.clear();
        }
        assert_eq!(r.command(), "static 2001:db8::5/64 -");
    }
}
