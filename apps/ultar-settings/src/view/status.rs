//! Settings › Wi-Fi, Network, Bluetooth, Sound: what the network, Bluetooth and sound services report
//! (Wi-Fi shows the Wi-Fi connection and adapter or that there is no adapter, Network one card
//! per wired interface; neither page shows a value of the other's interface)
//! (their retained topics `net.state`, `bluetooth.state`, `audio.state`), read-only. Changes are
//! made from the desktop's quick settings; a service that cannot be read shows why.

use super::{k, title, Cx};
use crate::areas::{StatusKind, AREAS};
use crate::i18n::label;
use ultar_bus::messages::audio::AudioState;
use ultar_bus::messages::bluetooth::BluetoothState;
use ultar_bus::messages::net::{
    AddressMethod, Internet, LinkKind, LinkState, NetLink, NetState, WifiRadio, WifiSecurity,
    WifiStandard,
};
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Card, InfoBar, Label, Row, Text, Tone};

fn yes_no(on: bool) -> Label {
    k(if on {
        "app.settings.status.yes"
    } else {
        "app.settings.status.no"
    })
}

fn percent(value: u8) -> Label {
    Label::data(&format!("{value} %"))
}

fn data_or_none(v: Option<&str>) -> Label {
    v.map_or_else(|| k("app.settings.status.none"), Label::data)
}

fn link_state(l: &NetLink) -> Label {
    k(match l.state {
        LinkState::Connected => "app.settings.status.connected",
        LinkState::Connecting => "app.settings.status.net.connecting",
        LinkState::Off => "app.settings.status.net.off",
        LinkState::NoCarrier if l.kind == LinkKind::Ethernet => "app.settings.status.net.no_cable",
        LinkState::NoCarrier => "app.settings.status.not_connected",
    })
}

