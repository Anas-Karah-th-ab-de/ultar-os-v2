//! The devices of Settings › Mesh as cards (UI plan §3.4 "Verbund"): this device first and
//! marked as such, then each paired device with its state, what it may do here as labels,
//! and "end-to-end encrypted" only where the mesh proves it. The switches of the labels
//! are on the device's page. Device names are data from the network.

use super::mesh::{grant_word, kind_icon, kind_label, name};
use super::{k, section, Cx};
use crate::action::Act;
use crate::state::mesh::end_to_end;
use ultar_bus::messages::mesh::{Grant, MeshState, Peer};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Badge, Button, ButtonVariant, Card, Label, List, ListItem, Row, Tone};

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

/// This device: its name, the mark "this device", its id with Copy.
pub(crate) fn this_device(
    cx: &mut Cx<'_>,
    content: NodeId,
    mesh: &MeshState,
) -> Result<(), UiError> {
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    let row = cx.ui.add(card, Row::new(name(&mesh.name)))?;
    let mark = Badge::new(k("app.settings.mesh.this")).tone(Tone::Accent);
    cx.ui.add(row, mark)?;
    let id = Row::new(k("app.settings.mesh.id"))
        .sublabel(Label::data(&mesh.id))
        .last();
    let row = cx.ui.add(card, id)?;
    let copy = Button::new(k("app.settings.mesh.copy")).icon(IconId::Copy);
    cx.act(row, copy, Act::MeshCopy).map(|_| ())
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
    if peers.is_empty() {
        let row = cx
            .ui
            .add(card, Row::new(k("app.settings.mesh.none")).last())?;
        return super::muted(cx.ui, row, k("app.settings.mesh.none.sub")).map(|_| ());
    }
    for (i, p) in peers.iter().take(MAX_CARDS).enumerate() {
        let one = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
        let list = cx.ui.add(one, List::new().name(name(&p.name)))?;
        let kind = kind_label(cx, p.kind);
        let item = ListItem::new(name(&p.name))
            .icon(kind_icon(p.kind))
            .sublabel(Label::data(&kind))
            .chevron();
        cx.act(list, item, Act::MeshDevice(i))?;
        badges(cx, one, labels(p))?;
    }
    Ok(())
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
