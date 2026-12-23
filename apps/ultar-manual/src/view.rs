//! The window of the handbook (boards ManualReader, CompactManual). Wide: the sections by group
//! with the search at the start side, the open section beside them with the handbook's language,
//! "Ask the helper about this", its text (planned paragraphs in a box of their own) and the
//! previous and next section. Narrow (a phone): the list of sections is a page, a section
//! another, with Back at the start.

use crate::app::{ManualApp, Target, LANGUAGES};
use crate::book::{Block, Section, GROUPS};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{size, ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, IconButton, InfoBar, Label, Scroll, SearchField, Select, Text,
    Tone,
};

/// Narrowest window that shows the list beside the section.
pub const WIDE_MIN: f32 = 600.0;
/// Width of the list beside the section (board: 76 grid units of 4).
const SIDE_WIDTH: f32 = 304.0;
/// Widest text of a section (board: 150 grid units of 4).
const TEXT_WIDTH: f32 = 600.0;

/// Whether the window is narrow (a phone): list and section are pages.
pub fn compact(ui: &Ui) -> bool {
    ui.size().w < WIDE_MIN
}

/// What a build needs of the reader.
struct Shown<'a> {
    sections: &'a [Section],
    lang: &'static str,
    open: Option<usize>,
    list: Vec<usize>,
    query: String,
    back: bool,
    notice: Option<&'static str>,
}

struct B<'a> {
    ui: &'a mut Ui,
    nodes: Vec<(NodeId, Target)>,
}

impl B<'_> {
    fn act(
        &mut self,
        parent: NodeId,
        w: impl Into<ultar_ui::widgets::Widget>,
        sizing: Sizing,
        t: Target,
    ) -> Result<NodeId, UiError> {
        let id = self.ui.add_sized(parent, w, sizing)?;
        self.nodes.push((id, t));
        Ok(id)
    }
}

fn wrap(size: TypeSize) -> TextSpec {
    TextSpec::new(size).overflow(Overflow::Wrap)
}

fn search(b: &mut B<'_>, parent: NodeId, s: &Shown<'_>) -> Result<(), UiError> {
    let field = SearchField::new(Label::key("manual.search"))
        .placeholder(Label::key("manual.search"))
        .text(&s.query);
    b.act(parent, field, Sizing::AUTO, Target::Search)
        .map(|_| ())
}

fn language(b: &mut B<'_>, parent: NodeId, s: &Shown<'_>) -> Result<(), UiError> {
    let row = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let row = b.ui.add(parent, row)?;
    let label = Text::new(Label::key("manual.language"))
        .spec(TextSpec::new(TypeSize::S13))
        .color(ColorRole::TextMuted);
    b.ui.add(row, label)?;
    let names = LANGUAGES
        .iter()
        .map(|l| Label::key(format!("manual.language.{l}")))
        .collect();
    let at = LANGUAGES.iter().position(|l| *l == s.lang).unwrap_or(1);
    let select = Select::new(Label::key("manual.language"), names).selected(at);
    b.act(row, select, Sizing::AUTO, Target::Language)
        .map(|_| ())
}

fn item(b: &mut B<'_>, parent: NodeId, s: &Shown<'_>, i: usize) -> Result<(), UiError> {
    let title = Label::data(s.sections[i].title);
    let mut button = Button::new(title)
        .variant(ButtonVariant::Quiet)
        .icon(IconId::Book);
    if !compact(b.ui) {
        button = button.toggled(s.open == Some(i));
    }
    let sizing = if compact(b.ui) {
        Sizing::AUTO.with_height(size::TARGET_TOUCH_MIN)
    } else {
        Sizing::AUTO
    };
    b.act(parent, button, sizing, Target::Section(i))
        .map(|_| ())
}

