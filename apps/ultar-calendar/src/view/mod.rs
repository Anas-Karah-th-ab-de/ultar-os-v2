//! Building the tree: on a wide window the month at the start and what comes at the end, on a
//! phone one below the other; above it the open sheet.

mod dialog;
mod form;

use crate::app::CalendarApp;
use crate::days::{self, Month};
use crate::fields::Field;
use ultar_bus::messages::calendar::Date;
use ultar_i18n::calendar::WeekStart;
use ultar_i18n::Translator;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    BarEdge, Button, ButtonVariant, Card, DayCell, DayGrid, EmptyState, IconButton, InfoBar, Label,
    List, ListItem, Menu, MenuItem, Scroll, Text, Tone,
};

/// Menu item: read a file.
pub const MENU_READ: u32 = 1;
/// Menu item: write everything into a file.
pub const MENU_WRITE: u32 = 2;

/// From this width on the month stands beside the list.
const WIDE: f32 = 720.0;
/// Width of the month there.
const SIDE: f32 = 80.0 * Space::S4.points();
/// Most rows of the list.
const MOST: usize = 80;

/// What a node is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The month before.
    Prev,
    /// The month after.
    Next,
    /// Back to today.
    Today,
    /// A new event.
    New,
    /// Files: read one, write one.
    More,
    /// The days of the month.
    Days,
    /// The event at this place of the answer.
    Event(usize),
    /// Change the event shown.
    Edit,
    /// Remove it.
    Remove,
    /// Write it into a file.
    Export,
    /// Only this occurrence is meant.
    One,
    /// The whole series is meant.
    Whole,
    /// Take what the file holds.
    Take,
    /// Leave the sheet.
    Cancel,
    /// Back to the form: the window stays.
    Back,
    /// Give up what was typed and close the window.
    Discard,
    /// Keep the event and close the window.
    KeepAndClose,
    /// A field of the form.
    Form(Field),
}

/// The nodes the window acts on.
#[derive(Debug, Default)]
pub struct Nodes {
    marked: Vec<(NodeId, Target)>,
    /// The dialog on the screen.
    pub(crate) dialog: Option<NodeId>,
}

impl Nodes {
    /// What `node` is for.
    pub fn target(&self, node: NodeId) -> Option<Target> {
        self.marked
            .iter()
            .find(|(n, _)| *n == node)
            .map(|(_, t)| *t)
    }

    /// The node for `target`.
    pub fn node(&self, target: &Target) -> Option<NodeId> {
        self.marked
            .iter()
            .find(|(_, t)| t == target)
            .map(|(n, _)| *n)
    }

    pub(crate) fn mark(&mut self, node: NodeId, target: Target) -> NodeId {
        self.marked.push((node, target));
        node
    }
}

/// A heading.
pub(crate) fn heading(label: Label, size: TypeSize) -> Text {
    Text::new(label).spec(TextSpec::title(size).overflow(Overflow::Wrap))
}

/// A small line in a muted colour.
pub(crate) fn small(label: Label) -> Text {
    let spec = TextSpec::new(TypeSize::S13).overflow(Overflow::Wrap);
    Text::new(label).spec(spec).color(ColorRole::TextMuted)
}

/// A month grid with `chosen` selected; `events` counts what takes place on a day.
pub(crate) fn grid(
    month: Month,
    (chosen, today): (Date, Date),
    week: WeekStart,
    tr: &Translator,
    events: impl Fn(Date) -> usize,
) -> DayGrid {
    let headers = week.days().map(|w| {
        let short = ultar_i18n::datefmt::weekday_short_name(w, tr);
        Label::data(&short)
    });
    let days = month.grid(week);
    let cells = days.iter().map(|d| {
        let (events, date) = (events(*d), days::long(*d, tr));
        let name = match events {
            0 => date,
            n => format!("{date}, {}", count(n, tr)),
        };
        DayCell {
            number: Label::data(&d.day.to_string()),
            name: Label::data(&name),
            muted: Month::of(*d) != month,
            today: *d == today,
            marked: events > 0,
        }
    });
    let title = Label::data(&month.title(tr));
    let mut grid = DayGrid::new(title, headers.into(), cells.collect());
    grid.selected = days.iter().position(|d| *d == chosen).unwrap_or(usize::MAX);
    grid
}

fn count(n: usize, tr: &Translator) -> String {
    tr.t_args(
        "calendar.count",
        &[("count", ultar_i18n::Arg::Int(n as i64))],
    )
}

