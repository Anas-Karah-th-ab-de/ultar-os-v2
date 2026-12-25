//! Whose name servers are asked, in which order, while the device is in several networks at once
//! (OFFEN-PLAN 8.2a, 8.2b): cables and Wi-Fi cards of a made-up kernel tree.

use super::tests::{desk, get, put};
use super::*;
use crate::wifi::{Card as WifiCard, Joined};
use std::time::Duration;
use ultar_bus::messages::net::{NetworkTrust, WifiLink, WifiPhase};
use ultar_netproto::ie::Security;

/// Card `name` has an address in network 10.<net>.0.0/24. (No metric in it: the tree stays as it is
/// when the service sets one.)
fn plugged(root: &Path, name: &str, net: u8) {
    let dir = format!("sys/class/net/{name}");
    put(root, &format!("{dir}/type"), "1");
    put(root, &format!("{dir}/operstate"), "up");
    put(root, &format!("{dir}/carrier"), "1");
    let v4 = format!("address=10.{net}.0.15/24\ngateway=10.{net}.0.2\ndns=10.{net}.0.3\n");
    put(root, &format!("{dir}/ultar_ipv4"), &v4);
}

/// The plug is out.
fn out(root: &Path, name: &str) {
    let dir = format!("sys/class/net/{name}");
    put(root, &format!("{dir}/operstate"), "down");
    put(root, &format!("{dir}/carrier"), "0");
    put(root, &format!("{dir}/ultar_ipv4"), "state=nolink\n");
}

/// Card `name` is in the Wi-Fi network `ssid`, which is 10.<net>.0.0/24.
fn joined(root: &Path, n: &mut NetService, name: &str, (ssid, net): (&str, u8), s: Security) {
    plugged(root, name, net);
    std::fs::create_dir_all(root.join(format!("sys/class/net/{name}/wireless"))).unwrap();
    n.wifi.several.cards.push(WifiCard {
        interface: Some(name.into()),
        link: WifiLink {
            phase: WifiPhase::Connected,
            ssid: Some(ssid.into()),
            dns: vec![format!("10.{net}.0.3")],
            ..WifiLink::default()
        },
        air: Some(Joined {
            bssid: [2; 6],
            freq_mhz: 5180,
            security: s,
        }),
    });
}

/// The cables of `desk` and a Wi-Fi network of the house.
fn house(tag: &str) -> (PathBuf, NetService) {
    let (root, n) = desk(tag);
    let mut n = n.with_run_dir(Some(root.join("run")));
    std::fs::create_dir_all(root.join("run")).unwrap();
    plugged(&root, "eth0", 1);
    plugged(&root, "eth1", 2);
    joined(&root, &mut n, "wlan0", ("haus", 3), Security::Wpa2Personal);
    (root, n)
}

/// One look at the networks: what carries the internet, and whom the file names then.
fn look(root: &Path, n: &mut NetService) -> (String, Vec<String>) {
    let list = n.interfaces.list();
    let chosen = n.choose(&list).unwrap_or_default();
    let (own, _) = n.follow_rules(&list);
    assert!(n.wifi.write_dns(own));
    let text = get(root, "run/resolv.conf");
    let servers = text.lines().filter_map(|l| l.strip_prefix("nameserver "));
    (chosen, servers.map(str::to_owned).collect())
}

fn sees(chosen: &str, servers: &[&str]) -> (String, Vec<String>) {
    let servers = servers.iter().map(|s| (*s).to_owned()).collect();
    (chosen.to_owned(), servers)
}

fn wifi(ssid: &str) -> NetworkId {
    NetworkId::Wifi(ssid.into())
}

/// A cable that carries the internet and a Wi-Fi network joined beside it: until 25.12.2026 the
/// server of the Wi-Fi network stood first, and the pages came over it.
#[test]
fn the_cable_in_use_comes_before_wifi_and_wifi_first_while_the_cable_is_out() {
    let (root, mut n) = house("names-cable");
    out(&root, "eth1");
    let both = ["10.1.0.3", "10.3.0.3"];
    assert_eq!(look(&root, &mut n), sees("eth0", &both));
    out(&root, "eth0");
    let now = look(&root, &mut n);
    assert_eq!(now, sees("wlan0", &["10.3.0.3"]), "in the same look");
    // the plug is in again: the internet stays with Wi-Fi until the cable was the better one for
    // ten seconds, and so do the names
    plugged(&root, "eth0", 1);
    let still = ["10.3.0.3", "10.1.0.3"];
    assert_eq!(look(&root, &mut n), sees("wlan0", &still));
    n.choice.started -= Duration::from_secs(10);
    assert_eq!(look(&root, &mut n), sees("eth0", &both));
    let _ = std::fs::remove_dir_all(&root);
}