/// The sections by group (a search shows its hits in one list).
fn list(b: &mut B<'_>, parent: NodeId, s: &Shown<'_>) -> Result<(), UiError> {
    if s.list.is_empty() {
        let none = Text::new(Label::key("manual.search.none")).spec(wrap(TypeSize::S13));
        b.ui.add(parent, none.color(ColorRole::TextMuted))?;
        return Ok(());
    }
    let grouped = s.query.trim().is_empty();
    for (g, group) in GROUPS.iter().enumerate() {
        let mine: Vec<usize> = s
            .list
            .iter()
            .copied()
            .filter(|i| !grouped || s.sections[*i].group() == g)
            .collect();
        if mine.is_empty() {
            continue;
        }
        if grouped {
            let head = Text::new(Label::key(format!("manual.group.{group}")))
                .spec(TextSpec::new(TypeSize::S13).weight(Weight::Semibold))
                .color(ColorRole::TextMuted);
            b.ui.add(parent, head)?;
        }
        for i in mine {
            item(b, parent, s, i)?;
        }
        if !grouped {
            break;
        }
    }
    Ok(())
}

fn blocks(b: &mut B<'_>, parent: NodeId, s: &Shown<'_>, section: &Section) -> Result<(), UiError> {
    for block in section.blocks(s.lang) {
        match block {
            Block::Text(t) => {
                b.ui.add(parent, Text::new(Label::data(&t)).spec(wrap(TypeSize::S15)))?;
            }
            Block::Heading(h) => {
                let spec = TextSpec::title(TypeSize::S17).weight(Weight::Semibold);
                b.ui.add(parent, Text::new(Label::data(&h)).spec(spec))?;
            }
            Block::Planned(p) => {
                // planned, not built: never as something the system does
                let bar =
                    InfoBar::new(Tone::Info, Label::key("manual.planned")).message(Label::data(&p));
                b.ui.add(parent, bar)?;
            }
        }
    }
    Ok(())
}

fn neighbours(b: &mut B<'_>, parent: NodeId, s: &Shown<'_>, open: usize) -> Result<(), UiError> {
    let row = b.ui.add(parent, Flex::row().gap(Space::S8).wrap())?;
    if let Some(prev) = open.checked_sub(1) {
        let title = s.sections[prev].title;
        let label = Label::key_with("manual.prev", &[("title", title)]);
        let button = Button::new(label).icon(IconId::Back);
        b.act(row, button, Sizing::AUTO, Target::Section(prev))?;
    }
    if open + 1 < s.sections.len() {
        let title = s.sections[open + 1].title;
        let label = Label::key_with("manual.next", &[("title", title)]);
        let button = Button::new(label).icon(IconId::Forward);
        b.act(row, button, Sizing::AUTO, Target::Section(open + 1))?;
    }
    Ok(())
}

fn back(b: &mut B<'_>, parent: NodeId, s: &Shown<'_>) -> Result<(), UiError> {
    let button = IconButton::new(IconId::Back, Label::key("manual.back"));
    let sizing = if compact(b.ui) {
        Sizing::width(size::TARGET_TOUCH_MIN).with_height(size::TARGET_TOUCH_MIN)
    } else {
        Sizing::AUTO
    };
    let id = b.act(parent, button, sizing, Target::Back)?;
    b.ui.set_disabled(id, !s.back)
}

fn article(b: &mut B<'_>, parent: NodeId, s: &Shown<'_>, open: usize) -> Result<(), UiError> {
    let section = &s.sections[open];
    let head = Flex::row().gap(Space::S12).cross(CrossAlign::Center);
    let head = b.ui.add(parent, head)?;
    if compact(b.ui) {
        back(b, head, s)?;
    }
    let spec = TextSpec::title(TypeSize::S20)
        .weight(Weight::Bold)
        .overflow(Overflow::Wrap);
    let title = Text::new(Label::data(section.title)).spec(spec);
    b.ui.add_sized(head, title, Sizing::grow(1))?;
    let ask = Button::new(Label::key("manual.ask")).icon(IconId::Spark);
    b.act(head, ask, Sizing::AUTO, Target::Ask)?;
    if let Some(key) = s.notice {
        let tone = if key == "manual.asked" {
            Tone::Success
        } else {
            Tone::Warning
        };
        b.ui.add(parent, InfoBar::new(tone, Label::key(key)))?;
    }
    blocks(b, parent, s, section)?;
    neighbours(b, parent, s, open)
}

