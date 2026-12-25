//! The one bar at the bottom (DESKTOP-SPEC §11, UI plan §3.4): start – trash; centre – the
//! start button, the search button, pinned and running apps (the active one marked, one dot
//! per window); end – input language, the recording marks and the shield, network, sound and
//! battery as one button (quick settings), the clock in two lines (calendar and notifications).
//! Height `size.bar_height`, background `bar`, a hairline on top, inner padding 12; the
//! two side groups are equally wide so that the centre group is centred (CSS `flex: 1`).

use super::{new_ui, Look, Target, View};
use crate::model::apps::BarApp;
use crate::model::drive_name::drive_name;
use crate::model::services::BAR_DRIVES;
use crate::model::signs::Sensor;
use crate::model::Desktop;
use crate::model::Open;
use ultar_i18n::Translator;
use ultar_ui::geom::Size;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::tokens::{size, ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Brick, BrickKind, Button, ButtonVariant, Label, Picture};

/// What the bar shows besides the desktop state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarText {
    /// The time line.
    pub time: String,
    /// The date line.
    pub date: String,
    /// Status icons (network, sound, battery – only what says something).
    pub status: Vec<IconId>,
}

const GAP: Space = Space::S8;
const END_GAP: Space = Space::S4;

fn app_name(tile: &BarApp, tr: &Translator) -> Label {
    let name = tile.app.display_name(tr);
    if tile.windows.is_empty() {
        Label::data(&name)
    } else if tile.waiting().is_some() {
        Label::key_with("desk.bar.waiting", &[("app", &name)])
    } else {
        Label::key_with("desk.bar.running", &[("app", &name)])
    }
}

/// Builds the bar for a screen `width`.
pub fn build(
    d: &Desktop,
    text: &BarText,
    look: Look,
    width: f32,
    tr: &Translator,
) -> Result<View, UiError> {
    let mut ui = new_ui(look, Size::new(width, size::BAR_HEIGHT), tr)?;
    ui.set_background(ColorRole::Bar);
    let root = ui.root();
    ui.add_sized(
        root,
        Brick::new(BrickKind::Rule, Label::data("")),
        Sizing::AUTO,
    )?;
    let row_flex = Flex::row()
        .padding(Padding {
            start: Some(Space::S12),
            end: Some(Space::S12),
            top: None,
            bottom: None,
        })
        .cross(CrossAlign::Center);
    let row = ui.add_sized(root, row_flex, Sizing::grow(1))?;
    let mut view = View::new(ui);
    let tiles = d.bar_apps();
    let centre = group_width(look, width, tr, |view, row| {
        centre_group(view, row, d, &tiles, tr)
    })?;
    let free = (width - 2.0 * Space::S12.points() - centre).max(0.0);
    // the end group (clock, status) keeps its natural width – its texts grow with the
    // language – and the centre gives way only when the half of the free room is too small
    let end = (free / 2.0)
        .max(end_width(d, text, look, width, tr)?)
        .min(free);
    if d.prefs.icons_start {
        // bar.icon_alignment = start: the tiles follow the start group, the rest is free.
        start_group(&mut view, row, d, None, tr)?;
        centre_group(&mut view, row, d, &tiles, tr)?;
        view.ui.add_sized(row, Flex::row(), Sizing::grow(1))?;
    } else {
        start_group(&mut view, row, d, Some(free - end), tr)?;
        centre_group(&mut view, row, d, &tiles, tr)?;
    }
    end_group(&mut view, row, d, text, Sizing::width(end))?;
    Ok(view)
}

/// The natural width of the end group: laid out alone on a bar of the same width.
fn end_width(
    d: &Desktop,
    text: &BarText,
    look: Look,
    width: f32,
    tr: &Translator,
) -> Result<f32, UiError> {
    group_width(look, width, tr, |view, row| {
        end_group(view, row, d, text, Sizing::AUTO)
    })
}

/// The natural width of a group `add` puts into a row of its own (its texts grow with the
/// language): laid out alone on a bar of the same width.
fn group_width(
    look: Look,
    width: f32,
    tr: &Translator,
    add: impl FnOnce(&mut View, NodeId) -> Result<NodeId, UiError>,
) -> Result<f32, UiError> {
    let ui = new_ui(look, Size::new(width, size::BAR_HEIGHT), tr)?;
    let root = ui.root();
    let mut probe = View::new(ui);
    let row = probe.ui.add_sized(root, Flex::row(), Sizing::grow(1))?;
    let group = add(&mut probe, row)?;
    probe.ui.layout();
    Ok(probe.ui.logical_rect(group).map_or(0.0, |r| r.width))
}

