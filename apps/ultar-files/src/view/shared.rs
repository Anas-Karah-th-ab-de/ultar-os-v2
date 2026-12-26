//! The page "Shared folders" (`files.shared`) and the menu "Share with ▸" (OFFEN-PLAN 9.3, 9.5):
//! what the person gave an app or a paired device, since when, and how it ends. Drafts of wave 4
//! (`design/entwuerfe`: SharedFolders, CompactSharedFolders, ShareWith); the owner's approval is
//! outstanding.

use super::overview::{heading, loc_icon, muted, page, where_of};
use super::{items, Built};
use crate::action::{Command, Target};
use crate::fs::AreaId;
use crate::model::State;
use crate::outer::{
    app_name, kind_icon, share_loc, shared_with, SHARE_APP, SHARE_DEVICE, SHARE_PAGE,
};
use crate::service::Share;
use ultar_bus::messages::launcher::{TARGET_APP, TARGET_DEVICE};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding};
use ultar_ui::text::plain_name;
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, Card, EmptyState, IconButton, Label, List, ListItem, Menu, MenuItem, MAX_MENU_ITEMS,
};

/// The two parts of the page: whose shares, title, what sharing means there.
const PARTS: [(&str, &str, &str); 2] = [
    (TARGET_APP, "files.shared.apps", "files.shared.apps.hint"),
    (
        TARGET_DEVICE,
        "files.shared.devices",
        "files.shared.devices.hint",
    ),
];

/// The page: the shares for apps and those for the person's devices.
pub fn build(ui: &mut Ui, b: &mut Built, main: NodeId, s: &State) -> Result<(), UiError> {
    let shares = &s.outside.outer.shares;
    if shares.is_empty() {
        return none(ui, b, main, s);
    }
    let body = page(ui, main)?;
    heading(ui, body, Label::key("files.shared"))?;
    muted(ui, body, Label::key("files.shared.hint"))?;
    for (whose, title, hint) in PARTS {
        let of = |(_, x): &(usize, &Share)| x.target.starts_with(whose);
        let own: Vec<(usize, &Share)> = shares.iter().enumerate().filter(of).collect();
        if own.is_empty() {
            continue;
        }
        let part = ui.add(body, Flex::column().gap(Space::S8))?;
        heading(ui, part, Label::key(title))?;
        muted(ui, part, Label::key(hint))?;
        let card = Card::new().flex(Flex::column().padding(Padding::all(Space::S4)));
        let card = ui.add(part, card)?;
        let list = ui.add(card, List::navigation().name(Label::key(title)))?;
        for share in own {
            row(ui, b, list, s, share)?;
        }
    }
    Ok(())
}

/// Nothing is shared: how it is done, and the way to a folder to begin with.
fn none(ui: &mut Ui, b: &mut Built, main: NodeId, s: &State) -> Result<(), UiError> {
    let empty = EmptyState::new(IconId::Sharing, Label::key("files.shared.none"))
        .message(Label::key("files.shared.none.hint"));
    let empty = super::nothing(ui, main, empty)?;
    if let Some(i) = s.places.iter().position(|a| *a == AreaId::Documents) {
        let go = Button::new(Label::key("files.shared.start")).icon(IconId::PlaceDocuments);
        let go = ui.add(empty, go)?;
        b.mark(go, Target::Place(i));
    }
    Ok(())
}

