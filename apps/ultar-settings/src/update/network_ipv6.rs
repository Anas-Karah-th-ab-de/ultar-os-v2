//! IPv6 on the Network page: a fixed address for a wired interface (address with prefix, router,
//! name servers – checked here field by field, set by `net.set_ipv6`) or automatic again. The
//! switch itself is the setting `network.ipv6`.

use super::{ask, close, dialog_error, fields, Ctl, Outcome};
use crate::action::Act;
use crate::service::connect::NetCall;
use crate::state::{DialogPurpose, State};
use std::net::Ipv6Addr;
use ultar_bus::messages::net::Ipv6Config;
use ultar_bus::Text;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// Most name servers of one interface (the contract's limit).
const MAX_DNS: usize = 4;

/// `true` for the actions of this part.
pub fn owns(act: Act) -> bool {
    matches!(act, Act::NetIpv6(_) | Act::NetIpv6Auto(_))
}

fn interface(state: &State, n: usize) -> Option<String> {
    let net = state.status.net.as_ref()?;
    net.ethernet.get(n).map(|l| l.name.clone())
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    match (act, kind) {
        (Act::NetIpv6(n), ActionKind::Activated) if interface(c.state, n).is_some() => {
            ask(c.state, DialogPurpose::NetIpv6(n))
        }
        (Act::NetIpv6Auto(n), ActionKind::Activated) => match interface(c.state, n) {
            Some(name) => set(c, name, Ipv6Config::Auto),
            None => Outcome::default(),
        },
        _ => Outcome::default(),
    }
}

/// An address a device may have: not the unspecified one, loopback or multicast.
fn usable(text: &str) -> Option<Ipv6Addr> {
    let a: Ipv6Addr = text.parse().ok()?;
    (!a.is_unspecified() && !a.is_loopback() && !a.is_multicast()).then_some(a)
}

/// The configuration of the typed fields (address with prefix, router, name servers separated by
/// commas or spaces), or the text of what is wrong.
pub fn read(address: &str, router: &str, dns: &str) -> Result<Ipv6Config, &'static str> {
    let bad = "app.settings.net.ipv6.error.address";
    let (host, prefix) = address.trim().split_once('/').ok_or(bad)?;
    let host = usable(host.trim()).ok_or(bad)?;
    let prefix: u8 = prefix.trim().parse().map_err(|_| bad)?;
    if !(1..=128).contains(&prefix) {
        return Err(bad);
    }
    let gateway = match router.trim() {
        "" => None,
        r => Some(usable(r).ok_or("app.settings.net.ipv6.error.router")?),
    };
    let servers = dns.split([',', ' ', ';']).filter(|s| !s.is_empty());
    let servers: Option<Vec<Ipv6Addr>> = servers.map(usable).collect();
    let servers = servers
        .filter(|s| s.len() <= MAX_DNS)
        .ok_or("app.settings.net.ipv6.error.dns")?;
    Ok(Ipv6Config::Static {
        address: format!("{host}/{prefix}"),
        gateway: gateway.map(|g| g.to_string()),
        dns: servers.iter().map(Ipv6Addr::to_string).collect(),
    })
}

/// "Use" in the dialog of interface `n`.
pub fn dialog_ok(c: &mut Ctl<'_>, n: usize) -> Outcome {
    let typed = fields(c);
    let field = |i: usize| typed.get(i).map_or("", String::as_str);
    let config = match read(field(0), field(1), field(2)) {
        Ok(config) => config,
        Err(key) => return dialog_error(c.state, Text::key(key)),
    };
    let Some(name) = interface(c.state, n) else {
        return close(c.state);
    };
    close(c.state);
    Outcome {
        dialog: true,
        ..set(c, name, config)
    }
}

fn set(c: &mut Ctl<'_>, interface: String, config: Ipv6Config) -> Outcome {
    let result = c.ports.status.change_net(NetCall::Ipv6(interface, config));
    load(c.state, c.ports);
    let toast = match result {
        Ok(()) => (Tone::Success, Text::key("app.settings.net.ipv6.saved")),
        Err(e) => (Tone::Danger, e.text()),
    };
    Outcome {
        rebuild: true,
        toast: Some(toast),
        ..Outcome::default()
    }
}

/// Reads `net.ipv6` (`None`: the service does not tell it).
pub fn load(state: &mut State, ports: &mut crate::service::Ports) {
    state.status.lines.ipv6 = ports.status.ipv6().ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_typed_address_is_read_and_what_is_wrong_is_named() {
        let ok = read(
            " 2001:DB8:1::20/64 ",
            "fe80::1",
            "2001:db8::53, 2001:db8::54",
        )
        .unwrap();
        let want = Ipv6Config::Static {
            address: "2001:db8:1::20/64".into(),
            gateway: Some("fe80::1".into()),
            dns: vec!["2001:db8::53".into(), "2001:db8::54".into()],
        };
        assert_eq!(ok, want);
        // the local network only
        assert!(read("fd00::5/48", "", "").is_ok());
        for address in [
            "",
            "2001:db8::1",
            "2001:db8::1/0",
            "2001:db8::1/129",
            "::1/128",
        ] {
            assert!(read(address, "", "").is_err_and(|e| e.ends_with(".address")));
        }
        assert!(read("192.168.0.5/24", "", "").is_err());
        assert!(read("ff02::1/64", "", "").is_err());
        assert!(read("fd00::5/48", "router", "").is_err_and(|e| e.ends_with(".router")));
        let five = "fd00::1 fd00::2 fd00::3 fd00::4 fd00::5";
        assert!(read("fd00::5/48", "", five).is_err_and(|e| e.ends_with(".dns")));
    }
}
