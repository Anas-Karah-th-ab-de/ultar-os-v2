//! Finding printers in the home network: mDNS/DNS-SD (RFC 6762/6763) with mdns-sd (MIT OR
//! Apache-2.0, github.com/keepsimple1/mdns-sd). The service only asks for `_ipps._tcp` and
//! `_ipp._tcp` – it registers nothing, so it never announces itself – for [`WAIT`] at most,
//! keeps the printers whose address is in the local network ([`crate::address::is_local`]) and
//! stops the asking again. A printer that answers for both is offered once, encrypted. What it finds is only offered: adding one still goes through `print.add`, the
//! person's yes in the system dialog and the printer's own answer.

use crate::address::{self, IPP_PATH};
use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::net::IpAddr;
use std::time::{Duration, Instant};
use ultar_bus::messages::print::{Found, MAX_ADDRESS, MAX_FOUND};

/// The DNS-SD type of IPP printers (IPP Everywhere, PWG 5100.14 §4.2).
pub const SERVICE_TYPE: &str = "_ipp._tcp.local.";
/// The one of printers that can be reached encrypted (IPPS).
pub const SECURE_TYPE: &str = "_ipps._tcp.local.";
/// How long one of the two is listened to before the other has its turn.
const TURN: Duration = Duration::from_millis(100);
/// How long the network is asked.
pub const WAIT: Duration = Duration::from_secs(3);
/// Longest name shown.
const MAX_NAME: usize = 64;

/// One answer as DNS-SD gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// `<instance>._ipp._tcp.local.` (or `_ipps`)
    pub fullname: String,
    /// Its addresses.
    pub addresses: Vec<IpAddr>,
    /// Its port.
    pub port: u16,
    /// TXT `rp`: the resource path without its leading slash.
    pub rp: Option<String>,
    /// TXT `ty`: make and model.
    pub ty: Option<String>,
}

/// The printer an answer names, when one of its addresses passes `local`.
pub fn found(answer: &Answer, local: impl Fn(IpAddr) -> bool) -> Option<Found> {
    let ip = answer
        .addresses
        .iter()
        .copied()
        .filter(|ip| local(*ip))
        .min_by_key(|ip| ip.is_ipv6())?;
    if answer.port == 0 {
        return None;
    }
    let path = match answer.rp.as_deref().map(str::trim) {
        Some(rp) if !rp.is_empty() => format!("/{}", rp.trim_start_matches('/')),
        _ => IPP_PATH.to_owned(),
    };
    let host = match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    };
    let of = [(SECURE_TYPE, "ipps"), (SERVICE_TYPE, "ipp")];
    let named = of
        .iter()
        .find_map(|(kind, scheme)| Some((answer.fullname.strip_suffix(kind)?, *scheme)));
    let (instance, scheme) = named.unwrap_or((&answer.fullname, "ipp"));
    let typed = format!("{scheme}://{host}:{}{path}", answer.port);
    // only what print.add would take itself
    let target = address::parse(&typed).filter(|_| typed.len() <= MAX_ADDRESS)?;
    let name = answer
        .ty
        .as_deref()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(instance.trim_end_matches('.'));
    Some(Found {
        name: crate::describe::shown(name, MAX_NAME),
        address: target.uri(),
    })
}

/// Puts `printer` on the `list`; one that is there in the clear gives way to the same one
/// encrypted (the same name on the same host), never the other way round.
fn put(list: &mut Vec<Found>, printer: Found) {
    let of = |f: &Found| address::parse(&f.address).map(|t| (t.host, t.secure));
    let new = of(&printer);
    let same = |f: &&mut Found| {
        let hosts = (of(f), new.as_ref());
        f.name == printer.name && matches!(hosts, (Some((a, _)), Some((b, _))) if a == *b)
    };
    match list.iter_mut().find(same) {
        Some(there) if new.is_some_and(|(_, secure)| secure) => *there = printer,
        Some(_) => {}
        None => list.push(printer),
    }
}

