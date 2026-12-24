//! The Files window: sidebar of places and drives, the folder toolbar, the items, the job
//! bar, dialogs. Compact screens (phones) drop the sidebar for a places menu.

use super::{dialogs, items, place_icon, sides, Built, SEARCH, SIDEBAR, TOOLBAR};
use crate::action::Target;
use crate::fs::{AreaId, Loc};
use crate::model::State;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{typography, ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    BarEdge, Button, ButtonVariant, Card, IconButton, Label, List, ListItem, Progress, SearchField,
    Select, Text, TextField,
};

/// Builds the whole window for `s` (`compact`: phone layout).
pub fn build(ui: &mut Ui, s: &State, compact: bool, fs: &crate::fs::Fs) -> Result<Built, UiError> {
    ui.clear();
    ui.set_root_flex(Flex::row().cross(CrossAlign::Stretch));
    let mut b = Built::default();
    let root = ui.root();
    if !compact {
        sidebar(ui, &mut b, root, s)?;
    }
    let main = ui.add_sized(root, Flex::column(), Sizing::grow(1))?;
    if !compact && s.sides.tabs.count() > 1 {
        sides::tab_strip(ui, &mut b, main, s)?;
    }
    toolbar(ui, &mut b, main, s, compact)?;
    let line = Card::bar(BarEdge::Top);
    ui.add_sized(
        main,
        line,
        Sizing::AUTO.with_height(ultar_ui::tokens::size::BORDER),
    )?;
    let page = s.sides.over.page != crate::overview::Page::Folder;
    match &s.sides.other {
        _ if page => super::overview::build(ui, &mut b, main, s, compact)?,
        Some(d) if !compact => two_sides(ui, &mut b, main, s, d)?,
        // the preview pane at the end side of the items (board ExplorerStart)
        _ if s.sides.over.preview && !compact => {
            let row = ui.add_sized(
                main,
                Flex::row().cross(CrossAlign::Stretch),
                Sizing::grow(1),
            )?;
            let items = ui.add_sized(row, Flex::column(), Sizing::grow(1))?;
            items::build(ui, &mut b, items, s)?;
            super::overview::preview(ui, &mut b, row, s)?;
        }
        _ => items::build(ui, &mut b, main, s)?,
    }
    if let Some(job) = &s.job {
        job_bar(ui, &mut b, main, job.progress.fraction())?;
    }
    if let Some(pick) = &s.outside.pick {
        pick_bar(ui, &mut b, main, s, (pick, compact))?;
    }
    dialogs::build(ui, &mut b, s, fs)?;
    Ok(b)
}

fn sidebar(ui: &mut Ui, b: &mut Built, root: NodeId, s: &State) -> Result<(), UiError> {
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
        List::navigation().name(Label::key("files.places")),
        Sizing::grow(1),
    )?;
    let page = s.sides.over.page;
    let in_folder = page == crate::overview::Page::Folder;
    let last = s.places.len().saturating_sub(1);
    for (i, area) in s.places.iter().enumerate() {
        let mut item = ListItem::new(Label::key(area.label_key())).icon(place_icon(area));
        if in_folder && s.folder.area == *area {
            item = item.selected();
        }
        if i == last && (!s.drives.is_empty() || s.places.trash) {
            item = item.separator();
        }
        let id = ui.add(list, item)?;
        b.mark(id, Target::Place(i));
    }
    for (i, d) in s.drives.iter().enumerate() {
        let mut item = ListItem::new(super::drive_label(d)).icon(super::drive_icon(d));
        if in_folder && s.folder.area == d.area {
            item = item.selected();
        }
        let id = ui.add(list, item)?;
        b.mark(id, Target::Drive(i));
        // a disk built into the computer is not ejected
        if !d.internal {
            let name = Label::key_with("files.eject", &[("name", &d.name)]);
            let eject = ui.add(id, IconButton::new(IconId::Eject, name))?;
            b.mark(eject, Target::Eject(i));
        }
    }
    // an encrypted drive that is closed: a click opens it with its password; a partition of
    // another system is on "This device" only
    for (i, d) in s.sides.over.closed.iter().enumerate() {
        if !d.internal {
            let item = ListItem::new(super::closed_label(ui, d)).icon(IconId::Lock);
            let id = ui.add(list, item)?;
            b.mark(id, Target::Locked(i));
        }
    }
    pages(ui, b, list, s)
}

