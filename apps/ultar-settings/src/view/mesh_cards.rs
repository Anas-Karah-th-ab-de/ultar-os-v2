//! The devices of Settings › Mesh as cards (UI plan §3.4 "Verbund"): this device first and
//! marked as such (with the folder for received files), then each paired device with its state, what it may do here as labels,
//! and "end-to-end encrypted" only where the mesh proves it. The switches of the labels
//! are on the device's page. Device names are data from the network.

use super::mesh::{grant_word, kind_icon, kind_label, name};
use super::{k, section, Cx};
use crate::action::Act;
use crate::state::mesh::end_to_end;
use ultar_bus::messages::mesh::{Grant, MeshState, Peer, RefusalReason, Refused, RelayState};
use ultar_bus::messages::mesh_received::inbox_folders;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::text::plain_name;
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Badge, Button, ButtonVariant, Card, Label, List, ListItem, Row, Text, Tone,
};

/// Most paired devices shown as cards.
pub const MAX_CARDS: usize = 24;

/// The rights a card names, in the order of the plan (files, clipboard, calls, view,
/// control, computing power, the helper's model); the others are on the device's page.
pub const LABELS: [Grant; 7] = [
    Grant::Files,
    Grant::Clipboard,
    Grant::Call,
    Grant::View,
    Grant::Control,
    Grant::Compute,
    Grant::Model,
];

/// The labels of a device: its state, the proven encryption, then what it may do here.
pub fn labels(peer: &Peer) -> Vec<(String, Tone)> {
    let state = if peer.reachable {
        ("app.settings.mesh.state.connected", Tone::Success)
    } else {
        ("app.settings.mesh.state.away", Tone::Neutral)
    };
    let mut out = vec![(state.0.to_owned(), state.1)];
    if end_to_end(peer) {
        out.push(("app.settings.mesh.e2e".to_owned(), Tone::Success));
    }
    for grant in LABELS {
        if peer.grants().contains(&grant) {
            let key = format!("app.settings.mesh.label.{}", grant_word(grant));
            out.push((key, Tone::Neutral));
        }
    }
    out
}

fn badges(cx: &mut Cx<'_>, card: NodeId, all: Vec<(String, Tone)>) -> Result<(), UiError> {
    let flex = Flex::row()
        .cross(CrossAlign::Center)
        .gap(Space::S8)
        .padding(ultar_ui::layout::Padding::symmetric(Space::S16, Space::S8))
        .wrap();
    let row = cx.ui.add(card, flex)?;
    for (key, tone) in all {
        cx.ui.add(row, Badge::new(k(&key)).tone(tone))?;
    }
    Ok(())
}

/// This device: its name, the mark "this device", its id with Copy, and the folder for
/// received files with Change (when this device's mesh offers the choice).
pub(crate) fn this_device(
    cx: &mut Cx<'_>,
    content: NodeId,
    mesh: &MeshState,
) -> Result<(), UiError> {
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    let row = cx.ui.add(card, Row::new(name(&mesh.name)))?;
    let mark = Badge::new(k("app.settings.mesh.this")).tone(Tone::Accent);
    cx.ui.add(row, mark)?;
    let inbox = cx.state.status.mesh.inbox.clone();
    let mut id = Row::new(k("app.settings.mesh.id")).sublabel(Label::data(&mesh.id));
    if inbox.is_none() {
        id = id.last();
    }
    let row = cx.ui.add(card, id)?;
    let copy = Button::new(k("app.settings.mesh.copy")).icon(IconId::Copy);
    cx.act(row, copy, Act::MeshCopy)?;
    match inbox {
        Some(place) => inbox_row(cx, card, &place),
        None => Ok(()),
    }
}

/// The folder a received file goes to as the person reads it: the name of the area and the
/// folders below it ("Documents › From the phone"); the downloads for the empty place.
pub fn inbox_text(place: &str, tr: &ultar_i18n::Translator) -> String {
    if place.is_empty() {
        return tr.t("app.settings.place.downloads").into_owned();
    }
    let Some((area, folders)) = inbox_folders(place) else {
        return place.to_owned();
    };
    let key = format!("app.settings.place.{area}");
    let area = if tr.has(&key) {
        tr.t(&key).into_owned()
    } else {
        area
    };
    let folders = folders.iter().map(|f| plain_name(f).into_owned());
    std::iter::once(area)
        .chain(folders)
        .collect::<Vec<_>>()
        .join(" › ")
}

/// The row of the folder for received files: where they go now and Change, which opens
/// Files as the picker (as the place rows of the other pages).
fn inbox_row(cx: &mut Cx<'_>, card: NodeId, place: &str) -> Result<(), UiError> {
    let row = Row::new(k("app.settings.mesh.inbox"))
        .sublabel(k("app.settings.mesh.inbox.sub"))
        .last();
    let row = cx.ui.add(card, row)?;
    let line = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let line = cx.ui.add(row, line)?;
    let shown = Label::data(&inbox_text(place, cx.tr));
    cx.ui
        .add(line, Text::new(shown).color(ColorRole::TextMuted))?;
    let change = Button::new(k("app.settings.mesh.inbox.change"));
    cx.act(line, change, Act::MeshInbox).map(|_| ())
}

