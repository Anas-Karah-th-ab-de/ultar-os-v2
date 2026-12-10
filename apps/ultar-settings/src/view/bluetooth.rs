//! Settings › Bluetooth: the radio switch on top (as the Wi-Fi page's; a hardware switch that
//! keeps the radio off is only said), the service's state, and while the radio is on the
//! devices part: the search switch in a row with its label (under it what the search is
//! doing), a busy bar while the service searches, the paired and found devices (named and
//! nearer ones first, a nameless one by its address) –
//! a click pairs a found one (the system dialog asks), connects a paired one, disconnects a
//! connected one; a paired one has "Remove" – and, after a search without result, "no
//! devices found". Device names are data from the air.

use super::{k, Cx};
use crate::action::Act;
use ultar_bus::messages::bluetooth::{BluetoothState, Device, PairPhase};
use ultar_ui::icon::IconId;
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Card, IconButton, Label, List, ListItem, Progress, Row, Switch, Text};

/// Most devices shown.
pub const MAX_SHOWN: usize = 24;
/// Longest name shown (characters).
const MAX_NAME: usize = 48;

/// The devices in the order shown: paired and connected first, then named before nameless,
/// then the stronger signal; the id keeps the order stable.
pub fn order(devices: &[Device]) -> Vec<&Device> {
    let mut v: Vec<&Device> = devices.iter().collect();
    v.sort_by_key(|d| {
        (
            !d.paired,
            !d.connected,
            d.name.trim().is_empty(),
            std::cmp::Reverse(d.rssi.unwrap_or(i8::MIN)),
            d.id.clone(),
        )
    });
    v.truncate(MAX_SHOWN);
    v
}

fn name(d: &Device) -> String {
    let n = d.name.trim();
    if n.is_empty() {
        d.id.clone()
    } else {
        n.chars().take(MAX_NAME).collect()
    }
}

/// The line under a device: pairing, failed, connected, paired or found.
fn state_key(bt: &BluetoothState, d: &Device) -> &'static str {
    let pairing = bt
        .pairing
        .as_ref()
        .filter(|p| p.id == d.id)
        .map(|p| p.phase);
    match (pairing, d.connected, d.paired) {
        (Some(PairPhase::Running), ..) => "app.settings.bt.pairing",
        (Some(PairPhase::Failed), ..) => "app.settings.bt.failed",
        (_, true, _) => "app.settings.bt.connected",
        (_, false, true) => "app.settings.bt.paired",
        _ => "app.settings.bt.found",
    }
}

/// The page below its title and state line: the radio, the service's state (whether it is on
/// says the switch), and the devices while the radio is on.
pub(crate) fn page(cx: &mut Cx<'_>, content: NodeId, bt: &BluetoothState) -> Result<(), UiError> {
    if bt.present {
        radio(cx, content, bt)?;
    }
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    for (key, value) in super::status::bluetooth_rows(bt) {
        if bt.present && key == "app.settings.status.bt.on" {
            continue;
        }
        let row = cx.ui.add(card, Row::new(k(key)))?;
        cx.ui
            .add(row, Text::new(value).color(ColorRole::TextMuted))?;
    }
    if bt.on {
        build(cx, content)?;
    }
    Ok(())
}

/// The radio: a switch, or (blocked by a hardware switch) only the reason.
fn radio(cx: &mut Cx<'_>, content: NodeId, bt: &BluetoothState) -> Result<(), UiError> {
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    let sub = match (bt.switch_off, bt.on) {
        (true, _) => "app.settings.bt.blocked",
        (false, false) => "app.settings.bt.off",
        (false, true) => "app.settings.bt.on",
    };
    let row = Row::new(k("app.settings.bt.radio")).sublabel(k(sub));
    let row = cx.ui.add(card, row.last())?;
    if !bt.switch_off {
        let switch = Switch::new(k("app.settings.bt.radio"), bt.on);
        cx.act(row, switch, Act::BtRadio)?;
    }
    Ok(())
}

/// The devices part of the Bluetooth page.
fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let st = &cx.state.status;
    let Some(bt) = st.bluetooth.clone().filter(|b| b.devices_supported) else {
        return Ok(());
    };
    let devices: Vec<Device> = order(&cx.state.status.bt_devices.0)
        .into_iter()
        .cloned()
        .collect();
    // what the search is doing, under the switch's label: searching, nothing found after a
    // search, or how to start
    let note = match (bt.scanning, devices.is_empty()) {
        (true, _) => Some("app.settings.bt.searching"),
        (false, true) if cx.state.status.bt_searched => Some("app.settings.bt.not_found"),
        (false, true) => Some("app.settings.bt.hint"),
        (false, false) => None,
    };
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    let mut row = Row::new(k("app.settings.bt.search"));
    if let Some(key) = note {
        row = row.sublabel(k(key));
    }
    if devices.is_empty() && !bt.scanning {
        row = row.last();
    }
    let row = cx.ui.add(card, row)?;
    cx.act(
        row,
        Switch::new(k("app.settings.bt.search"), bt.scanning),
        Act::BtScan,
    )?;
    if bt.scanning {
        cx.ui
            .add(card, Progress::new(k("app.settings.bt.searching")))?;
    }
    if devices.is_empty() {
        return Ok(());
    }
    let list = cx
        .ui
        .add(card, List::new().name(k("app.settings.bt.devices")))?;
    for (i, d) in devices.iter().enumerate() {
        let item = ListItem::new(Label::data(&name(d))).sublabel(k(state_key(&bt, d)));
        let item = cx.act(list, item, Act::BtPair(i))?;
        if d.paired {
            let what = Label::key_with("app.settings.bt.forget", &[("name", &name(d))]);
            cx.act(item, IconButton::new(IconId::Bin, what), Act::BtForget(i))?;
        }
    }
    Ok(())
}