/// One card of a status page: an optional heading and its rows.
pub struct Group {
    /// Heading of the card (`None`: a plain card).
    pub title: Option<Label>,
    /// Label key and value of every row.
    pub rows: Vec<(&'static str, Label)>,
}

impl Group {
    fn plain(rows: Vec<(&'static str, Label)>) -> Group {
        Group { title: None, rows }
    }
}

fn flat(groups: Vec<Group>) -> Vec<(&'static str, Label)> {
    groups.into_iter().flat_map(|g| g.rows).collect()
}

fn mbit(m: u32) -> Label {
    Label::data(&format!("{m} Mbit/s"))
}

/// Name of an interface with its driver, `eth0 (gen-ixgbe)`.
fn interface_name(l: &NetLink) -> Label {
    match &l.driver {
        Some(d) if !l.name.is_empty() => Label::data(&format!("{} ({d})", l.name)),
        _ => data_or_none(Some(l.name.as_str()).filter(|n| !n.is_empty())),
    }
}

fn mac(l: &NetLink) -> Label {
    data_or_none(Some(l.mac.as_str()).filter(|m| !m.is_empty()))
}

/// Whether the interface has a link (a cable, an access point).
fn link_up(l: &NetLink) -> bool {
    matches!(l.state, LinkState::Connected | LinkState::Connecting)
}

/// The IPv4 rows of an interface with a link: address (with how it was set), router, DNS.
fn address_rows(l: &NetLink, rows: &mut Vec<(&'static str, Label)>) {
    rows.push((
        "app.settings.status.net.address",
        data_or_none(l.address.as_deref()),
    ));
    if l.address.is_some() {
        let method = match l.method {
            AddressMethod::Dhcp => "app.settings.status.net.method.dhcp",
            AddressMethod::Static => "app.settings.status.net.method.static",
            AddressMethod::Unknown => "app.settings.status.none",
        };
        rows.push(("app.settings.status.net.method", k(method)));
    }
    rows.push((
        "app.settings.status.net.gateway",
        data_or_none(l.gateway.as_deref()),
    ));
    let dns = (!l.dns.is_empty()).then(|| l.dns.join(", "));
    rows.push(("app.settings.status.net.dns", data_or_none(dns.as_deref())));
}

/// The card of one wired interface, headed by its name: state, speed, address, router, DNS,
/// MAC. A port without a cable shows its state and MAC only - no empty address or speed rows
/// that read like those of another interface.
fn wired_group(l: &NetLink) -> Group {
    let mut rows = vec![
        ("app.settings.status.net.interface", interface_name(l)),
        ("app.settings.status.net.state", link_state(l)),
    ];
    if link_up(l) {
        if let Some(m) = l.speed_mbit {
            rows.push(("app.settings.status.net.speed", mbit(m)));
        }
        address_rows(l, &mut rows);
    }
    rows.push(("app.settings.status.net.mac", mac(l)));
    let title = Label::key_with("app.settings.status.net.wired_card", &[("name", &l.name)]);
    Group {
        title: Some(title),
        rows,
    }
}

fn internet(s: &NetState) -> Label {
    k(match s.internet {
        Internet::Connected => "app.settings.status.net.internet.connected",
        Internet::LocalOnly => "app.settings.status.net.internet.local",
        Internet::Checking => "app.settings.status.net.internet.checking",
        Internet::Offline => "app.settings.status.net.internet.offline",
    })
}

/// The cards of the Network page: the wired connection and the internet, then one card per
/// wired interface (or that there is none). Nothing of the Wi-Fi interface.
pub fn net_groups(s: &NetState) -> Vec<Group> {
    let wired = match &s.wired {
        Some(w) => match w.speed_mbit {
            Some(m) => mbit(m),
            None => k("app.settings.status.connected"),
        },
        None => k("app.settings.status.not_connected"),
    };
    let mut rows = vec![
        ("app.settings.status.net.wired", wired),
        ("app.settings.status.net.internet", internet(s)),
    ];
    if s.ethernet.is_empty() {
        rows.push((
            "app.settings.status.net.interface",
            k("app.settings.status.net.no_wired_adapter"),
        ));
    }
    rows.push(("app.settings.status.net.metered", yes_no(s.metered)));
    let mut groups = vec![Group::plain(rows)];
    groups.extend(s.ethernet.iter().map(wired_group));
    groups
}

/// Rows of the Network page (every card of [`net_groups`] in order).
pub fn net_rows(s: &NetState) -> Vec<(&'static str, Label)> {
    flat(net_groups(s))
}

fn standard(s: WifiStandard) -> Label {
    Label::data(match s {
        WifiStandard::Ac => "Wi-Fi 5 (802.11ac)",
        WifiStandard::N => "Wi-Fi 4 (802.11n)",
        WifiStandard::Legacy => "802.11a/b/g",
    })
}

fn security(s: WifiSecurity) -> Label {
    k(match s {
        WifiSecurity::Open => "app.settings.status.net.security.open",
        WifiSecurity::Wpa2Personal => "app.settings.status.net.security.wpa2",
        WifiSecurity::Wpa2Wpa3Personal => "app.settings.status.net.security.wpa2wpa3",
        WifiSecurity::Wpa3Personal => "app.settings.status.net.security.wpa3",
        WifiSecurity::Enterprise => "app.settings.status.net.security.enterprise",
        WifiSecurity::Legacy => "app.settings.status.net.security.legacy",
        WifiSecurity::Other => "app.settings.status.net.security.other",
    })
}

/// Band and channel of the access point, `5 GHz, channel 36`.
fn band(r: &WifiRadio) -> Label {
    let key = match r.frequency_mhz {
        f if f < 3000 => "app.settings.status.net.band.2g4",
        f if f < 5925 => "app.settings.status.net.band.5g",
        _ => "app.settings.status.net.band.6g",
    };
    match r.channel() {
        Some(c) => Label::key_with(key, &[("channel", &c.to_string())]),
        None => Label::data(&format!("{} MHz", r.frequency_mhz)),
    }
}

/// The cards of the Wi-Fi page (`None`: no Wi-Fi adapter - the page says that instead): the
/// radio and the connection (network, protocol, security, band and channel, link speed,
/// signal), its IPv4 settings, the adapter. While Wi-Fi is not connected there is no network,
/// speed or address row at all: what the cable has is on the Network page only.
pub fn wifi_groups(s: &NetState) -> Option<Vec<Group>> {
    let link = s.wifi_link.as_ref().filter(|_| s.wifi_present)?;
    let up = link_up(link);
    let mut rows = vec![
        ("app.settings.status.net.wifi_on", yes_no(s.wifi_on)),
        ("app.settings.status.net.state", link_state(link)),
    ];
    if let Some(ssid) = s.ssid.as_deref().filter(|_| up) {
        rows.push(("app.settings.status.net.ssid", Label::data(ssid)));
    }
    let radio = s.wifi_radio.as_ref().filter(|_| up);
    if let Some(r) = radio {
        if let Some(st) = r.standard {
            rows.push(("app.settings.status.net.protocol", standard(st)));
        }
        rows.push(("app.settings.status.net.security", security(r.security)));
        rows.push(("app.settings.status.net.band", band(r)));
        if let Some(w) = r.width_mhz {
            rows.push((
                "app.settings.status.net.width",
                Label::data(&format!("{w} MHz")),
            ));
        }
    }
    if let Some(m) = link.speed_mbit.filter(|_| up) {
        rows.push(("app.settings.status.net.link_speed", mbit(m)));
    }
    if let Some(p) = s.signal_percent.filter(|_| up) {
        rows.push(("app.settings.status.net.signal", percent(p)));
    }
    if let Some(r) = radio {
        rows.push(("app.settings.status.net.bssid", Label::data(&r.bssid)));
    }
    let mut groups = vec![Group::plain(rows)];
    if up {
        let mut ip = Vec::new();
        address_rows(link, &mut ip);
        groups.push(Group {
            title: Some(k("app.settings.status.net.ip_card")),
            rows: ip,
        });
    }
    groups.push(Group {
        title: Some(k("app.settings.status.net.adapter_card")),
        rows: vec![
            ("app.settings.status.net.interface", interface_name(link)),
            ("app.settings.status.net.mac", mac(link)),
            ("app.settings.status.net.airplane", yes_no(s.airplane)),
        ],
    });
    Some(groups)
}

/// Rows of the Wi-Fi page (every card of [`wifi_groups`] in order).
pub fn wifi_rows(s: &NetState) -> Option<Vec<(&'static str, Label)>> {
    wifi_groups(s).map(flat)
}

/// Rows of the Bluetooth page.
pub fn bluetooth_rows(s: &BluetoothState) -> Vec<(&'static str, Label)> {
    vec![
        ("app.settings.status.bt.present", yes_no(s.present)),
        ("app.settings.status.bt.on", yes_no(s.on)),
        (
            "app.settings.status.bt.connected",
            Label::data(&s.connected.to_string()),
        ),
        ("app.settings.status.bt.scanning", yes_no(s.scanning)),
    ]
}

/// Rows of the Sound page.
pub fn sound_rows(s: &AudioState) -> Vec<(&'static str, Label)> {
    let output = if s.output_name.is_empty() {
        k("app.settings.status.none")
    } else {
        Label::data(&s.output_name)
    };
    vec![
        ("app.settings.status.sound.present", yes_no(s.present)),
        ("app.settings.status.sound.output", output),
        (
            "app.settings.status.sound.volume",
            percent(s.volume_percent),
        ),
        ("app.settings.status.sound.muted", yes_no(s.muted)),
    ]
}

/// Builds the page of `kind`.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId, kind: StatusKind) -> Result<(), UiError> {
    let area = AREAS.get(cx.state.area).copied().unwrap_or(AREAS[0]);
    title(cx, content, k(&area.label_key()))?;
    let st = &cx.state.status;
    // Wi-Fi and Network read the same service, each page its own interface
    if let (StatusKind::Network, "wifi", Some(net), None) = (kind, area.id, &st.net, &st.error) {
        if wifi_rows(net).is_none() {
            let bar = InfoBar::new(Tone::Info, k("app.settings.status.net.no_wifi_adapter"))
                .message(k("app.settings.status.net.no_wifi_adapter.detail"));
            cx.ui.add(content, bar)?;
            return Ok(());
        }
    }
    let groups = match kind {
        StatusKind::Network if area.id == "wifi" => st.net.as_ref().and_then(wifi_groups),
        StatusKind::Network => st.net.as_ref().map(net_groups),
        StatusKind::Bluetooth => st
            .bluetooth
            .as_ref()
            .map(|b| vec![Group::plain(bluetooth_rows(b))]),
        StatusKind::Sound => st
            .audio
            .as_ref()
            .map(|a| vec![Group::plain(sound_rows(a))]),
    };
    let (Some(groups), None) = (groups, &st.error) else {
        let error = st
            .error
            .clone()
            .unwrap_or_else(|| ultar_bus::Text::key("app.settings.error.unavailable"));
        let bar = InfoBar::new(Tone::Warning, k("app.settings.status.unavailable"))
            .message(label(&error, cx.tr));
        cx.ui.add(content, bar)?;
        return Ok(());
    };
    for group in groups {
        // every interface its own card with its name on it
        let card = match group.title {
            Some(title) => super::section(cx.ui, content, Sizing::AUTO, title, None)?.0,
            None => cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?,
        };
        for (key, value) in group.rows {
            let row = cx.ui.add(card, Row::new(k(key)))?;
            cx.ui
                .add(row, Text::new(value).color(ColorRole::TextMuted))?;
        }
    }
    if kind == StatusKind::Bluetooth {
        super::bluetooth::build(cx, content)?;
    }
    Ok(())
}