/// Beside the network in use a trusted one is asked before a metered one, a stranger's last,
/// whatever their metrics; one for its own devices only is not asked at all.
#[test]
fn a_strangers_server_never_comes_before_a_trusted_one() {
    let (root, mut n) = house("names-trust");
    let mut set = |rule| assert_eq!(n.set_rule(rule), NetOutcome::Done);
    let cable = |name: &str| NetworkRule::automatic(NetworkId::Wired(name.into()));
    set(NetworkRule {
        role: NetworkRole::Internet,
        ..cable("eth0")
    });
    set(NetworkRule {
        metric: Some(900),
        ..cable("eth1")
    });
    set(NetworkRule {
        metered: true,
        metric: Some(20),
        ..NetworkRule::automatic(wifi("haus"))
    });
    set(NetworkRule {
        trust: NetworkTrust::Public,
        metric: Some(10),
        ..NetworkRule::automatic(wifi("hotel"))
    });
    joined(&root, &mut n, "wlan1", ("hotel", 4), Security::Wpa2Personal);
    joined(&root, &mut n, "wlan2", ("offen", 5), Security::Open);
    let three = ["10.1.0.3", "10.2.0.3", "10.3.0.3"];
    assert_eq!(look(&root, &mut n), sees("eth0", &three));
    assert_eq!(n.wifi.lease[3..], ["10.4.0.3", "10.5.0.3"]);
    // the stranger's is the way to the internet: no other would find a name there
    let role = |role, id| NetworkRule {
        role,
        ..NetworkRule::automatic(id)
    };
    for (r, id) in [
        (NetworkRole::LocalOnly, NetworkId::Wired("eth0".into())),
        (NetworkRole::LocalOnly, wifi("haus")),
        (NetworkRole::Internet, wifi("offen")),
    ] {
        assert_eq!(n.set_rule(role(r, id)), NetOutcome::Done);
    }
    let (chosen, servers) = look(&root, &mut n);
    assert_eq!(chosen, "wlan2");
    assert_eq!(servers, ["10.5.0.3", "10.2.0.3", "10.4.0.3"]);
    let _ = std::fs::remove_dir_all(&root);
}

/// The device's own name service asks in the same order, the VPN first; an app that may use two
/// of the networks asks the one of them that carries the internet, not the first in the list.
#[test]
fn the_own_name_service_and_the_apps_ask_in_this_order_too() {
    let (root, mut n) = house("names-own");
    n.wifi.vpn_dns = vec!["10.9.0.1".into()];
    let two = AppNetworks::Only(vec![NetworkId::Wired("eth1".into()), wifi("haus")]);
    let rule = AppRule {
        app: "photos".into(),
        networks: two,
    };
    assert_eq!(n.set_app_rule(rule), NetOutcome::Done);
    let main = NetworkRule {
        role: NetworkRole::Internet,
        ..NetworkRule::automatic(wifi("haus"))
    };
    assert_eq!(n.set_rule(main), NetOutcome::Done);
    let asked = |n: &NetService| {
        let list = n.interfaces.list();
        let plan = n.plan(&list, &n.cards(&list), false);
        let (_, app) = &plan.apps[0];
        let rest = plan.rest.servers.iter().map(|s| s.ip().to_string());
        (rest.collect::<Vec<_>>(), app.servers[0].ip().to_string())
    };
    assert_eq!(look(&root, &mut n), sees("wlan0", &["127.0.0.53"]));
    let (rest, app) = asked(&n);
    assert_eq!(rest, ["10.9.0.1", "10.3.0.3", "10.1.0.3"]);
    assert_eq!(app, "10.3.0.3");
    n.wifi.several.cards.clear();
    out(&root, "wlan0");
    assert_eq!(look(&root, &mut n).0, "eth0");
    let (rest, app) = asked(&n);
    assert_eq!(rest, ["10.9.0.1", "10.1.0.3", "10.2.0.3"]);
    assert_eq!(app, "10.2.0.3");
    let _ = std::fs::remove_dir_all(&root);
}

/// The servers a network names over IPv6 stay with it: they do not wait behind another network's.
#[test]
fn servers_over_ipv6_stand_with_those_of_their_network() {
    let (root, mut n) = house("names-six");
    out(&root, "eth1");
    let six = |name: &str, dns: &str| {
        let text = format!("state=on\nmode=auto\ndns={dns}\n");
        put(&root, &format!("sys/class/net/{name}/ultar_ipv6"), &text);
    };
    six("eth0", "fe80::1");
    six("wlan0", "2001:db8:3::53");
    let first = ["10.1.0.3", "fe80::1%eth0", "10.3.0.3"];
    assert_eq!(look(&root, &mut n), sees("eth0", &first));
    out(&root, "eth0");
    put(&root, "sys/class/net/eth0/ultar_ipv6", "state=off\n");
    let only = ["10.3.0.3", "2001:db8:3::53"];
    assert_eq!(look(&root, &mut n), sees("wlan0", &only));
    let _ = std::fs::remove_dir_all(&root);
}
