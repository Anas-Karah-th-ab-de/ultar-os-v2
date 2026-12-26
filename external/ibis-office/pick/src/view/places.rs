//! The granted areas: a navigation list at the start side (in Arabic: on the right), or one
//! select above the folder in a narrow window.

use super::{place_label, Built, SIDEBAR};
use crate::action::Target;
use crate::state::State;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{Flex, Padding, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{BarEdge, Card, Label, List, ListItem, Select};

/// The icon of the area called `name`.
fn icon(name: &str) -> IconId {
    match name {
        "documents" => IconId::PlaceDocuments,
        "downloads" => IconId::PlaceDownloads,
        "media-pictures" => IconId::PlacePictures,
        "media-music" => IconId::PlaceMusic,
        "media-videos" => IconId::Video,
        "desktop" => IconId::Monitor,
        "home" => IconId::Home,
        "share" => IconId::Sharing,
        crate::state::DRIVES => IconId::Usb,
        _ => IconId::KindFolder,
    }
}

/// The list of places beside the folder.
pub fn sidebar(ui: &mut Ui, b: &mut Built, root: NodeId, s: &State) -> Result<(), UiError> {
    let flex = Flex::column()
        .padding(Padding::all(Space::S12))
        .gap(Space::S4);
    let nav = ui.add_sized(
        root,
        Card::bar(BarEdge::End).flex(flex),
        Sizing::width(SIDEBAR),
    )?;
    let list = ui.add_sized(
        nav,
        List::navigation().name(Label::key("office-pick.places")),
        Sizing::grow(1),
    )?;
    for (i, name) in s.places.iter().enumerate() {
        let mut item = ListItem::new(place_label(name)).icon(icon(name));
        if s.folder.as_ref().is_some_and(|f| f.root == i) {
            item = item.selected();
        }
        let id = ui.add(list, item)?;
        b.mark(id, Target::Place(i));
    }
    Ok(())
}

/// The places as one select (narrow windows).
pub fn select(ui: &mut Ui, b: &mut Built, parent: NodeId, s: &State) -> Result<(), UiError> {
    if s.places.is_empty() {
        return Ok(());
    }
    let options = s.places.iter().map(|n| place_label(n)).collect();
    let chosen = s.folder.as_ref().map_or(0, |f| f.root);
    let select = Select::new(Label::key("office-pick.places"), options).selected(chosen);
    let id = ui.add(parent, select)?;
    b.mark(id, Target::Places);
    Ok(())
}