/// The paired devices, one card each; a card opens the device's page.
pub(crate) fn paired(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let peers: Vec<Peer> = cx.state.status.mesh.paired().into_iter().cloned().collect();
    let (card, header) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.mesh.paired"),
        Some(k("app.settings.mesh.paired.sub")),
    )?;
    let pair = Button::new(k("app.settings.mesh.pair")).variant(ButtonVariant::Primary);
    cx.act(header, pair, Act::MeshPair)?;
    // (one that is refused was paired: its card says why, also when it is the only one)
    if peers.is_empty() && cx.state.status.mesh.refused().is_empty() {
        let row = cx
            .ui
            .add(card, Row::new(k("app.settings.mesh.none")).last())?;
        return super::muted(cx.ui, row, k("app.settings.mesh.none.sub")).map(|_| ());
    }
    for (i, p) in peers.iter().take(MAX_CARDS).enumerate() {
        let one = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
        let list = cx.ui.add(one, List::new().name(name(&p.name)))?;
        let kind = kind_label(cx, p.kind);
        let relayed = p.reachable && cx.state.status.mesh.is_relayed(&p.id);
        let sub = if relayed {
            Label::key_with("app.settings.mesh.relayed.sub", &[("kind", &kind)])
        } else {
            Label::data(&kind)
        };
        let item = ListItem::new(name(&p.name))
            .icon(kind_icon(p.kind))
            .sublabel(sub)
            .chevron();
        cx.act(list, item, Act::MeshDevice(i))?;
        let mut all = labels(p);
        if relayed {
            // after "connected": the way it is connected (board *SettingsMeshReason*)
            all.insert(1, ("app.settings.mesh.relayed".to_owned(), Tone::Info));
        }
        badges(cx, one, all)?;
    }
    refused(cx, content)
}

/// The paired devices the mesh refused (board *SettingsMeshReason*, OFFEN-PLAN 6.3c): the
/// reason the mesh names instead of "not paired", "Pair again" – a new code, nothing else
/// changes – while the device is in reach, and "Remove", which asks as the device's page does.
fn refused(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let mesh = &cx.state.status.mesh;
    let refused: Vec<(Peer, Refused, Option<usize>)> = mesh
        .refused()
        .into_iter()
        .map(|(p, why, place)| (p.clone(), why.clone(), place))
        .collect();
    for (n, (p, why, place)) in refused.into_iter().take(MAX_CARDS).enumerate() {
        let one = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
        let row = Row::new(name(&p.name)).sublabel(reason(&why)).last();
        let row = cx.ui.add(one, row)?;
        let line = cx
            .ui
            .add(row, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
        let badge = Badge::new(k("app.settings.mesh.refused")).tone(Tone::Danger);
        cx.ui.add(line, badge)?;
        if let Some(i) = place {
            let again = Button::new(k("app.settings.mesh.refused.pair"));
            let again = cx.act(line, again, Act::MeshNearPair(i))?;
            let who = Label::key_seen("app.settings.mesh.refused.pair.name", &[("name", &p.name)]);
            cx.ui.set_accessible_name(again, Some(who))?;
        } else {
            let away = Text::new(k("app.settings.mesh.refused.away")).color(ColorRole::TextMuted);
            cx.ui.add(line, away)?;
        }
        let gone = Button::new(k("app.settings.mesh.refused.remove")).variant(ButtonVariant::Quiet);
        let gone = cx.act(line, gone, Act::MeshForget(n))?;
        let who = Label::key_seen(
            "app.settings.mesh.refused.remove.name",
            &[("name", &p.name)],
        );
        cx.ui.set_accessible_name(gone, Some(who))?;
    }
    Ok(())
}

/// The words for why the mesh refused a device (the days since an ended binding included).
pub fn reason(why: &Refused) -> Label {
    match why.reason {
        RefusalReason::Expired => {
            Label::key_count("app.settings.mesh.refused.expired", "days", why.days.into())
        }
        RefusalReason::Withdrawn => k("app.settings.mesh.refused.withdrawn"),
        RefusalReason::OtherDevice => k("app.settings.mesh.refused.other_device"),
        RefusalReason::Signature => k("app.settings.mesh.refused.signature"),
    }
}

/// The row of the relay (the way to devices in other networks) under the switch: its state
/// in words and as a label. The relay sees that two devices talk, never what they say.
pub(crate) fn relay_row(cx: &mut Cx<'_>, card: NodeId, relay: RelayState) -> Result<(), UiError> {
    let (word, tone) = match relay {
        RelayState::Online => ("online", Tone::Success),
        RelayState::Offline | RelayState::None => ("offline", Tone::Neutral),
        RelayState::NoToken => ("no_token", Tone::Warning),
        RelayState::NoBinding => ("no_binding", Tone::Warning),
        RelayState::TokenRefused => ("token_refused", Tone::Danger),
        RelayState::BindingRefused => ("binding_refused", Tone::Danger),
    };
    let row = Row::new(k("app.settings.mesh.relay"))
        .sublabel(k(&format!("app.settings.mesh.relay.{word}.sub")))
        .last();
    let row = cx.ui.add(card, row)?;
    let badge = Badge::new(k(&format!("app.settings.mesh.relay.{word}"))).tone(tone);
    cx.ui.add(row, badge).map(|_| ())
}

/// The label on top of a device's page: "end-to-end encrypted" where the mesh proves it
/// (the state is the line above it); nothing otherwise.
pub(crate) fn device_head(cx: &mut Cx<'_>, content: NodeId, peer: &Peer) -> Result<(), UiError> {
    if !end_to_end(peer) {
        return Ok(());
    }
    let row = Flex::row().cross(CrossAlign::Center).gap(Space::S8);
    let row = cx.ui.add(content, row)?;
    let e2e = Badge::new(k("app.settings.mesh.e2e")).tone(Tone::Success);
    cx.ui.add(row, e2e).map(|_| ())
}