/// The trash, then the start page and "This device" (boards ExplorerStart, ExplorerDevice)
/// below the places and drives: the boards "Main" and "DesktopTop" keep their rows.
fn pages(ui: &mut Ui, b: &mut Built, list: NodeId, s: &State) -> Result<(), UiError> {
    let page = s.sides.over.page;
    if s.places.trash {
        let mut item = ListItem::new(Label::key("files.place.trash")).icon(IconId::Bin);
        if s.outside.pick.is_none() {
            item = item.separator();
        }
        if s.in_trash() {
            item = item.selected();
        }
        let id = ui.add(list, item)?;
        b.mark(id, Target::TrashPlace);
    }
    if s.outside.pick.is_none() {
        use crate::overview::Page;
        for (key, icon, target, on) in [
            (
                "files.start",
                IconId::Clock,
                Target::StartPage,
                page == Page::Start,
            ),
            (
                "files.device",
                IconId::Device,
                Target::DevicePage,
                page == Page::Device,
            ),
        ] {
            let mut item = ListItem::new(Label::key(key)).icon(icon);
            if on {
                item = item.selected();
            }
            let id = ui.add(list, item)?;
            b.mark(id, target);
        }
    }
    super::outer::sidebar(ui, b, list, s)
}

/// The two sides beside each other, the other side where it stood (F6 keeps the places).
fn two_sides(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    d: &crate::model::Dual,
) -> Result<(), UiError> {
    let row = ui.add_sized(
        main,
        Flex::row().cross(CrossAlign::Stretch),
        Sizing::grow(1),
    )?;
    // a line between the sides: the end edge of the first one
    let column = |ui: &mut Ui, first: bool| {
        if first {
            ui.add_sized(
                row,
                Card::bar(BarEdge::End).flex(Flex::column()),
                Sizing::grow(1),
            )
        } else {
            ui.add_sized(row, Flex::column(), Sizing::grow(1))
        }
    };
    for first in [true, false] {
        let side = column(ui, first)?;
        if first == d.at_start {
            sides::head(ui, b, side, &d.pane.folder, false)?;
            sides::other(ui, b, side, d, s.outside.date_order)?;
        } else {
            sides::head(ui, b, side, &s.folder, true)?;
            items::build(ui, b, side, s)?;
        }
    }
    Ok(())
}

/// The address bar: the area, at most two folders above, the folder shown (a deeper path
/// starts with "…"); each part above is a button that goes there.
fn crumbs(ui: &mut Ui, b: &mut Built, bar: NodeId, s: &State, whole: bool) -> Result<(), UiError> {
    let heading = TextSpec::new(typography::BODY).weight(Weight::Semibold);
    let title = match s.sides.over.page {
        crate::overview::Page::Start => Some("files.start"),
        crate::overview::Page::Device => Some("files.device"),
        crate::overview::Page::Found => Some("files.found"),
        crate::overview::Page::Shared => Some("files.shared"),
        crate::overview::Page::Folder => None,
    };
    if let Some(key) = title {
        ui.add(bar, Text::new(Label::key(key)).spec(heading))?;
        return Ok(());
    }
    let depth = s.folder.parts.len();
    if whole && depth > 0 {
        let first = depth.saturating_sub(2);
        let mut part = |ui: &mut Ui, label: Label, to: usize| -> Result<(), UiError> {
            let id = ui.add(bar, Button::new(label).variant(ButtonVariant::Quiet))?;
            b.mark(id, Target::Crumb(to));
            ui.add(bar, Text::new(Label::data("/")).color(ColorRole::TextMuted))?;
            Ok(())
        };
        part(
            ui,
            sides::folder_label(&Loc::root(s.folder.area.clone())),
            0,
        )?;
        if first > 0 {
            part(ui, Label::data("…"), first)?;
        }
        for to in first..depth - 1 {
            part(ui, Label::data(&s.folder.parts[to]), to + 1)?;
        }
    }
    ui.add(bar, Text::new(sides::folder_label(&s.folder)).spec(heading))?;
    Ok(())
}