/// The trash and the drives (each only while Settings shows it: `bar.show_trash`,
/// `bar.show_volumes`); `side`: the group's fixed width, or its own width.
fn start_group(
    view: &mut View,
    row: NodeId,
    d: &Desktop,
    side: Option<f32>,
    tr: &Translator,
) -> Result<(), UiError> {
    let sizing = side.map_or(Sizing::AUTO, Sizing::width);
    let group = view.ui.add_sized(row, Flex::row().gap(GAP), sizing)?;
    if side.is_none() {
        view.ui
            .add_sized(row, Flex::row(), Sizing::width(GAP.points()))?;
    }
    if !d.prefs.show_trash {
        return if d.prefs.show_volumes {
            drives(view, (group, Sizing::AUTO), d, tr)
        } else {
            Ok(())
        };
    }
    let trash = Brick::new(
        BrickKind::Tile {
            icon: IconId::Bin,
            running: 0,
            active: false,
        },
        Label::key("desk.bar.trash"),
    );
    let id = view.ui.add(group, trash)?;
    view.mark(id, Target::Trash);
    if d.prefs.show_volumes {
        drives(view, (group, Sizing::AUTO), d, tr)?;
    }
    Ok(())
}

/// shell.drive: a tile per mounted removable drive (`volumes.state`); a click opens it in
/// Files, its menu ejects it. With more than [`BAR_DRIVES`] the last tile (shell.more_drives)
/// shows all of them in Files.
/// Adds the tiles of the mounted drives to `group`, each with `sizing` (the dock's tiles
/// follow `dock.size`).
pub(crate) fn drives(
    view: &mut View,
    (group, sizing): (NodeId, Sizing),
    d: &Desktop,
    tr: &Translator,
) -> Result<(), UiError> {
    let drives = d.svc.drives.as_deref().unwrap_or_default();
    // with one more than fit, the last tile stands for the rest
    let own = match drives.len() {
        n if n <= BAR_DRIVES => n,
        _ => BAR_DRIVES - 1,
    };
    for (i, drive) in drives.iter().take(own).enumerate() {
        let tile = Brick::new(
            BrickKind::Tile {
                icon: IconId::Usb,
                running: 0,
                active: false,
            },
            Label::data(&drive_name(drive, tr)),
        );
        let id = view.ui.add_sized(group, tile, sizing)?;
        view.mark(id, Target::Drive(i));
    }
    if drives.len() > own {
        let tile = Brick::new(
            BrickKind::Tile {
                icon: IconId::Disk,
                running: 0,
                active: false,
            },
            Label::key_count("desk.bar.more_drives", "count", (drives.len() - own) as i64),
        );
        let id = view.ui.add_sized(group, tile, sizing)?;
        view.mark(id, Target::MoreDrives);
    }
    Ok(())
}

fn centre_group(
    view: &mut View,
    row: NodeId,
    d: &Desktop,
    tiles: &[BarApp],
    tr: &Translator,
) -> Result<NodeId, UiError> {
    let group = view
        .ui
        .add(row, Flex::row().gap(GAP).cross(CrossAlign::Center))?;
    let start = Brick::new(
        BrickKind::Square {
            picture: Picture::Mark,
            open: matches!(d.open, Open::Start(_)),
        },
        Label::key("desk.bar.start"),
    );
    let id = view.ui.add(group, start)?;
    view.mark(id, Target::Start);
    view.ui
        .set_tooltip(id, Some(Label::key("desk.bar.start_tip")))?;
    // The search is a button with its word: it opens the start surface with the caret in
    // its field.
    let search = Button::new(Label::key("desk.bar.search"))
        .variant(ButtonVariant::Quiet)
        .icon(IconId::Search);
    let id = view.ui.add(group, search)?;
    view.mark(id, Target::Search);
    for (i, tile) in tiles.iter().enumerate() {
        let id = app_tile(view, (group, Sizing::AUTO), d, tile, tr)?;
        view.mark(id, Target::App(i));
    }
    Ok(group)
}

