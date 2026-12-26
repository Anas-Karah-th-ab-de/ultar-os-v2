use super::*;

pub(crate) fn net(ssid: &str, signal: u8, security: WifiSecurity) -> NetworkInfo {
    NetworkInfo {
        ssid: ssid.into(),
        bssid: format!("aa:bb:cc:dd:ee:{signal:02x}"),
        signal_percent: signal,
        frequency_mhz: 2412,
        security,
        known: false,
        joinable: !matches!(
            security,
            WifiSecurity::Wpa3Personal | WifiSecurity::Enterprise | WifiSecurity::Legacy
        ),
        connected: false,
    }
}

#[test]
fn one_row_per_name_connected_then_saved_then_strongest() {
    let mut nets = vec![
        net("cafe", 40, WifiSecurity::Open),
        net("home", 30, WifiSecurity::Wpa2Personal),
        net("home", 70, WifiSecurity::Wpa2Personal),
        net("", 99, WifiSecurity::Open),
        net("office", 90, WifiSecurity::Wpa2Personal),
        net("lab", 10, WifiSecurity::Wpa3Personal),
    ];
    nets[4].known = true;
    nets[1].connected = true;
    let l = listed(&nets);
    let names: Vec<&str> = l.iter().map(|n| n.ssid.as_str()).collect();
    assert_eq!(names, ["home", "office", "cafe", "lab"], "hidden left out");
    assert!(l[0].connected, "the connected access point wins its name");
    let many: Vec<NetworkInfo> = (0..40)
        .map(|i| net(&format!("n{i}"), i, WifiSecurity::Open))
        .collect();
    assert_eq!(listed(&many).len(), MAX_NETWORKS);
    // the model: the same list, the connected one apart from the others
    let mut wifi = Wifi::default();
    assert!(wifi.listed().is_empty() && wifi.connected().is_none());
    wifi.set_networks(nets);
    assert_eq!(wifi.connected().map(|n| n.ssid.as_str()), Some("home"));
    let others: Vec<&str> = wifi.others().iter().map(|n| n.ssid.as_str()).collect();
    assert_eq!(others, ["office", "cafe", "lab"]);
}

#[test]
fn a_click_joins_asks_leaves_or_does_nothing() {
    let mut nets = vec![
        net("cafe", 40, WifiSecurity::Open),
        net("home", 70, WifiSecurity::Wpa2Personal),
        net("office", 90, WifiSecurity::Wpa2Wpa3Personal),
        net("lab", 10, WifiSecurity::Wpa3Personal),
    ];
    nets[2].known = true;
    assert_eq!(click(&nets, "cafe"), NetworkClick::Join("cafe".into()));
    assert_eq!(
        click(&nets, "home"),
        NetworkClick::AskPassword("home".into(), WifiSecurity::Wpa2Personal)
    );
    assert_eq!(click(&nets, "office"), NetworkClick::Join("office".into()));
    assert_eq!(click(&nets, "lab"), NetworkClick::Nothing);
    assert_eq!(click(&nets, "gone"), NetworkClick::Nothing);
    // a company's network asks for a name as well: its own form (802.1X); once saved it joins
    let mut company = net("eduroam", 60, WifiSecurity::Enterprise);
    company.joinable = true;
    let mut around = vec![company];
    assert_eq!(
        click(&around, "eduroam"),
        NetworkClick::AskSignIn("eduroam".into())
    );
    let mut wifi = Wifi::default();
    wifi.set_networks(around.clone());
    assert!(wifi.asks_sign_in("eduroam") && !wifi.asks_sign_in("home"));
    around[0].known = true;
    assert_eq!(
        click(&around, "eduroam"),
        NetworkClick::Join("eduroam".into())
    );
    nets[1].connected = true;
    assert_eq!(click(&nets, "home"), NetworkClick::Disconnect);
    assert_eq!(network_line(&nets[1]), NetworkLine::Connected);
    assert_eq!(network_line(&nets[0]), NetworkLine::Open);
    assert_eq!(network_line(&nets[2]), NetworkLine::Saved);
    assert_eq!(network_line(&nets[3]), NetworkLine::Unsupported);
    nets[0].known = true;
    assert_eq!(network_line(&nets[0]), NetworkLine::SavedOpen);
    assert_eq!(
        network_line(&net("x", 1, WifiSecurity::Wpa2Personal)),
        NetworkLine::Secured
    );
    // the model clicks on its last list; a name only `net.known` lists is saved too
    let mut wifi = Wifi::default();
    assert_eq!(wifi.click("cafe"), NetworkClick::Nothing);
    wifi.set_networks(nets.clone());
    assert_eq!(wifi.click("home"), NetworkClick::Disconnect);
    assert!(!wifi.is_saved(&nets[1]));
    wifi.set_known(vec!["home".into()]);
    assert!(wifi.is_saved(&nets[1]) && wifi.is_saved(&nets[2]));
}

#[test]
fn bars_names_and_tile_lines() {
    assert_eq!([0, 19, 20, 59, 60, 100].map(bars), [0, 0, 1, 2, 3, 4]);
    let mut link = WifiLink {
        phase: WifiPhase::Connected,
        ssid: Some("KM-Office".into()),
        ..WifiLink::default()
    };
    assert_eq!(connected_ssid(Some(&link)).as_deref(), Some("KM-Office"));
    link.phase = WifiPhase::Scanning;
    assert_eq!(connected_ssid(Some(&link)), None);
    assert_eq!(connected_ssid(None), None);
    assert_eq!(tile_phase(WifiPhase::Scanning), Some(TilePhase::Scanning));
    assert_eq!(
        tile_phase(WifiPhase::Authenticating),
        Some(TilePhase::Joining)
    );
    assert_eq!(tile_phase(WifiPhase::Off), None);
    assert_eq!(shown_name(&"x".repeat(40)).chars().count(), MAX_SSID);
    // whoever runs the access point chose the name
    let strange = "KM\u{202E}eciffO\u{200B}\u{7}";
    assert_eq!(shown_name(strange), "KM\u{FFFD}eciffO\u{FFFD}\u{FFFD}");
    assert_eq!(shown_name("شبكة البيت"), "شبكة البيت");
    let mut w = Wifi::default();
    w.set_networks(
        (0..100)
            .map(|i| net(&i.to_string(), 1, WifiSecurity::Open))
            .collect(),
    );
    assert_eq!(w.networks.as_ref().map(Vec::len), Some(MAX_NETWORKS * 4));
    w.set_known((0..100).map(|i| i.to_string()).collect());
    assert_eq!(w.known.len(), MAX_KNOWN);
}

#[test]
fn saved_choices_keep_the_names_and_say_automatic_unless_switched_off() {
    let mut wifi = Wifi::default();
    assert!(wifi.auto_connect("home"), "nothing known: automatic");
    let saved = |ssid: &str, auto_connect: bool| SavedNetwork {
        ssid: ssid.into(),
        auto_connect,
        hidden: false,
    };
    wifi.set_saved(vec![saved("home", false), saved("office", true)]);
    assert_eq!(wifi.known, ["home", "office"]);
    assert!(!wifi.auto_connect("home") && wifi.auto_connect("office"));
}
