use super::*;

fn rule(network: NetworkId, metered: bool, metric: Option<u32>) -> NetworkRule {
    NetworkRule {
        metered,
        metric,
        ..NetworkRule::automatic(network)
    }
}

fn wifi(name: &str) -> NetworkId {
    NetworkId::Wifi(name.into())
}

fn wired(name: &str) -> NetworkId {
    NetworkId::Wired(name.into())
}

#[test]
fn a_rule_follows_the_network_and_not_the_card() {
    let mut rules = Rules::default();
    assert!(rules.set(rule(wifi("Telefon"), true, None)));
    assert!(rules.set(rule(wired("eth0"), false, Some(7))));
    let of = |name, wireless, ssid| network_of(name, wireless, ssid).and_then(|n| rules.of(&n));
    assert!(of("wlan0", true, Some("Telefon")).unwrap().metered);
    assert!(of("wlan1", true, Some("Telefon")).unwrap().metered);
    assert_eq!(of("wlan0", true, Some("Zuhause")), None);
    assert_eq!(of("wlan0", true, None), None);
    assert_eq!(of("eth0", false, None).unwrap().metric, Some(7));
    // a cable is never taken for a Wi-Fi network of the same name
    assert_eq!(of("eth0", true, Some("eth0")), None);
    assert_eq!(of("Telefon", false, Some("Telefon")), None);
}

#[test]
fn the_automatic_rule_is_no_entry_and_a_forgotten_network_leaves_none() {
    let mut rules = Rules::default();
    let home = wifi("Zuhause");
    assert!(rules.set(rule(home.clone(), true, Some(5))));
    assert!(rules.set(rule(home.clone(), true, None)));
    assert_eq!(rules.all().len(), 1);
    assert!(rules.set(rule(home.clone(), false, None)));
    assert!(rules.all().is_empty());
    for kept in [
        NetworkRule {
            role: NetworkRole::Backup,
            ..NetworkRule::automatic(home.clone())
        },
        NetworkRule {
            trust: NetworkTrust::Public,
            ..NetworkRule::automatic(home.clone())
        },
        NetworkRule {
            domains: vec!["Fritz.Box".into()],
            ..NetworkRule::automatic(home.clone())
        },
    ] {
        assert!(rules.set(kept));
        assert_eq!(rules.all().len(), 1);
    }
    assert_eq!(rules.all()[0].domains, ["fritz.box"]);
    assert!(rules.drop_of(&home) && !rules.drop_of(&home));
}

#[test]
fn odd_rules_are_refused_and_the_list_is_bounded() {
    let mut rules = Rules::default();
    let with = |network, domains: Vec<String>| NetworkRule {
        domains,
        ..NetworkRule::automatic(network)
    };
    for bad in [
        rule(wifi(""), true, None),
        rule(wifi("a\nb"), true, None),
        rule(wired(&"x".repeat(NAME + 1)), true, None),
        rule(wired("eth0"), false, Some(0)),
        rule(wired("eth0"), false, Some(METRIC_MAX + 1)),
        with(wifi("a"), vec!["firma..example".into()]),
        with(wifi("a"), vec!["x\nnameserver 1.2.3.4".into()]),
        with(
            wifi("a"),
            (0..=DOMAINS_MAX).map(|i| format!("a{i}")).collect(),
        ),
        rule(NetworkId::Vpn, true, None),
    ] {
        assert!(!rules.set(bad.clone()), "{bad:?}");
    }
    // the ways people write an ending
    for typed in [
        "firma.example",
        "*.Firma.example",
        ".firma.example",
        " firma.example. ",
    ] {
        assert!(rules.set(with(NetworkId::Vpn, vec![typed.into()])));
        assert_eq!(
            rules.of(&NetworkId::Vpn).unwrap().domains,
            ["firma.example"]
        );
    }
    for i in 0..MOST + 3 {
        assert!(rules.set(rule(wifi(&format!("n{i}")), true, None)));
    }
    assert_eq!(rules.all().len(), MOST);
    assert_eq!(rules.of(&wifi("n0")), None);
}

#[test]
fn rules_of_the_layout_before_are_kept() {
    let dir = std::env::temp_dir().join(format!("netd-rules-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(Rules::load(&dir), Rules::default());
    let old = OldRules {
        list: vec![
            (OldId::Wifi("Telefon".into()), true, None),
            (OldId::Wired("eth0".into()), false, Some(7)),
        ],
    };
    store::save(&dir.join(OLD), &old).unwrap();
    let rules = Rules::load(&dir);
    let want = [
        rule(wifi("Telefon"), true, None),
        rule(wired("eth0"), false, Some(7)),
    ];
    assert_eq!(rules.all(), want);
    rules.save(&dir).unwrap();
    assert!(!dir.join(OLD).exists());
    assert_eq!(Rules::load(&dir), rules);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_apps_rule_goes_by_its_user_and_ends_with_the_app() {
    let only = |l: Vec<NetworkId>| AppNetworks::Only(l);
    let app = |app: &str, networks| AppRule {
        app: app.into(),
        networks,
    };
    let mut a = AppList::default();
    assert!(a.set(app("photos", AppNetworks::Unmetered), 20003));
    assert!(a.set(app("bank", only(vec![wifi("Zuhause")])), 20004));
    assert!(
        !a.set(app("bank", only(vec![])), 20004),
        "no network at all is `Blocked`"
    );
    assert!(!a.set(app("", AppNetworks::Blocked), 20004));
    assert_eq!(a.users().map(|u| u.0).collect::<Vec<_>>(), [20003, 20004]);
    let now = installed("# header\n20003 = \"photos\"\n20009 = \"bank\"\nunsinn\n7 = x\n");
    assert_eq!(now.len(), 2);
    let uid = |app: &str| now.iter().find(|i| i.1 == app).map(|i| i.0);
    assert!(
        a.follow(uid) && !a.follow(uid),
        "installed anew: another user"
    );
    assert_eq!(a.users().map(|u| u.0).collect::<Vec<_>>(), [20003, 20009]);
    assert!(
        a.follow(|app| (app == "bank").then_some(20009)),
        "photos is gone"
    );
    assert!(a.set(app("bank", AppNetworks::Any), 20009) && a.all().is_empty());
}

#[test]
fn an_open_wifi_is_a_strangers_unless_the_person_says_otherwise() {
    let with = |trust| NetworkRule {
        trust,
        ..NetworkRule::automatic(wifi("Cafe"))
    };
    assert!(public(None, true) && !public(None, false));
    assert!(!public(Some(&with(NetworkTrust::Home)), true));
    assert!(public(Some(&with(NetworkTrust::Public)), false));
    assert!(public(Some(&with(NetworkTrust::Auto)), true));
}