fn toolbar(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    compact: bool,
) -> Result<(), UiError> {
    let flex = Flex::row()
        .padding(Padding {
            start: Some(Space::S12),
            end: Some(Space::S12),
            top: None,
            bottom: None,
        })
        .gap(Space::S8)
        .cross(CrossAlign::Center);
    let bar = ui.add_sized(main, flex, Sizing::AUTO.with_height(TOOLBAR))?;
    let back = ui.add(bar, IconButton::new(IconId::Back, Label::key("files.back")))?;
    b.mark(back, Target::Back);
    let in_folder = s.sides.over.page == crate::overview::Page::Folder;
    ui.set_disabled(back, in_folder && s.history.back.is_empty())?;
    let forward = ui.add(
        bar,
        IconButton::new(IconId::Forward, Label::key("files.forward")),
    )?;
    b.mark(forward, Target::Forward);
    ui.set_disabled(forward, s.history.forward.is_empty())?;
    if compact {
        let places = ui.add(
            bar,
            IconButton::new(IconId::Home, Label::key("files.places")),
        )?;
        b.mark(places, Target::PlacesMenu);
        if s.outside.pick.is_none() {
            let start = ui.add(
                bar,
                IconButton::new(IconId::Clock, Label::key("files.start")),
            )?;
            b.mark(start, Target::StartPage);
        }
    }
    // A window too narrow for the whole toolbar: no count, the search field fills what is left.
    let narrow = !compact && ui.size().w < super::TOOLBAR_WHOLE;
    crumbs(ui, b, bar, s, !compact && !narrow)?;
    if !narrow {
        let count = crate::update::visible(s).len() as i64;
        let small = TextSpec::new(TypeSize::S13);
        ui.add(
            bar,
            Text::new(Label::key_count("files.count", "count", count))
                .spec(small)
                .color(ColorRole::TextMuted),
        )?;
    }
    tools(ui, b, bar, s, compact, narrow)
}

/// The end of the toolbar: search, new folder (or empty trash), view. `narrow`: the search field
/// takes the room between the title and the buttons instead of its board width.
fn tools(
    ui: &mut Ui,
    b: &mut Built,
    bar: NodeId,
    s: &State,
    compact: bool,
    narrow: bool,
) -> Result<(), UiError> {
    if !narrow {
        ui.add_sized(bar, Flex::row(), Sizing::grow(1))?;
    }
    let name = Label::key_with(
        "files.search",
        &[("place", &ui.translator().t(title_key(s)))],
    );
    let field = SearchField::new(name.clone())
        .placeholder(name)
        .text(&s.search.query);
    let width = if compact || narrow {
        Sizing::grow(1)
    } else {
        Sizing::width(SEARCH)
    };
    let search = ui.add_sized(bar, field, width)?;
    b.search = Some(b.mark(search, Target::Search));
    if s.in_trash() {
        let empty = Button::new(Label::key("files.cmd.empty_trash")).variant(ButtonVariant::Danger);
        let id = ui.add(bar, empty)?;
        ui.set_disabled(id, s.items.is_empty() || s.job.is_some())?;
        b.mark(id, Target::EmptyTrash);
    } else {
        let new = ui.add(
            bar,
            IconButton::new(IconId::Plus, Label::key("files.cmd.new_folder")),
        )?;
        ui.set_disabled(new, s.error.is_some())?;
        b.mark(new, Target::NewFolder);
    }
    wide_tools(ui, b, bar, s, compact)?;
    let view = ui.add(
        bar,
        IconButton::new(IconId::Grid, Label::key("files.view_mode")),
    )?;
    b.mark(view, Target::ViewMode);
    // two folders side by side (not on a phone, not in a picker; in a narrow window only by
    // Ctrl+Shift+D, the search field keeps its room)
    if !compact && !narrow && s.outside.pick.is_none() {
        let key = if s.sides.other.is_some() {
            "files.dual.off"
        } else {
            "files.dual.on"
        };
        let dual = ui.add(bar, IconButton::new(IconId::Split, Label::key(key)))?;
        b.mark(dual, Target::DualPane);
    }
    Ok(())
}

/// The search scope (`files.scope`) and the preview switch (`files.preview`): only in a wide
/// window (board ExplorerStart; the toolbar of a narrow one keeps its parts inside).
fn wide_tools(
    ui: &mut Ui,
    b: &mut Built,
    bar: NodeId,
    s: &State,
    compact: bool,
) -> Result<(), UiError> {
    let wide = ui.size().w >= super::TOOLBAR_WIDE;
    if !compact && wide && s.outside.pick.is_none() {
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
    if !compact && wide {
        let key = if s.sides.over.preview {
            "files.preview.hide"
        } else {
            "files.preview.show"
        };
        let preview = ui.add(bar, IconButton::new(IconId::Eye, Label::key(key)))?;
        b.mark(preview, Target::Preview);
    }
    Ok(())
}

fn title_key(s: &State) -> &'static str {
    s.folder.area.label_key()
}

