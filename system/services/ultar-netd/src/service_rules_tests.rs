//! The rules at work against a made-up kernel tree with two cables.

use super::*;
use crate::names::Upstream;
use ultar_bus::messages::net::NetworkTrust;

const BARRIER: &str = "proc/ultar/firewall";

fn put(root: &Path, path: &str, value: &str) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, value).unwrap();
}

fn get(root: &Path, path: &str) -> String {
    std::fs::read_to_string(root.join(path)).unwrap()
}

fn cable(root: &Path, name: &str, net: u8, way_out: &str) {
    let dir = format!("sys/class/net/{name}");
    put(root, &format!("{dir}/type"), "1");
    put(root, &format!("{dir}/ifindex"), &net.to_string());
    put(root, &format!("{dir}/operstate"), "up");
    put(root, &format!("{dir}/carrier"), "1");
    let v4 = format!(
        "mode=dhcp\naddress=10.{net}.0.15/24\ngateway=10.{net}.0.2\ndns=10.{net}.0.3\nmetric=1\n\
         internet={way_out}\n"
    );
    put(root, &format!("{dir}/ultar_ipv4"), &v4);
}

/// The two cables as the kernel shows them (a command that was written stands there otherwise).
fn cables(root: &Path) {
    cable(root, "eth0", 1, "an");
    cable(root, "eth1", 2, "an");
}

