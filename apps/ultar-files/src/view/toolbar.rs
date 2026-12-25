//! The toolbar above the folder shown (boards "Main", ExplorerStart) and the one of a phone
//! (board CompactExplorer: where the person is and the search; "Places" and "More" hold the rest).

use super::{sides, Built, SEARCH, TOOLBAR};
use crate::action::Target;
use crate::model::State;
use crate::overview::Page;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{typography, ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Button, ButtonVariant, IconButton, Label, SearchField, Select, Text};

/// Space beside the parts of a toolbar.
const SIDES: Padding = Padding {
    start: Some(Space::S12),
    end: Some(Space::S12),
    top: None,
    bottom: None,
};

/// Least width of the search field.
const SEARCH_LEAST: f32 = 2.0 * Space::S48.points();

/// How much of a window's toolbar is shown, by the room there is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Room {
    /// All of it, the search field as wide as on the board.
    Whole,
    /// Without the count; the search field takes the room that is left.
    Tight,
    /// Also without the place the path begins with (the sidebar shows and opens it).
    Near,
    /// Also without the path above and "Two folders" (Ctrl+Shift+D still does it).
    Short,
}

/// A folder is shown that can be changed: "New folder" would do something.
fn changeable(s: &State) -> bool {
    let read_only = |d: &crate::model::Drive| d.area == s.folder.area && d.read_only;
    let there = s.sides.over.page == Page::Folder && s.error.is_none();
    there && !s.folder.area.is_outer() && !s.drives.iter().any(read_only)
}

/// A button of a toolbar with the sign `icon` and the name `key`.
fn sign(
    ui: &mut Ui,
    b: &mut Built,
    bar: NodeId,
    (icon, key, target): (IconId, &str, Target),
) -> Result<NodeId, UiError> {
    let id = ui.add(bar, IconButton::new(icon, Label::key(key)))?;
    Ok(b.mark(id, target))
}

/// The toolbar of the window (`compact`: of a phone).
pub(super) fn build(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    compact: bool,
) -> Result<(), UiError> {
    let flex = Flex::row()
        .padding(SIDES)
        .gap(Space::S8)
        .cross(CrossAlign::Center);
    let bar = ui.add_sized(main, flex, Sizing::AUTO.with_height(TOOLBAR))?;
    if compact {
        back(ui, b, bar, s)?;
        return phone(ui, b, main, bar, s);
    }
    for room in [Room::Whole, Room::Tight, Room::Near, Room::Short] {
        for part in ui.children(bar).to_vec() {
            ui.remove(part)?;
        }
        b.targets.retain(|n, _| ui.widget(*n).is_some());
        let title = parts(ui, b, bar, s, room)?;
        if missing(ui, b, bar) == 0.0 {
            break;
        }
        if room == Room::Short {
            cut(ui, b, bar, title)?;
        }
    }
    Ok(())
}

/// How much room the toolbar lacks for its parts and a search field that can be used.
fn missing(ui: &mut Ui, b: &Built, bar: NodeId) -> f32 {
    let lacks = ui.row_lacks(bar, Space::S12.points(), Space::S8.points());
    let search = b.search.and_then(|n| ui.rect(n)).map_or(0.0, |r| r.w);
    lacks + (SEARCH_LEAST - search).max(0.0)
}

/// A name too long even for the short toolbar is cut, so that the search field and the buttons
/// stay inside the window.
fn cut(ui: &mut Ui, b: &Built, bar: NodeId, title: NodeId) -> Result<(), UiError> {
    // (the parts after a long name were squeezed too: a second look, once they have their room)
    for _ in 0..3 {
        let short = missing(ui, b, bar);
        if short <= 0.0 {
            break;
        }
        let width = ui.rect(title).map_or(0.0, |r| r.w);
        let left = (width - short).max(Space::S48.points());
        ui.set_sizing(title, Sizing::width(left))?;
    }
    Ok(())
}