fn wide(b: &mut B<'_>, root: NodeId, s: &Shown<'_>) -> Result<(), UiError> {
    // both sides as high as the window: a scroll container takes the room it is given, not the
    // room of what it holds (without it the list and the text had no height at all)
    let row = b.ui.add_sized(
        root,
        Flex::row().cross(CrossAlign::Stretch),
        Sizing::grow(1),
    )?;
    let side = Card::rule(ultar_ui::widgets::BarEdge::End).flex(
        Flex::column()
            .padding(Padding::all(Space::S12))
            .gap(Space::S4),
    );
    let side = b.ui.add_sized(row, side, Sizing::width(SIDE_WIDTH))?;
    let title = Text::new(Label::key("manual.sections"))
        .spec(TextSpec::title(TypeSize::S17).weight(Weight::Semibold));
    b.ui.add(side, title)?;
    search(b, side, s)?;
    let scroll = b.ui.add_sized(side, Scroll::new(), Sizing::grow(1))?;
    list(b, scroll, s)?;
    let column = Flex::column()
        .padding(Padding::symmetric(Space::S32, Space::S24))
        .gap(Space::S16);
    let main =
        b.ui.add_sized(row, Scroll::new().flex(column), Sizing::grow(1))?;
    let top = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let top = b.ui.add(main, top)?;
    back(b, top, s)?;
    b.ui.add_sized(top, Flex::row(), Sizing::grow(1))?;
    language(b, top, s)?;
    // in a window narrower than the board the text ends at its edge, not beyond it
    let room = b.ui.size().w - SIDE_WIDTH - 2.0 * Space::S32.points();
    let text = b.ui.add_sized(
        main,
        Flex::column().gap(Space::S16),
        Sizing::width(TEXT_WIDTH.min(room)),
    )?;
    if let Some(open) = s.open {
        article(b, text, s, open)?;
    }
    Ok(())
}

fn narrow(b: &mut B<'_>, root: NodeId, s: &Shown<'_>) -> Result<(), UiError> {
    let column = Flex::column()
        .padding(Padding::symmetric(Space::S16, Space::S12))
        .gap(Space::S12);
    let page =
        b.ui.add_sized(root, Scroll::new().flex(column), Sizing::grow(1))?;
    if let Some(open) = s.open {
        article(b, page, s, open)?;
        return language(b, page, s);
    }
    let head = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let head = b.ui.add(page, head)?;
    let spec = TextSpec::title(TypeSize::S20).weight(Weight::Bold);
    let title = Text::new(Label::key("app.manual.name")).spec(spec);
    b.ui.add_sized(head, title, Sizing::grow(1))?;
    search(b, page, s)?;
    list(b, page, s)?;
    language(b, page, s)
}

/// Builds the window of `app`; returns its operable nodes.
pub fn build(app: &mut ManualApp) -> Result<Vec<(NodeId, Target)>, UiError> {
    let list = app.shown();
    let open = app.open();
    let back = app.can_go_back();
    let notice = app.notice();
    let query = app.query().to_owned();
    let lang = app.lang();
    let sections = app.sections().to_vec();
    let s = Shown {
        sections: &sections,
        lang,
        open,
        list,
        query,
        back,
        notice,
    };
    let ui = &mut app.ui;
    ui.clear();
    ui.set_root_flex(Flex::column().cross(CrossAlign::Stretch));
    let root = ui.root();
    let mut b = B {
        ui,
        nodes: Vec::new(),
    };
    if compact(b.ui) {
        narrow(&mut b, root, &s)?;
    } else {
        wide(&mut b, root, &s)?;
    }
    Ok(b.nodes)
}