impl CalendarApp {
    /// Builds the tree anew (also after a size change); the focus stays on what it was on, and
    /// so does the place in the list and in the form.
    pub fn rebuild(&mut self) -> Result<(), UiError> {
        let focus = self.ui.focused().and_then(|n| self.nodes.target(n));
        let dialog = self.nodes.dialog.is_some();
        let offset = |n: NodeId| self.ui.scroll_offset(n).ok();
        let (list, form) = (self.scroll.and_then(offset), self.fields.and_then(offset));
        self.build()?;
        self.show_said()?;
        for (node, offset) in [(self.scroll, list), (self.fields, form)] {
            if let (Some(node), Some(offset)) = (node, offset) {
                self.ui.set_scroll_offset(node, offset)?;
            }
        }
        // a sheet that opens or closes sets the focus itself
        if dialog == self.nodes.dialog.is_some() {
            if let Some(node) = focus.and_then(|t| self.nodes.node(&t)) {
                // (it may be disabled now)
                let _ = self.ui.focus(node);
            }
        }
        Ok(())
    }

    fn build(&mut self) -> Result<(), UiError> {
        self.nodes = Nodes::default();
        (self.scroll, self.fields) = (None, None);
        self.ui.clear();
        self.ui
            .set_root_flex(Flex::column().cross(CrossAlign::Stretch));
        let root = self.ui.root();
        if self.ui.size().w >= WIDE {
            let page = Flex::row().gap(Space::S24).cross(CrossAlign::Stretch);
            let page = page.padding(Padding::all(Space::S24));
            let page = self.ui.add_sized(root, page, Sizing::grow(1))?;
            let side = Flex::column().gap(Space::S12).cross(CrossAlign::Stretch);
            let side = self.ui.add_sized(page, side, Sizing::width(SIDE))?;
            self.month_part(side)?;
            let main = Flex::column().gap(Space::S12).cross(CrossAlign::Stretch);
            let main = self.ui.add_sized(page, main, Sizing::grow(1))?;
            self.head(main)?;
            let list = Scroll::new().flex(Flex::column().gap(Space::S12));
            let scroll = self.ui.add_sized(main, list, Sizing::grow(1))?;
            self.scroll = Some(scroll);
            self.agenda(scroll)?;
        } else {
            let page = Flex::column()
                .gap(Space::S16)
                .padding(Padding::all(Space::S16));
            let page = self
                .ui
                .add_sized(root, Scroll::new().flex(page), Sizing::grow(1))?;
            self.scroll = Some(page);
            self.month_part(page)?;
            self.head(page)?;
            self.agenda(page)?;
        }
        self.sheet_view()
    }

    pub(crate) fn button(
        &mut self,
        parent: NodeId,
        button: Button,
        target: Target,
    ) -> Result<NodeId, UiError> {
        let node = self.ui.add(parent, button)?;
        Ok(self.nodes.mark(node, target))
    }

    /// The month: its name and Hijri month, the way to others, the days, "today".
    fn month_part(&mut self, parent: NodeId) -> Result<(), UiError> {
        let month = self.month;
        let row = Flex::row().gap(Space::S4).cross(CrossAlign::Center);
        let row = self.ui.add(parent, row)?;
        let names = self.ui.add_sized(row, Flex::column(), Sizing::grow(1))?;
        let title = Label::data(&month.title(self.ui.translator()));
        self.ui.add(names, heading(title, TypeSize::S17))?;
        if ultar_i18n::session::reading().hijri {
            let hijri = Label::data(&month.hijri(self.ui.translator()));
            self.ui.add(names, small(hijri))?;
        }
        for (icon, key, target) in [
            (IconId::Back, "calendar.prev", Target::Prev),
            (IconId::Forward, "calendar.next", Target::Next),
        ] {
            let node = self.ui.add(row, IconButton::new(icon, Label::key(key)))?;
            self.nodes.mark(node, target);
        }
        let on = |d: Date| self.events().iter().filter(|o| days::is_on(o, d)).count();
        let days = grid(
            month,
            (self.day, self.now.today),
            self.week,
            self.ui.translator(),
            on,
        );
        let days = self.ui.add(parent, days)?;
        self.nodes.mark(days, Target::Days);
        let row = self.ui.add(parent, Flex::row().main(MainAlign::Start))?;
        let today = Button::new(Label::key("calendar.today")).variant(ButtonVariant::Quiet);
        let today = self.button(row, today, Target::Today)?;
        let there = self.day == self.now.today;
        self.ui.set_disabled(today, there)
    }