/// "Back": off when there is nowhere to go back to.
fn back(ui: &mut Ui, b: &mut Built, bar: NodeId, s: &State) -> Result<(), UiError> {
    let back = sign(ui, b, bar, (IconId::Back, "files.back", Target::Back))?;
    let in_folder = s.sides.over.page == Page::Folder;
    ui.set_disabled(back, in_folder && s.history.back.is_empty())
}

/// The parts of a window's toolbar for the `room` there is; the node of the title.
fn parts(
    ui: &mut Ui,
    b: &mut Built,
    bar: NodeId,
    s: &State,
    room: Room,
) -> Result<NodeId, UiError> {
    back(ui, b, bar, s)?;
    let forward = (IconId::Forward, "files.forward", Target::Forward);
    let forward = sign(ui, b, bar, forward)?;
    ui.set_disabled(forward, s.history.forward.is_empty())?;
    let title = crumbs(ui, b, bar, s, room)?;
    if room == Room::Whole && s.sides.over.page == Page::Folder {
        let count = crate::update::visible(s).len() as i64;
        let small = TextSpec::new(TypeSize::S13);
        ui.add(
            bar,
            Text::new(Label::key_count("files.count", "count", count))
                .spec(small)
                .color(ColorRole::TextMuted),
        )?;
    }
    tools(ui, b, bar, s, room)?;
    Ok(title)
}

/// A phone's toolbar: the places, where the person is, the search (a row of its own below) and
/// "More" with what the folder offers. All of it in one row left no room for the field, and the
/// buttons behind it were outside the window.
fn phone(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    bar: NodeId,
    s: &State,
) -> Result<(), UiError> {
    let places = (IconId::Home, "files.places", Target::PlacesMenu);
    sign(ui, b, bar, places)?;
    let title = match s.sides.over.page.title() {
        Some(key) => Label::key(key),
        None => sides::folder_label(s, &s.folder),
    };
    let heading = TextSpec::new(typography::BODY).weight(Weight::Semibold);
    let title = Text::new(title).spec(heading.overflow(Overflow::Ellipsis));
    ui.add_sized(bar, title, Sizing::grow(1))?;
    let search = (IconId::Search, "files.search.open", Target::SearchOpen);
    sign(ui, b, bar, search)?;
    if s.sides.over.page == Page::Folder {
        sign(ui, b, bar, (IconId::More, "files.more", Target::More))?;
    }
    if s.search.open || !s.search.query.is_empty() {
        let row = ui.add(main, Flex::row().padding(SIDES))?;
        search_field(ui, b, row, s, Sizing::grow(1))?;
    }
    Ok(())
}

/// The search field: for the folder shown, on a page that is none for every place.
fn search_field(
    ui: &mut Ui,
    b: &mut Built,
    parent: NodeId,
    s: &State,
    width: Sizing,
) -> Result<(), UiError> {
    let name = if crate::overview::looks_everywhere(s) {
        Label::key("files.search.everywhere")
    } else {
        let place = super::area_name(s, &s.folder.area, ui.translator());
        Label::key_with("files.search", &[("place", &place)])
    };
    let field = SearchField::new(name.clone())
        .placeholder(name)
        .text(&s.search.query);
    let search = ui.add_sized(parent, field, width)?;
    b.search = Some(b.mark(search, Target::Search));
    Ok(())
}

