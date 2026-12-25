//! The Files window: sidebar of places and drives, the folder toolbar, the items, the job
//! bar, dialogs. Compact screens (phones) drop the sidebar for a places menu.

use super::{dialogs, items, place_icon, sides, Built, SIDEBAR, SIDEBAR_MAX};
use crate::action::Target;
use crate::model::State;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    BarEdge, Button, ButtonVariant, Card, IconButton, Label, List, ListItem, Progress, Scroll,
    Text, TextField,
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
    super::toolbar::build(ui, &mut b, main, s, compact)?;
    let line = Card::bar(BarEdge::Top);
    ui.add_sized(
        main,
        line,
        Sizing::AUTO.with_height(ultar_ui::tokens::size::BORDER),
    )?;
    let page = s.sides.over.page != crate::overview::Page::Folder;
    if !page && s.sides.other.is_none() {
        b.drop_area(ui, main, Target::Side(false))?;
    }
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
        Card::bar(BarEdge::End).flex(Flex::column()),
        Sizing::width(SIDEBAR),
    )?;
    // more places than the window is high (areas, devices, drives): the list scrolls
    let places = || Label::key("files.places");
    let scroll = Scroll::new().flex(flex).name(places());
    let scroll = ui.add_sized(nav, scroll, Sizing::grow(1))?;
    b.side = Some(scroll);
    let list = ui.add(scroll, List::navigation().name(places()))?;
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
        b.drop_area(ui, id, Target::Place(i))?;
    }
    for (i, d) in s.drives.iter().enumerate() {
        let mut item = ListItem::new(super::drive_label(d)).icon(super::drive_icon(d));
        if in_folder && s.folder.area == d.area {
            item = item.selected();
        }
        let id = ui.add(list, item)?;
        b.drop_area(ui, id, Target::Drive(i))?;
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
    pages(ui, b, list, s)?;
    fit(ui, nav, list)
}

/// The sidebar `nav` is as wide as the longest name in its `list` needs, from the boards' width
/// up to about a third of the window ("Persönlicher Or…" said less than there was room for,
/// device run 24.12.2026). A name that is cut all the same is the row's tooltip.
fn fit(ui: &mut Ui, nav: NodeId, list: NodeId) -> Result<(), UiError> {
    let around = 2.0 * Space::S12.points() + ultar_ui::tokens::size::BORDER;
    let most = (ui.size().w * 0.35).clamp(SIDEBAR, SIDEBAR_MAX);
    let widths = ui.item_widths(list)?;
    let needed = widths
        .iter()
        .map(|(_, w)| w + around)
        .fold(SIDEBAR, f32::max);
    let width = needed.min(most);
    ui.set_sizing(nav, Sizing::width(width))?;
    for (row, needs) in widths {
        if needs + around > width {
            let name = ui.a11y_node(row).and_then(|n| n.name);
            ui.set_tooltip(row, name)?;
        }
    }
    Ok(())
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
        b.drop_area(ui, id, Target::TrashPlace)?;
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
        b.drop_area(ui, side, Target::Side(first == d.at_start))?;
        if first == d.at_start {
            sides::head(ui, b, side, (s, &d.pane.folder), false)?;
            sides::other(ui, b, side, d, s.outside.date_order)?;
        } else {
            sides::head(ui, b, side, (s, &s.folder), true)?;
            items::build(ui, b, side, s)?;
        }
    }
    Ok(())
}

/// The picker's bar: what is asked for and where the person is, what the asking app gets,
/// Cancel, Choose. To save, the name and the buttons stand in a row below the words, which take
/// more room in some languages than a small window has beside them; on a phone all of it stands
/// below each other.
fn pick_bar(
    ui: &mut Ui,
    b: &mut Built,
    main: NodeId,
    s: &State,
    (pick, compact): (&crate::pick::Pick, bool),
) -> Result<(), UiError> {
    let save = pick.purpose == ultar_bus::messages::filepick::Purpose::Save;
    let below = compact || save;
    let side = Flex::row().gap(Space::S12).cross(CrossAlign::Center);
    let flex = match below {
        true => Flex::column().gap(Space::S8).cross(CrossAlign::Stretch),
        false => side,
    };
    let bar = Card::bar(BarEdge::Top).flex(flex.padding(Padding::all(Space::S12)));
    let bar = ui.add_sized(main, bar, Sizing::AUTO)?;
    let fill = |yes: bool| if yes { Sizing::grow(1) } else { Sizing::AUTO };
    let words = ui.add_sized(bar, Flex::column().gap(Space::S4), fill(!below))?;
    pick_words(ui, words, s, pick)?;
    let name = |ui: &mut Ui, b: &mut Built, parent: NodeId| {
        let field = TextField::new(Label::key("files.pick.name")).text(&pick.name);
        let field = ui.add_sized(parent, field, fill(!compact))?;
        b.mark(field, Target::PickName);
        Ok::<_, UiError>(())
    };
    if save && compact {
        name(ui, b, bar)?;
    }
    let row = match (compact, save) {
        (true, _) => ui.add(bar, Flex::row().gap(Space::S8))?,
        (false, true) => ui.add(bar, side)?,
        (false, false) => bar,
    };
    if save && !compact {
        name(ui, b, row)?;
    }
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
    let place = sides::folder_label(s, &s.folder);
    let place = place.resolve(ui.translator()).into_owned();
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