    /// The day shown, "New event" and the files.
    fn head(&mut self, parent: NodeId) -> Result<(), UiError> {
        let row = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
        let row = self.ui.add(parent, row)?;
        let day = days::near(self.day, self.now.today, self.ui.translator());
        let day = heading(Label::data(&day), TypeSize::S20);
        self.ui.add_sized(row, day, Sizing::grow(1))?;
        let new = Button::new(Label::key("calendar.new"));
        let new = new.variant(ButtonVariant::Primary).icon(IconId::Plus);
        self.button(row, new, Target::New)?;
        let more = IconButton::new(IconId::More, Label::key("calendar.more"));
        let more = self.ui.add(row, more)?;
        self.nodes.mark(more, Target::More);
        Ok(())
    }

    /// The menu of "More": reading and writing files.
    pub(crate) fn more_menu(&mut self) -> Result<(), UiError> {
        let Some(more) = self.nodes.node(&Target::More) else {
            return Ok(());
        };
        let menu = Menu::new(vec![
            MenuItem::new(MENU_READ, Label::key("calendar.read")).icon(IconId::Folder),
            MenuItem::new(MENU_WRITE, Label::key("calendar.write")).icon(IconId::Download),
        ]);
        self.ui.open_menu(more, menu)
    }

    /// The events of the day shown, then those of the days after it.
    fn agenda(&mut self, parent: NodeId) -> Result<(), UiError> {
        if self.heard.lost {
            let bar = InfoBar::new(Tone::Warning, Label::key("calendar.error.unavailable"));
            self.ui.add(parent, bar)?;
        }
        let events = self.events().to_vec();
        let on = |d: Date| -> Vec<usize> {
            (0..events.len())
                .filter(|i| days::is_on(&events[*i], d))
                .collect()
        };
        let own = on(self.day);
        if own.is_empty() && self.heard.reply.is_some() {
            let none = EmptyState::new(IconId::Calendar, Label::key("calendar.none"));
            self.ui
                .add(parent, none.message(Label::key("calendar.none.text")))?;
        }
        self.day_card(parent, self.day, &own)?;
        let end = days::shift(self.heard.from, 62).unwrap_or(self.day);
        let (mut day, mut rows) = (self.day, own.len());
        while let Some(next) = days::shift(day, 1).filter(|d| *d < end && rows < MOST) {
            day = next;
            // what goes on from the day before stands there already
            let mut begins = on(day);
            begins.retain(|i| events[*i].date == day);
            if begins.is_empty() {
                continue;
            }
            rows += begins.len();
            self.day_card(parent, day, &begins)?;
        }
        if self.heard.reply.as_ref().is_some_and(|r| r.more) || rows >= MOST {
            self.ui
                .add(parent, small(Label::key("calendar.more_events")))?;
        }
        Ok(())
    }

    /// A day as a card (board *Calendar*): its name, and below it the events `which` of the
    /// answer with the time in front.
    fn day_card(&mut self, parent: NodeId, day: Date, which: &[usize]) -> Result<(), UiError> {
        let Some(last) = which.last() else {
            return Ok(());
        };
        let card = self.ui.add(parent, Card::new())?;
        let words = days::heading(day, self.now.today, self.ui.translator());
        let space = Padding::symmetric(Space::S16, Space::S12);
        let head = self.ui.add(card, Flex::column().padding(space))?;
        self.ui
            .add(head, heading(Label::data(&words), TypeSize::S15))?;
        let rows = self.ui.add(card, Card::rule(BarEdge::Top))?;
        let name = days::long(day, self.ui.translator());
        let list = self.ui.add(rows, List::new().name(Label::data(&name)))?;
        for i in which {
            let Some(o) = self.events().get(*i).cloned() else {
                continue;
            };
            let when = days::when(&o, day, self.ui.translator());
            let mut item = ListItem::new(Label::data(&o.title)).lead(Label::data(&when));
            if !o.place.is_empty() {
                item = item.sublabel(Label::data(&o.place));
            }
            if i != last {
                item = item.separator();
            }
            let item = self.ui.add(list, item)?;
            // the time has a column of its own: a reader is told it with the title
            let spoken = [("when", when.as_str()), ("title", o.title.as_str())];
            let spoken = Label::key_with("calendar.spoken", &spoken);
            self.ui.set_accessible_name(item, Some(spoken))?;
            self.nodes.mark(item, Target::Event(*i));
        }
        Ok(())
    }
}
