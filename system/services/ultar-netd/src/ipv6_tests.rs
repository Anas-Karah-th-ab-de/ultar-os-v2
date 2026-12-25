//! IPv6 of the network service on a prepared tree.

use super::*;
use ultar_hal_linux::net::Interfaces;

fn tree(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("netd-v6-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("sys/class/net/eth0")).unwrap();
    std::fs::create_dir_all(root.join("proc/ultar")).unwrap();
    std::fs::write(root.join("sys/class/net/eth0/type"), "1").unwrap();
    root
}

#[test]
fn the_kernel_follows_the_setting_and_nothing_else() {
    let root = tree("switch");
    let file = root.join(crate::firewall::FILE);
    let mut side = Ipv6Side::new(&root);
    let flag = |on| SettingValue::Flag(on);
    // another kernel: nothing is written, nothing claimed
    side.on_setting(KEY, &flag(true));
    side.apply().unwrap();
    assert!(!file.exists());
    let state = side.changed(&[]).unwrap();
    assert!(!state.possible && !state.on);
    let rules = |more: &str| std::fs::write(&file, format!("standard: alles zu\nping aus\n{more}"));
    rules("").unwrap();
    let mut side = Ipv6Side::new(&root);
    let read = || std::fs::read_to_string(&file).unwrap();
    // before the settings service has spoken, and for another key: as it is
    side.on_setting("network.other", &flag(true));
    side.apply().unwrap();
    assert!(!side.known() && read().starts_with("standard:"));
    side.on_setting(KEY, &flag(true));
    side.apply().unwrap();
    assert_eq!((read().as_str(), side.known()), ("ipv6 an", true));
    // the kernel says yes: nothing to do
    rules("ipv6 an\n").unwrap();
    side.apply().unwrap();
    assert!(read().ends_with("ipv6 an\n"));
    assert!(side.changed(&[]).is_some_and(|s| s.possible && s.on));
    assert!(side.changed(&[]).is_none(), "said once");
    side.on_setting(KEY, &flag(false));
    side.apply().unwrap();
    assert_eq!(read(), "ipv6 aus");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn what_an_interface_has() {
    let root = tree("link");
    let file = root.join("sys/class/net/eth0/ultar_ipv6");
    std::fs::write(
        &file,
        "state=on\nmode=static\naddress=fe80::1a/64 preferred auto\n\
         address=2001:db8::7/64 tentative auto\naddress=2001:db8::d6/128 deprecated dhcp\n\
         address=2001:db8::5/64 duplicate static\naddress=2001:db8::8/64 preferred auto\n\
         gateway=fe80::fe\ndns=2001:db8::53\ndns=fe80::53\ndns=unsinn\n",
    )
    .unwrap();
    let i = Interfaces::new(&root).list().remove(0);
    let l = link(&i).unwrap();
    let seen: Vec<_> = l
        .addresses
        .iter()
        .map(|a| (a.address.as_str(), a.origin, a.duplicate))
        .collect();
    assert_eq!(
        seen,
        [
            ("2001:db8::d6/128", Ipv6Origin::Dhcp, false),
            ("2001:db8::5/64", Ipv6Origin::Static, true),
            ("2001:db8::8/64", Ipv6Origin::Auto, false),
            ("fe80::1a/64", Ipv6Origin::LinkLocal, false),
        ]
    );
    assert_eq!((l.fixed, l.gateway.as_deref()), (true, Some("fe80::fe")));
    assert_eq!(l.dns, ["2001:db8::53", "fe80::53%eth0"]);
    assert_eq!(
        in_use(&i),
        ["2001:db8::d6/128", "2001:db8::8/64", "fe80::1a/64"]
    );
    // off: nothing, whatever the file still says
    std::fs::write(&file, "state=off\ndns=2001:db8::53\n").unwrap();
    let i = Interfaces::new(&root).list().remove(0);
    assert!(link(&i).is_none() && dns(&i).is_empty() && in_use(&i).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_fixed_address_is_checked_before_the_kernel_gets_it() {
    let set = |address: &str, gateway: Option<&str>, dns: &[&str]| Ipv6Config::Static {
        address: address.into(),
        gateway: gateway.map(Into::into),
        dns: dns.iter().map(|d| (*d).into()).collect(),
    };
    let good = set("2001:db8::5/64", Some("fe80::1"), &["2001:db8::53"]);
    let line = request(&good).unwrap().command();
    assert_eq!(line, "static 2001:db8::5/64 fe80::1 2001:db8::53");
    assert_eq!(request(&Ipv6Config::Auto), Some(Ipv6Request::Auto));
    for bad in [
        set("2001:db8::5", None, &[]),
        set("2001:db8::5/0", None, &[]),
        set("2001:db8::5/129", None, &[]),
        set("fe80::5/64", None, &[]),
        set("ff02::5/64", None, &[]),
        set("::1/128", None, &[]),
        set("::ffff:10.0.0.1/96", None, &[]),
        set("10.0.0.1/24", None, &[]),
        set("2001:db8::5/64", Some("2001:db8::5"), &[]),
        set("2001:db8::5/64", Some("ff02::1"), &[]),
        set("2001:db8::5/64", None, &["9.9.9.9"]),
        set("2001:db8::5/64", None, &["::2", "::3", "::4", "::5", "::6"]),
    ] {
        assert_eq!(request(&bad), None, "{bad:?}");
    }
    let mut f = Fixed::default();
    f.note("eth0", &good);
    f.note("eth0", &good);
    assert_eq!(f.entries.len(), 1);
    f.note("eth0", &Ipv6Config::Auto);
    assert!(f.entries.is_empty());
}
