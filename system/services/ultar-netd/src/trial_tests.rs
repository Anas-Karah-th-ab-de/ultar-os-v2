//! The IPv4 trial against a prepared tree (the kernel's `ultar_ipv4` file of `eth0`).

use super::super::NetService;
use super::TRIAL;
use std::path::{Path, PathBuf};
use std::time::Instant;
use ultar_bus::messages::net::{Ipv4Config, NetOutcome, SetIpv4};

fn put(root: &Path, path: &str, value: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, value).unwrap();
}

fn wired(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("netd-trial-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    put(&root, "sys/class/net/eth0/type", "1");
    put(&root, "sys/class/net/eth0/operstate", "up");
    put(&root, "sys/class/net/eth0/carrier", "1");
    put(&root, "sys/class/net/eth0/ultar_ipv4", "");
    root
}

/// What the service told the kernel last for `eth0`.
fn told(root: &Path) -> String {
    std::fs::read_to_string(root.join("sys/class/net/eth0/ultar_ipv4")).unwrap()
}

fn fixed(address: &str) -> SetIpv4 {
    SetIpv4 {
        interface: "eth0".into(),
        config: Ipv4Config::Static {
            address: address.into(),
            gateway: Some("192.168.1.1".into()),
            dns: vec!["192.168.1.1".into()],
        },
    }
}

#[test]
fn an_address_not_kept_goes_back_by_itself_after_15_seconds() {
    let root = wired("back");
    let mut n = NetService::new(root.clone(), root.clone());
    let start = Instant::now();
    assert_eq!(
        n.try_ipv4(&fixed("192.168.1.20/24"), start),
        NetOutcome::Done
    );
    assert!(told(&root).starts_with("static 192.168.1.20/24"));
    assert_eq!(n.trial_state().interface.as_deref(), Some("eth0"));
    // never stored while on trial: a restart brings DHCP back
    assert_eq!(n.fixed_to_store().entries, vec![]);
    assert!(!n.trial_due(start + TRIAL / 2));
    assert!(n.trial_due(start + TRIAL));
    assert_eq!(told(&root), "dhcp", "taken back");
    let state = n.trial_state();
    assert!(state.interface.is_none() && state.reverted);
    assert_eq!(n.keep_ipv4("eth0"), NetOutcome::Failed, "nothing waits");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn keep_stores_it_and_revert_takes_it_back_at_once() {
    let root = wired("keep");
    let mut n = NetService::new(root.clone(), root.clone());
    let now = Instant::now();
    assert_eq!(n.try_ipv4(&fixed("192.168.1.20/24"), now), NetOutcome::Done);
    assert_eq!(n.keep_ipv4("eth0"), NetOutcome::Done);
    assert!(!n.trial_due(now + TRIAL * 2), "kept: nothing to take back");
    assert_eq!(n.fixed_to_store().entries.len(), 1);
    // a second change on trial goes back to the kept address, not to DHCP
    assert_eq!(n.try_ipv4(&fixed("192.168.1.30/24"), now), NetOutcome::Done);
    assert_eq!(n.try_ipv4(&fixed("192.168.1.40/24"), now), NetOutcome::Done);
    assert_eq!(n.revert_ipv4("eth0"), NetOutcome::Done);
    assert!(
        told(&root).starts_with("static 192.168.1.20/24"),
        "{}",
        told(&root)
    );
    assert_eq!(n.revert_ipv4("eth0"), NetOutcome::Failed);
    // a renewal is no trial; a bad address is refused and nothing waits
    let renew = SetIpv4 {
        interface: "eth0".into(),
        config: Ipv4Config::Renew,
    };
    assert_eq!(n.try_ipv4(&renew, now), NetOutcome::Failed);
    assert_eq!(n.try_ipv4(&fixed("300.1.1.1/24"), now), NetOutcome::Failed);
    assert!(n.trial_state().interface.is_none());
    let _ = std::fs::remove_dir_all(&root);
}