/// Adds the tile of an app (bar or dock): its icon and one dot per window, with the mark of a
/// window that waits behind the one in use; disabled with the reason while the launcher does not
/// answer and the app has no window. `sizing`: its natural size, or the size the dock gives its
/// tiles.
pub(crate) fn app_tile(
    view: &mut View,
    (group, sizing): (NodeId, Sizing),
    d: &Desktop,
    tile: &BarApp,
    tr: &Translator,
) -> Result<NodeId, UiError> {
    let brick = Brick::new(
        BrickKind::Tile {
            icon: tile.app.icon,
            running: tile.windows.len().min(usize::from(u8::MAX)) as u8,
            active: tile.active(),
        },
        app_name(tile, tr),
    )
    .calling(tile.waiting().is_some());
    let id = view.ui.add_sized(group, brick, sizing)?;
    if !d.presence.launcher && tile.windows.is_empty() {
        view.ui.set_disabled(id, true)?;
        view.ui
            .set_tooltip(id, Some(Label::key("desk.reason.no_launcher")))?;
    }
    Ok(id)
}

fn end_group(
    view: &mut View,
    row: NodeId,
    d: &Desktop,
    text: &BarText,
    sizing: Sizing,
) -> Result<NodeId, UiError> {
    let flex = Flex::row().gap(END_GAP).main(MainAlign::End);
    let group = view.ui.add_sized(row, flex, sizing)?;
    if d.shows_keyboard() {
        let active = d
            .layouts
            .names
            .get(usize::from(d.layouts.active))
            .cloned()
            .unwrap_or_default();
        let chip = Brick::new(
            BrickKind::Chip,
            Label::key(format!("desk.kbd.short.{active}")),
        )
        .named(Label::key(format!("desk.kbd.name.{active}")));
        let id = view.ui.add(group, chip)?;
        view.mark(id, Target::Keyboard);
    }
    signs(view, group, d)?;
    let status = Brick::new(
        BrickKind::Status {
            icons: text.status.clone(),
            open: matches!(d.open, Open::Quick(_)),
        },
        Label::key("desk.bar.quick"),
    );
    let id = view.ui.add(group, status)?;
    view.mark(id, Target::Status);
    // power.show_battery_percent: the level beside the icons (a click opens the same sheet).
    if let (true, Some((level, _))) = (d.prefs.battery_percent, d.values.battery) {
        let chip = Brick::new(
            BrickKind::Chip,
            Label::key_with("desk.bar.battery", &[("level", &level.to_string())]),
        );
        let id = view.ui.add(group, chip)?;
        view.mark(id, Target::Status);
    }
    let clock = Brick::new(
        BrickKind::Clock {
            date: Label::data(&text.date),
            open: d.open == Open::Calendar,
        },
        Label::data(&text.time),
    )
    .named(Label::key_with(
        "desk.bar.clock",
        &[("date", &text.date), ("time", &text.time)],
    ));
    let id = view.ui.add(group, clock)?;
    view.mark(id, Target::Clock);
    Ok(group)
}

/// The signs of the system (rule R8): who records (only while somebody does) and the
/// shield (only once something about the security state is known; its dot when a line
/// needs the person). Their colours over everything are the compositor's.
fn signs(view: &mut View, group: NodeId, d: &Desktop) -> Result<(), UiError> {
    let signs = &d.svc.signs;
    let users = signs.users();
    if let Some(first) = users.first() {
        let icon = match first.sensor {
            Sensor::Camera => IconId::Video,
            Sensor::Microphone => IconId::Mic,
            Sensor::Screen | Sensor::Viewing => IconId::ScreenShare,
        };
        let tile = Brick::new(
            BrickKind::Tile {
                icon,
                running: users.len().min(usize::from(u8::MAX)) as u8,
                active: d.open == Open::SignsMenu,
            },
            Label::key("desk.signs.recording"),
        );
        let id = view.ui.add(group, tile)?;
        view.mark(id, Target::Recording);
    }
    if signs.facts.is_some() || signs.unsigned.is_some() {
        let attention = signs.attention();
        let label = if attention {
            "desk.signs.shield_attention"
        } else {
            "desk.signs.shield"
        };
        let tile = Brick::new(
            BrickKind::Tile {
                icon: IconId::Shield,
                running: u8::from(attention),
                active: false,
            },
            Label::key(label),
        );
        let id = view.ui.add(group, tile)?;
        view.mark(id, Target::Shield);
    }
    Ok(())
}
