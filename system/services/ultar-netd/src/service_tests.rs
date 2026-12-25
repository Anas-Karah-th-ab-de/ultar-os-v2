//! The network service against a made-up kernel tree.

use super::*;
use ultar_bus::messages::net::{NetworkId, NetworkRule};

fn put(root: &std::path::Path, path: &str, value: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, value).unwrap();
}

fn laptop(tag: &str, hard: bool) -> PathBuf {
    let root = std::env::temp_dir().join(format!("netd-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    put(&root, "sys/class/net/eth0/type", "1");
    put(&root, "sys/class/net/eth0/operstate", "up");
    put(&root, "sys/class/net/eth0/carrier", "1");
    put(&root, "sys/class/net/eth0/speed", "100");
    put(&root, "sys/class/net/wlan0/type", "1");
    std::fs::create_dir_all(root.join("sys/class/net/wlan0/wireless")).unwrap();
    put(&root, "sys/class/rfkill/rfkill0/type", "wlan");
    put(&root, "sys/class/rfkill/rfkill0/soft", "0");
    put(
        &root,
        "sys/class/rfkill/rfkill0/hard",
        if hard { "1" } else { "0" },
    );
    put(&root, "sys/class/rfkill/rfkill1/type", "bluetooth");
    put(&root, "sys/class/rfkill/rfkill1/soft", "0");
    put(&root, "dev/rfkill", "");
    root
}

/// `net.set_rule`: the network in use is metered, the choice counts it dearer, both after a
/// restart too; a forgotten Wi-Fi network takes its rule along.
#[test]
fn a_rule_of_the_person_meters_the_network_in_use() {
    let root = laptop("rule", false);
    let mut n = NetService::new(root.clone(), root.clone());
    assert!(!n.read().metered);
    let rule = |network, metered, metric| NetworkRule {
        metered,
        metric,
        ..NetworkRule::automatic(network)
    };
    let cable = || NetworkId::Wired("eth0".into());
    let phone = || NetworkId::Wifi("Telefon".into());
    assert_eq!(n.set_rule(rule(phone(), true, None)), NetOutcome::Done);
    assert!(!n.read().metered, "the cable carries the internet");
    assert_eq!(n.set_rule(rule(cable(), true, Some(7))), NetOutcome::Done);
    assert!(n.read().metered);
    assert_eq!(n.set_rule(rule(cable(), true, Some(0))), NetOutcome::Failed);
    let mut again = NetService::new(root.clone(), root.clone());
    assert!(again.read().metered, "kept");
    assert_eq!(again.policy.rules.all().len(), 2);
    again.forget_rule("Telefon".into());
    assert_eq!(again.set_rule(rule(cable(), false, None)), NetOutcome::Done);
    assert!(!again.read().metered && again.policy.rules.all().is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn state_and_switches() {
    let root = laptop("sw", false);
    let mut n = NetService::new(root.clone(), root.clone());
    let s = n.read();
    assert!(
        s.wifi_present && s.wifi_on && !s.airplane && s.airplane_possible && !s.networks_supported,
        "no Wi-Fi worker in a unit test: networks not supported"
    );
    assert_eq!(
        s.wired,
        Some(Wired {
            speed_mbit: Some(100)
        })
    );
    assert_eq!(n.set_wifi(false), NetOutcome::Done);
    assert!(!n.saved.wifi_on);
    assert_eq!(n.set_airplane(true), NetOutcome::Done);
    // Two radio types switched: wlan and bluetooth, both blocked.
    let written = std::fs::read(root.join("dev/rfkill")).unwrap();
    assert_eq!(written.len(), 8 * 3);
    assert_eq!(&written[16..24], &[0, 0, 0, 0, 2, 3, 1, 0]);
    assert_eq!(n.set_wifi(true), NetOutcome::Done);
    assert!(!n.saved.airplane, "Wi-Fi on leaves airplane mode");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_wish_is_stored() {
    let root = laptop("store", false);
    let mut n = NetService::new(root.clone(), root.clone());
    assert_eq!(n.set_airplane(true), NetOutcome::Done);
    store::save(&n.state_dir.join(SAVED), &n.saved).unwrap();
    let again = NetService::new(root.clone(), root.clone());
    assert!(again.saved.airplane);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn hardware_switch_and_no_radios() {
    let root = laptop("hard", true);
    let mut n = NetService::new(root.clone(), root.clone());
    assert!(n.read().wifi_switch_off && !n.read().wifi_on);
    assert_eq!(n.set_wifi(true), NetOutcome::SwitchOff);
    let none = std::env::temp_dir().join(format!("netd-none-{}", std::process::id()));
    let mut empty = NetService::new(none.clone(), none);
    assert_eq!(empty.set_wifi(true), NetOutcome::NoDevice);
    assert_eq!(empty.set_airplane(true), NetOutcome::NoDevice);
    assert_eq!(empty.read(), NetState::default());
    let _ = std::fs::remove_dir_all(&root);
}