/// One share: the item, who gets it, where it lies and since when; "Copy again" for an app's
/// copy, "Stop".
fn row(
    ui: &mut Ui,
    b: &mut Built,
    list: NodeId,
    s: &State,
    (i, share): (usize, &Share),
) -> Result<(), UiError> {
    let loc = share_loc(share);
    let name = (loc.as_ref().and_then(|l| l.name().map(str::to_owned)))
        .unwrap_or_else(|| crate::uri::name_of(&share.place));
    let name = plain_name(&name);
    let to = target_name(ui, s, &share.target);
    let gone = s.outside.outer.gone.contains(&share.id);
    let sub = if gone {
        Label::key_with("files.shared.gone", &[("target", &to)])
    } else {
        let place = loc.as_ref().map_or(String::new(), |l| where_of(ui, s, l));
        let since = items::date(share.since, s.outside.date_order, ui.translator());
        let args = [("target", &*to), ("place", &*place), ("date", &*since)];
        Label::key_with("files.shared.row", &args)
    };
    let icon = loc.map_or(IconId::KindFolder, |l| loc_icon(&l, share.folder));
    let item = ListItem::new(Label::data(&name)).icon(icon).sublabel(sub);
    let id = ui.add(list, item)?;
    b.mark(id, Target::Share(i));
    let end = ui.add(id, Flex::row().gap(Space::S4).cross(CrossAlign::Center))?;
    let words = [("name", &*name), ("target", &*to)];
    if share.target.starts_with(TARGET_APP) && !gone {
        let label = Label::key_with("files.shared.again", &words);
        let again = ui.add(end, IconButton::new(IconId::Reload, label))?;
        b.mark(again, Target::ShareAgain(i));
    }
    let stop = ui.add(end, Button::new(Label::key("files.shared.stop")))?;
    let label = Label::key_with("files.shared.stop.name", &words);
    ui.set_accessible_name(stop, Some(label))?;
    b.mark(stop, Target::Unshare(i));
    Ok(())
}

/// Who a share is for, in words: the app's or the device's name. A device that was unpaired since,
/// or one of a mesh that is off, has none any more; its id says nothing to a person.
fn target_name(ui: &Ui, s: &State, target: &str) -> String {
    if let Some(app) = target.strip_prefix(TARGET_APP) {
        return app_name(app);
    }
    let id = target.strip_prefix(TARGET_DEVICE).unwrap_or(target);
    let device = s.outside.devices.iter().find(|d| d.id == id);
    let away = Label::key("files.shared.device.away");
    let away = || away.resolve(ui.translator()).into_owned();
    device.map_or_else(away, |d| d.name.clone())
}

/// "Share with ▸": the apps of the separated areas and the paired devices, ticked where the item
/// is shared already (chosen again, the share ends), and the way to all shares; `None` when the
/// selection cannot be shared or there is nobody to share with.
pub fn entry(s: &State) -> Option<MenuItem> {
    let loc = crate::outer::shareable(s)?;
    let on = |target: String| shared_with(s, &loc, &target).is_some();
    let areas = s.outside.outer.areas.iter().zip(0u32..);
    let mut items: Vec<MenuItem> = areas
        .map(|(a, i)| {
            let item = MenuItem::new(SHARE_APP + i, Label::data(&app_name(&a.app)));
            let item = item.icon(kind_icon(a.kind));
            match on(format!("{TARGET_APP}{}", a.app)) {
                true => item.checked(true),
                false => item,
            }
        })
        .collect();
    let first = items.len();
    let devices = s.outside.devices.iter().zip(0u32..);
    items.extend(devices.map(|(d, i)| {
        let item = MenuItem::new(SHARE_DEVICE + i, Label::data(&d.name));
        let item = item.icon(super::device_icon(d.kind));
        match on(format!("{TARGET_DEVICE}{}", d.id)) {
            true => item.checked(true),
            false => item,
        }
    }));
    if items.is_empty() {
        return None;
    }
    if first > 0 && items.len() > first {
        items[first] = items[first].clone().separated();
    }
    items.truncate(MAX_MENU_ITEMS - 1);
    if !s.outside.outer.shares.is_empty() {
        items.push(MenuItem::new(SHARE_PAGE, Label::key("files.share.all")).separated());
    }
    let command = Command::ShareWith;
    Some(MenuItem::new(command.id(), Label::key(command.key())).submenu(Menu::new(items)))
}
