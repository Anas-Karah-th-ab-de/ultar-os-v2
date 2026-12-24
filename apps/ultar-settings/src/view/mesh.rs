//! Settings › Mesh (boards *SettingsMesh*, *MeshDevice*; docs/archiv/ui/mesh.md §2.1, §2.3): the
//! switch, this device and the paired devices as cards (`mesh_cards`), the devices in
//! reach, and the page of one paired device with its grants. Device names are data from the network.

use super::{k, muted, section, title, Cx};
use crate::action::Act;
use crate::i18n::label;
use crate::state::mesh::GRANTS;
use ultar_bus::messages::mesh::{DeviceKind, Grant, Peer};
use ultar_ui::icon::IconId;
use ultar_ui::layout::Sizing;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, InfoBar, Label, List, ListItem, Row, Switch, Text, Tone,
};

/// Most devices shown in one list.
pub const MAX_SHOWN: usize = 24;
/// Longest device name shown (characters).
const MAX_NAME: usize = 48;

/// The word of a kind of device (key suffix).
pub fn kind_word(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Phone => "phone",
        DeviceKind::Tablet => "tablet",
        DeviceKind::Desktop => "desktop",
        DeviceKind::Server => "server",
        DeviceKind::Board => "board",
        DeviceKind::Tv => "tv",
        DeviceKind::Speaker => "speaker",
        DeviceKind::Other => "other",
    }
}

pub(crate) fn kind_icon(kind: DeviceKind) -> IconId {
    match kind {
        DeviceKind::Phone | DeviceKind::Tablet => IconId::Phone,
        DeviceKind::Server | DeviceKind::Board => IconId::Server,
        DeviceKind::Tv => IconId::Monitor,
        DeviceKind::Speaker => IconId::Speaker,
        DeviceKind::Desktop | DeviceKind::Other => IconId::Device,
    }
}

/// The word of a grant (key suffix).
pub fn grant_word(grant: Grant) -> &'static str {
    match grant {
        Grant::Handoff => "handoff",
        Grant::Files => "files",
        Grant::Clipboard => "clipboard",
        Grant::View => "view",
        Grant::Control => "control",
        Grant::Audio => "audio",
        Grant::Compute => "compute",
        Grant::Model => "model",
        Grant::Call => "call",
    }
}

pub(crate) fn name(text: &str) -> Label {
    let shown: String = text.trim().chars().take(MAX_NAME).collect();
    Label::data(&shown)
}

pub(crate) fn kind_label(cx: &Cx<'_>, kind: DeviceKind) -> String {
    let key = format!("app.settings.mesh.kind.{}", kind_word(kind));
    k(&key).resolve(cx.tr).into_owned()
}

fn unavailable(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let error = cx.state.status.mesh.error.clone();
    let error = error.unwrap_or_else(|| ultar_bus::Text::key("app.settings.error.unavailable"));
    let bar = InfoBar::new(Tone::Warning, k("app.settings.mesh.unavailable"))
        .message(label(&error, cx.tr));
    cx.ui.add(content, bar).map(|_| ())
}

fn near(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let mesh = &cx.state.status.mesh;
    // the place in `near()` is the action's argument; the refused ones show with the paired
    let peers: Vec<(usize, Peer)> = mesh
        .near()
        .into_iter()
        .enumerate()
        .filter(|(_, p)| !mesh.is_refused(p))
        .map(|(i, p)| (i, p.clone()))
        .collect();
    if peers.is_empty() {
        return Ok(());
    }
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.mesh.near"),
        Some(k("app.settings.mesh.near.sub")),
    )?;
    let list = cx
        .ui
        .add(card, List::new().name(k("app.settings.mesh.near")))?;
    for (i, p) in peers.iter().take(MAX_SHOWN) {
        let i = *i;
        let kind = kind_label(cx, p.kind);
        let item = ListItem::new(name(&p.name))
            .icon(kind_icon(p.kind))
            .sublabel(Label::key_with(
                "app.settings.mesh.near.pair",
                &[("kind", &kind)],
            ));
        cx.act(list, item, Act::MeshNearPair(i))?;
    }
    Ok(())
}

/// A pairing read from a QR code waits for its device (or for the mesh to be switched on).
fn waiting(cx: &mut Cx<'_>, content: NodeId, enabled: bool) -> Result<(), UiError> {
    if cx.state.status.mesh.offer.is_none() {
        return Ok(());
    }
    let key = if enabled {
        "app.settings.mesh.scan.waiting"
    } else {
        "app.settings.mesh.scan.off"
    };
    cx.ui
        .add(content, InfoBar::new(Tone::Info, k(key)))
        .map(|_| ())
}

/// The page.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    title(cx, content, k("app.settings.area.mesh"))?;
    let Some(mesh) = cx.state.status.mesh.state.clone() else {
        return unavailable(cx, content);
    };
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    let relay = cx.state.status.mesh.relay_state().filter(|_| mesh.enabled);
    let mut row = Row::new(k("app.settings.area.mesh")).sublabel(k("app.settings.mesh.toggle.sub"));
    if relay.is_none() {
        row = row.last();
    }
    let row = cx.ui.add(card, row)?;
    let switch = Switch::new(k("app.settings.area.mesh"), mesh.enabled);
    cx.act(row, switch, Act::MeshToggle)?;
    if let Some(relay) = relay {
        super::mesh_cards::relay_row(cx, card, relay)?;
    }
    waiting(cx, content, mesh.enabled)?;
    if !mesh.enabled {
        return muted(cx.ui, content, k("app.settings.mesh.off")).map(|_| ());
    }
    super::mesh_cards::this_device(cx, content, &mesh)?;
    super::mesh_cards::paired(cx, content)?;
    near(cx, content)
}

/// The page of the open paired device.
pub(crate) fn device(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let Some(peer) = cx.state.status.mesh.open().cloned() else {
        return build(cx, content);
    };
    let head = cx.ui.add(
        content,
        ultar_ui::layout::Flex::row().gap(ultar_ui::tokens::Space::S8),
    )?;
    let back = Button::new(k("app.settings.mesh.back")).icon(IconId::Back);
    cx.act(head, back, Act::MeshBack)?;
    cx.ui.add(
        content,
        Text::new(name(&peer.name)).spec(super::spec::page_title()),
    )?;
    let kind = kind_label(cx, peer.kind);
    let state = if peer.reachable {
        "app.settings.mesh.peer.connected"
    } else {
        "app.settings.mesh.peer.away"
    };
    muted(cx.ui, content, Label::key_with(state, &[("kind", &kind)]))?;
    super::mesh_cards::device_head(cx, content, &peer)?;
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.mesh.grants"),
        Some(k("app.settings.mesh.grants.sub")),
    )?;
    for (i, grant) in GRANTS.iter().enumerate() {
        let key = format!("app.settings.mesh.grant.{}", grant_word(*grant));
        let mut row = Row::new(k(&key)).sublabel(k(&format!("{key}.sub")));
        if i + 1 == GRANTS.len() {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        let on = peer.grants().contains(grant);
        cx.act(row, Switch::new(k(&key), on), Act::MeshGrant(i))?;
    }
    let unpair = Button::new(k("app.settings.mesh.unpair")).variant(ButtonVariant::Danger);
    cx.act_sized(content, unpair, Sizing::AUTO, Act::MeshUnpair)
        .map(|_| ())
}