/// The address bar: the area, at most two folders above, the folder shown (a deeper path
/// starts with "…"); each part above is a button that goes there. The node of the last part.
fn crumbs(
    ui: &mut Ui,
    b: &mut Built,
    bar: NodeId,
    s: &State,
    room: Room,
) -> Result<NodeId, UiError> {
    let heading = TextSpec::new(typography::BODY).weight(Weight::Semibold);
    let heading = heading.overflow(Overflow::Ellipsis);
    if let Some(key) = s.sides.over.page.title() {
        return ui.add(bar, Text::new(Label::key(key)).spec(heading));
    }
    let depth = s.folder.parts.len();
    if room < Room::Short && depth > 0 {
        let first = depth.saturating_sub(2);
        let mut part = |ui: &mut Ui, label: Label, to: usize| -> Result<(), UiError> {
            let id = ui.add(bar, Button::new(label).variant(ButtonVariant::Quiet))?;
            b.mark(id, Target::Crumb(to));
            ui.add(bar, Text::new(Label::data("/")).color(ColorRole::TextMuted))?;
            Ok(())
        };
        if room < Room::Near {
            part(ui, super::area_label(s, &s.folder.area), 0)?;
        }
        if first > 0 {
            part(ui, Label::data("…"), first)?;
        }
        for to in first..depth - 1 {
            part(ui, Label::data(&s.folder.parts[to]), to + 1)?;
        }
    }
    let title = Text::new(sides::folder_label(s, &s.folder));
    ui.add(bar, title.spec(heading))
}

/// The end of the toolbar: search, new folder (or empty trash), view, two folders.
fn tools(ui: &mut Ui, b: &mut Built, bar: NodeId, s: &State, room: Room) -> Result<(), UiError> {
    if room == Room::Whole {
        ui.add_sized(bar, Flex::row(), Sizing::grow(1))?;
    }
    let width = match room {
        Room::Whole => Sizing::width(SEARCH),
        _ => Sizing::grow(1),
    };
    search_field(ui, b, bar, s, width)?;
    let in_folder = s.sides.over.page == Page::Folder;
    if s.in_trash() && in_folder {
        let empty = Button::new(Label::key("files.cmd.empty_trash")).variant(ButtonVariant::Danger);
        let id = ui.add(bar, empty)?;
        ui.set_disabled(id, s.items.is_empty() || s.job.is_some())?;
        b.mark(id, Target::EmptyTrash);
    } else {
        let new = (IconId::Plus, "files.cmd.new_folder", Target::NewFolder);
        let new = sign(ui, b, bar, new)?;
        ui.set_disabled(new, !changeable(s))?;
    }
    wide_tools(ui, b, bar, s)?;
    let view = (IconId::Grid, "files.view_mode", Target::ViewMode);
    let view = sign(ui, b, bar, view)?;
    ui.set_disabled(view, !in_folder)?;
    // two folders side by side (not on a phone, not in a picker)
    if room < Room::Short && s.outside.pick.is_none() {
        let key = match s.sides.other.is_some() {
            true => "files.dual.off",
            false => "files.dual.on",
        };
        let dual = sign(ui, b, bar, (IconId::Split, key, Target::DualPane))?;
        ui.set_disabled(dual, !in_folder)?;
    }
    Ok(())
}

/// The search scope (`files.scope`) and the preview switch (`files.preview`): only in a wide
/// window (board ExplorerStart; the toolbar of a narrow one keeps its parts inside).
fn wide_tools(ui: &mut Ui, b: &mut Built, bar: NodeId, s: &State) -> Result<(), UiError> {
    if ui.size().w < super::TOOLBAR_WIDE {
        return Ok(());
    }
    // a page that is no folder is searched everywhere anyway
    let here = matches!(s.sides.over.page, Page::Folder | Page::Found);
    if here && s.outside.pick.is_none() {
        let scope = Select::new(
            Label::key("files.scope"),
            vec![
                Label::key("files.scope.here"),
                Label::key("files.scope.everywhere"),
            ],
        )
        .selected(usize::from(s.sides.over.everywhere));
        let scope = ui.add(bar, scope)?;
        b.mark(scope, Target::Scope);
    }
    let key = match s.sides.over.preview {
        true => "files.preview.hide",
        false => "files.preview.show",
    };
    let preview = sign(ui, b, bar, (IconId::Eye, key, Target::Preview))?;
    ui.set_disabled(preview, s.sides.over.page != Page::Folder)?;
    Ok(())
}