/// A desk with the cable of the house (`eth0`) and the one of the company (`eth1`), and the
/// launcher's list with one app.
fn desk(tag: &str) -> (PathBuf, NetService) {
    let root = std::env::temp_dir().join(format!("netd-rules-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    cables(&root);
    put(&root, BARRIER, "standard: alles zu\n");
    put(
        &root,
        "ids",
        "# written\n20003 = \"photos\"\n7 = \"nobody\"\n",
    );
    let state = root.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let ids = AppIds {
        file: Some(root.join("ids")),
        owner: std::fs::metadata(root.join("ids")).unwrap().uid(),
        uids: (20_000, 49_999),
    };
    let mut n = NetService::new(root.clone(), state).with_app_ids(ids);
    n.policy.names = NameService::at("127.0.0.1:0".parse().unwrap());
    (root, n)
}

fn company() -> NetworkId {
    NetworkId::Wired("eth1".into())
}

/// One look: the choice, then the rules. The interface that carries the internet, and whether
/// programs ask this service.
fn look(n: &mut NetService) -> (Option<String>, bool) {
    let list = n.interfaces.list();
    let candidates = n.candidates(&list);
    let chosen = n.choice.steer(&n.interfaces, &candidates);
    (chosen, n.follow_rules(&list).0)
}

fn upstream(net: u8) -> Upstream {
    Upstream {
        servers: vec![format!("10.{net}.0.3:53").parse().unwrap()],
        from: Some(std::net::Ipv4Addr::new(10, net, 0, 15)),
    }
}

#[test]
fn a_network_for_its_own_devices_carries_no_internet_and_answers_its_own_names() {
    let (root, mut n) = desk("role");
    assert_eq!(
        look(&mut n),
        (Some("eth0".into()), false),
        "nothing to ask apart"
    );
    cables(&root);
    let rule = NetworkRule {
        role: NetworkRole::LocalOnly,
        domains: vec!["*.Firma.example.".into()],
        ..NetworkRule::automatic(company())
    };
    assert_eq!(n.set_rule(rule), NetOutcome::Done);
    let (chosen, names) = look(&mut n);
    assert_eq!(chosen.as_deref(), Some("eth0"));
    assert_eq!(get(&root, "sys/class/net/eth1/ultar_ipv4"), "internet aus");
    assert!(names, "the company's names are asked at the company");
    cable(&root, "eth1", 2, "aus");
    let list = n.interfaces.list();
    let plan = n.plan(&list, &n.cards(&list), false);
    assert_eq!(plan.endings, [("firma.example".to_owned(), upstream(2))]);
    // the rule gone: the way out is back, one name service less
    assert_eq!(
        n.set_rule(NetworkRule::automatic(company())),
        NetOutcome::Done
    );
    assert!(!look(&mut n).1);
    assert_eq!(get(&root, "sys/class/net/eth1/ultar_ipv4"), "internet an");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_main_network_and_the_one_in_reserve() {
    let (root, mut n) = desk("main");
    let role = |role| NetworkRule {
        role,
        ..NetworkRule::automatic(company())
    };
    assert_eq!(n.set_rule(role(NetworkRole::Internet)), NetOutcome::Done);
    assert_eq!(look(&mut n).0.as_deref(), Some("eth1"));
    drop(n);
    let (_, mut n) = desk("main");
    let first = NetworkRule {
        role: NetworkRole::Backup,
        ..NetworkRule::automatic(NetworkId::Wired("eth0".into()))
    };
    assert_eq!(n.set_rule(first), NetOutcome::Done);
    assert_eq!(
        look(&mut n).0.as_deref(),
        Some("eth1"),
        "eth0 waits in reserve"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_strangers_network_is_closed_in_the_kernel() {
    let (root, mut n) = desk("trust");
    let rule = NetworkRule {
        trust: NetworkTrust::Public,
        ..NetworkRule::automatic(company())
    };
    assert_eq!(n.set_rule(rule), NetOutcome::Done);
    look(&mut n);
    assert_eq!(get(&root, BARRIER), "karte eth1 zu");
    // the kernel shows it: nothing is written again
    put(&root, BARRIER, "standard: alles zu\nkarte eth1 zu\n");
    look(&mut n);
    assert_eq!(get(&root, BARRIER), "standard: alles zu\nkarte eth1 zu\n");
    assert_eq!(
        n.set_rule(NetworkRule::automatic(company())),
        NetOutcome::Done
    );
    look(&mut n);
    assert_eq!(get(&root, BARRIER), "karte eth1 offen");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_app_is_held_to_its_network_and_asks_names_there() {
    let (root, mut n) = desk("app");
    let rule = |app: &str, networks| AppRule {
        app: app.into(),
        networks,
    };
    let only = AppNetworks::Only(vec![company()]);
    assert_eq!(
        n.set_app_rule(rule("nobody", only.clone())),
        NetOutcome::NoDevice
    );
    assert_eq!(
        n.set_app_rule(rule("photos", only.clone())),
        NetOutcome::Done
    );
    assert!(look(&mut n).1, "its names are asked in its network");
    assert_eq!(get(&root, BARRIER), "nutzer 20003 nur eth1");
    cables(&root);
    let list = n.interfaces.list();
    let plan = n.plan(&list, &n.cards(&list), false);
    assert_eq!(plan.apps, [(20_003, upstream(2))]);
    let reply = n.app_rules();
    assert_eq!(reply.rules, [rule("photos", only)]);
    assert!(reply.enforced);
    // installed again: the same app, another user – the rule goes along
    put(&root, "ids", "20009 = \"photos\"\n");
    put(&root, BARRIER, "standard: alles zu\n");
    look(&mut n);
    assert_eq!(get(&root, BARRIER), "nutzer 20009 nur eth1");
    put(
        &root,
        BARRIER,
        "nutzer 20003 nur eth1\nnutzer 20009 nur eth1\n",
    );
    look(&mut n);
    assert_eq!(
        get(&root, BARRIER),
        "nutzer 20003 frei",
        "the user it was before"
    );
    // no network at all, then every one again
    assert_eq!(
        n.set_app_rule(rule("photos", AppNetworks::Blocked)),
        NetOutcome::Done
    );
    put(&root, BARRIER, "standard: alles zu\n");
    look(&mut n);
    assert_eq!(get(&root, BARRIER), "nutzer 20009 aus");
    put(&root, BARRIER, "standard: alles zu\nnutzer 20009 aus\n");
    assert_eq!(
        n.set_app_rule(rule("photos", AppNetworks::Any)),
        NetOutcome::Done
    );
    look(&mut n);
    assert_eq!(get(&root, BARRIER), "nutzer 20009 frei");
    let _ = std::fs::remove_dir_all(&root);
}

/// Its network carries the internet, but everybody else asks the servers of both: its names still go
/// only where it may go (regeln-e2e.sh, 25.12.2026).
#[test]
fn an_apps_names_stay_in_its_network_also_when_that_carries_the_internet() {
    let (root, mut n) = desk("names");
    let main = NetworkRule {
        role: NetworkRole::Internet,
        ..NetworkRule::automatic(company())
    };
    assert_eq!(n.set_rule(main), NetOutcome::Done);
    let rule = |networks| AppRule {
        app: "photos".into(),
        networks: AppNetworks::Only(networks),
    };
    assert_eq!(n.set_app_rule(rule(vec![company()])), NetOutcome::Done);
    assert_eq!(look(&mut n).0.as_deref(), Some("eth1"));
    cables(&root);
    let plan = |n: &NetService| {
        let list = n.interfaces.list();
        n.plan(&list, &n.cards(&list), false).apps
    };
    assert_eq!(plan(&n), [(20_003, upstream(2))]);
    // it may use both, as everybody: nothing of its own
    let both = vec![company(), NetworkId::Wired("eth0".into())];
    assert_eq!(n.set_app_rule(rule(both)), NetOutcome::Done);
    assert!(plan(&n).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

/// A list somebody else may write names no app.
#[test]
fn only_the_launchers_own_list_counts() {
    use std::os::unix::fs::PermissionsExt;
    let (root, mut n) = desk("list");
    let rule = || AppRule {
        app: "photos".into(),
        networks: AppNetworks::Blocked,
    };
    let mode = |m| std::fs::set_permissions(root.join("ids"), PermissionsExt::from_mode(m));
    mode(0o666).unwrap();
    assert_eq!(n.set_app_rule(rule()), NetOutcome::NoDevice);
    mode(0o644).unwrap();
    assert_eq!(n.set_app_rule(rule()), NetOutcome::Done);
    let _ = std::fs::remove_dir_all(&root);
}