/// Asks the network for `wait`; the printers found whose address passes `local`.
pub fn find(wait: Duration, local: impl Fn(IpAddr) -> bool) -> Vec<Found> {
    let Ok(daemon) = ServiceDaemon::new() else {
        return Vec::new();
    };
    let mut list: Vec<Found> = Vec::new();
    let kinds = [SECURE_TYPE, SERVICE_TYPE];
    let asked: Vec<_> = kinds.iter().filter_map(|t| daemon.browse(t).ok()).collect();
    let end = Instant::now() + wait;
    while Instant::now() < end && !asked.is_empty() && list.len() < MAX_FOUND {
        for events in &asked {
            let Ok(ServiceEvent::ServiceResolved(info)) = events.recv_timeout(TURN) else {
                continue;
            };
            let answer = Answer {
                fullname: info.get_fullname().to_owned(),
                addresses: info
                    .get_addresses()
                    .iter()
                    .map(|a| a.to_ip_addr())
                    .collect(),
                port: info.get_port(),
                rp: info.get_property_val_str("rp").map(str::to_owned),
                ty: info.get_property_val_str("ty").map(str::to_owned),
            };
            if let Some(printer) = found(&answer, &local) {
                put(&mut list, printer);
            }
        }
    }
    for kind in kinds {
        let _ = daemon.stop_browse(kind);
    }
    let _ = daemon.shutdown();
    list.truncate(MAX_FOUND);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(addresses: &[&str], rp: Option<&str>, ty: Option<&str>) -> Answer {
        Answer {
            fullname: format!("Büro Drucker.{SERVICE_TYPE}"),
            addresses: addresses.iter().map(|a| a.parse().unwrap()).collect(),
            port: 631,
            rp: rp.map(str::to_owned),
            ty: ty.map(str::to_owned),
        }
    }

    fn home(ip: IpAddr) -> bool {
        address::is_local(ip, false)
    }

    #[test]
    fn a_printer_in_the_home_network_is_offered_with_its_path() {
        let a = answer(
            &["192.168.1.20"],
            Some("ipp/print"),
            Some("HP LaserJet M110"),
        );
        let f = found(&a, home).unwrap();
        assert_eq!(f.address, "ipp://192.168.1.20:631/ipp/print");
        assert_eq!(f.name, "HP LaserJet M110");
        let a = answer(&["10.0.0.7"], None, None);
        let f = found(&a, home).unwrap();
        assert_eq!(f.address, "ipp://10.0.0.7:631/ipp/print");
        assert_eq!(f.name, "Büro Drucker");
    }

    #[test]
    fn ipv4_comes_first_and_other_networks_are_left_out() {
        let a = answer(&["fd00::20", "192.168.1.20"], None, None);
        assert_eq!(
            found(&a, home).unwrap().address,
            "ipp://192.168.1.20:631/ipp/print"
        );
        let a = answer(&["fd00::20"], None, None);
        assert_eq!(
            found(&a, home).unwrap().address,
            "ipp://[fd00::20]:631/ipp/print"
        );
        // the internet, the cloud metadata address, this device: never
        for outside in ["8.8.8.8", "169.254.169.254", "127.0.0.1", "2001:db8::1"] {
            assert_eq!(
                found(&answer(&[outside], None, None), home),
                None,
                "{outside}"
            );
        }
    }

    #[test]
    fn a_strange_answer_is_dropped() {
        let mut a = answer(&["192.168.1.20"], Some("../../x y"), None);
        assert_eq!(found(&a, home), None);
        a.rp = None;
        a.port = 0;
        assert_eq!(found(&a, home), None);
        let long = answer(&["192.168.1.20"], None, Some(&"x".repeat(500)));
        assert!(found(&long, home).unwrap().name.chars().count() <= MAX_NAME + 1);
    }

    #[test]
    fn a_printer_that_answers_both_ways_is_offered_once_and_encrypted() {
        let open = answer(&["192.168.1.20"], Some("ipp/print"), Some("HP M110"));
        let mut secure = open.clone();
        secure.fullname = format!("Büro Drucker.{SECURE_TYPE}");
        secure.port = 443;
        let encrypted = "ipps://192.168.1.20:443/ipp/print";
        for order in [[&open, &secure], [&secure, &open]] {
            let mut list = Vec::new();
            for one in order {
                put(&mut list, found(one, home).unwrap());
            }
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].address, encrypted);
        }
        secure.ty = None;
        assert_eq!(found(&secure, home).unwrap().name, "Büro Drucker");
        // the same model on another host is another printer
        let mut list = vec![found(&open, home).unwrap()];
        let other = answer(&["192.168.1.21"], None, Some("HP M110"));
        put(&mut list, found(&other, home).unwrap());
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn a_printer_announced_on_this_network_is_found() {
        let printer = ServiceDaemon::new().unwrap();
        let ip = "192.0.2.2";
        let info = mdns_sd::ServiceInfo::new(
            SERVICE_TYPE,
            "Ultar Testdrucker",
            "ultar-testdrucker.local.",
            ip,
            8631,
            &[("rp", "ipp/print"), ("ty", "Ultar Test 1")][..],
        )
        .unwrap()
        .enable_addr_auto();
        printer.register(info).unwrap();
        let list = find(Duration::from_secs(4), |_| true);
        let _ = printer.shutdown();
        assert!(
            list.iter()
                .any(|f| f.name == "Ultar Test 1" && f.address.ends_with(":8631/ipp/print")),
            "{list:?}"
        );
    }
}