/// The picker's bar: what is asked for and where the person is, what the asking app gets,
/// Cancel, Choose. On a phone the text, the name and the buttons stand below each other.
fn pick_bar(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    (pick, compact): (&crate::pick::Pick, bool),
) -> Result<(), UiError> {
    let flex = match compact {
        true => Flex::column().gap(Space::S8).cross(CrossAlign::Stretch),
        false => Flex::row().gap(Space::S12).cross(CrossAlign::Center),
    };
    let bar = Card::bar(BarEdge::Top).flex(flex.padding(Padding::all(Space::S12)));
    let bar = ui.add_sized(main, bar, Sizing::AUTO)?;
    let save = pick.purpose == ultar_bus::messages::filepick::Purpose::Save;
    let fill = |yes: bool| if yes { Sizing::grow(1) } else { Sizing::AUTO };
    // beside the field of "Save as" the words take the room they need, else all there is
    let words = ui.add_sized(bar, Flex::column().gap(Space::S4), fill(!save && !compact))?;
    pick_words(ui, words, s, pick)?;
    if save {
        let field = TextField::new(Label::key("files.pick.name")).text(&pick.name);
        let field = ui.add_sized(bar, field, fill(!compact))?;
        b.mark(field, Target::PickName);
    }
    let row = match compact {
        true => ui.add(bar, Flex::row().gap(Space::S8))?,
        false => bar,
    };
    let cancel = Button::new(Label::key("files.pick.cancel"));
    let cancel = ui.add_sized(row, cancel, fill(compact))?;
    b.mark(cancel, Target::PickCancel);
    let key = if save {
        "files.pick.save_here"
    } else {
        "files.pick.choose"
    };
    let choose = Button::new(Label::key(key)).variant(ButtonVariant::Primary);
    let ok = ui.add_sized(row, choose, fill(compact))?;
    // usable exactly while there is something to hand over ("Save as": a free, usable name;
    // the app keeps this up to date while the name is typed, without rebuilding)
    ui.set_disabled(ok, crate::pick::target(s).is_none())?;
    b.pick_ok = Some(b.mark(ok, Target::PickOk));
    Ok(())
}

/// What the picker asks for and where the person is, and what the asking app gets.
fn pick_words(
    ui: &mut Ui,
    words: NodeId,
    s: &State,
    pick: &crate::pick::Pick,
) -> Result<(), UiError> {
    let place = match (&s.folder.area, s.folder.name()) {
        (_, Some(name)) => name.to_owned(),
        (AreaId::Drive(d), None) => d.clone(),
        (area, None) => ui.translator().t(area.label_key()).into_owned(),
    };
    let ask = Label::key_with(crate::pick::title_key(pick.purpose), &[("place", &place)]);
    ui.add(words, Text::new(ask))?;
    if let Some((key, app)) = crate::pick::said_for(pick) {
        let app = crate::pick::asker_name(ui.translator(), app);
        let note = Text::new(Label::key_with(key, &[("app", &app)]));
        let small = TextSpec::new(TypeSize::S13);
        ui.add(words, note.spec(small).color(ColorRole::TextMuted))?;
    }
    Ok(())
}

fn job_bar(ui: &mut Ui, b: &mut Built, main: NodeId, fraction: f32) -> Result<(), UiError> {
    let flex = Flex::row()
        .padding(Padding::all(Space::S12))
        .gap(Space::S12)
        .cross(CrossAlign::Center);
    let row = ui.add_sized(main, Card::bar(BarEdge::Top).flex(flex), Sizing::AUTO)?;
    let progress = ui.add_sized(
        row,
        Progress::new(Label::key("files.job.progress")).value(fraction),
        Sizing::grow(1),
    )?;
    b.progress = Some(progress);
    let cancel = ui.add(row, Button::new(Label::key("files.job.cancel")))?;
    b.mark(cancel, Target::JobCancel);
    Ok(())
}
