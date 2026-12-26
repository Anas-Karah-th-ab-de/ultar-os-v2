//! The helper's page on the phone (board CompactHelper, OFFEN-PLAN 5.4, UI plan §3.4): the
//! conversation from the top down – what was asked, each step the helper took for it, what it
//! answered –, and the field to ask below it. The page shows the end of the conversation; the
//! keyboard on the screen makes it lower and never covers the field. A step that waits for the
//! person says so – the question itself is the system's dialog. What the helper proposes by itself
//! stands above the field, and as a notice over the other pages of the shell.
//! Requests, details and the model's words are data.

use super::assistant::parts;
use super::home::{small, small_wrap};
use super::{Builder, Built};
use crate::click::Click;
use crate::dialog::handoff::app_name;
use crate::dialog::questions::label_of;
use crate::model::helper::{Helper, EXAMPLES};
use crate::model::quick::Toggle;
use crate::model::{Mobile, Screen};
use crate::program::bus_map::text_of;
use ultar_bus::messages::agent::{Area, Brain, Step, StepOutcome};
use ultar_bus::messages::agent_words::{self, words_of};
use ultar_bus::Text as BusText;
use ultar_shell_host::talk::{Live, Turn};
use ultar_ui::geom::{Point, Size};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, TextAlign, Weight};
use ultar_ui::tokens::{size, ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Badge, Brick, BrickKind, Button, ButtonVariant, Card, FigureMood, Icon, IconButton, InfoBar,
    Label, Scroll, SearchField, Text, Tone, FIGURE_EDGE,
};

/// Longest part of a request shown (characters; the whole one goes to the helper).
const ASKED: usize = 200;
/// Longest detail of a step, and longest device name.
const DETAIL: usize = 60;

/// Word, tone and sign of how a step went.
fn outcome(outcome: StepOutcome) -> (&'static str, Tone, IconId) {
    match outcome {
        StepOutcome::Done => ("mobile.helper.step.done", Tone::Success, IconId::Check),
        StepOutcome::Failed => ("mobile.helper.step.failed", Tone::Danger, IconId::Error),
        StepOutcome::NotConfirmed => (
            "mobile.helper.step.unconfirmed",
            Tone::Warning,
            IconId::Warning,
        ),
        StepOutcome::NotAllowed => ("mobile.helper.step.refused", Tone::Danger, IconId::Error),
    }
}

/// The name of an area.
fn area_key(area: Area) -> String {
    format!("mobile.helper.area.{}", area.id())
}

/// The badge that says where the helper thinks: on this phone, through a paired device (by
/// name), or in the cloud – which it only uses with a key of the person.
fn brain(helper: &Helper) -> Option<Badge> {
    let state = helper.state.as_ref()?;
    let (key, tone) = match state.brain {
        Brain::Local if state.loading => ("mobile.helper.brain.loading", Tone::Neutral),
        Brain::Local => ("mobile.helper.brain.local", Tone::Success),
        Brain::Mesh(_) => ("mobile.helper.brain.mesh", Tone::Success),
        Brain::Cloud => ("mobile.helper.brain.cloud", Tone::Warning),
        Brain::Minimal => ("mobile.helper.brain.minimal", Tone::Neutral),
    };
    let device: String = state.lender.chars().take(DETAIL).collect();
    Some(Badge::new(Label::key_seen(key, &[("device", &device)])).tone(tone))
}

/// Back, the title, the way to the settings, and where the helper thinks.
fn head(b: &mut Builder<'_>, root: NodeId, helper: &Helper) -> Result<(), UiError> {
    let row = Flex::row()
        .gap(Space::S8)
        .cross(CrossAlign::Center)
        .padding(Padding::symmetric(Space::S16, Space::S8));
    let row = b.flex(root, row, Sizing::AUTO)?;
    let back = IconButton::new(IconId::Back, Label::key("mobile.nav.back"));
    b.click(row, back, Sizing::AUTO, Click::Back)?;
    let spec = TextSpec::title(TypeSize::S20).weight(Weight::Bold);
    let title = Text::new(Label::key("mobile.helper.title")).spec(spec);
    b.add(row, title, Sizing::grow(1))?;
    let gear = IconButton::new(IconId::Gear, Label::key("mobile.helper.settings"));
    b.click(row, gear, Sizing::AUTO, Click::HelperSettings)?;
    if let Some(badge) = brain(helper) {
        let line = Flex::row().padding(Padding::symmetric(Space::S16, Space::S4));
        let line = b.flex(root, line, Sizing::AUTO)?;
        b.add(line, badge, Sizing::AUTO)?;
    }
    Ok(())
}

/// The helper does not run: the page says so and leads to its settings, instead of a field
/// nobody would answer.
fn off(b: &mut Builder<'_>, list: NodeId) -> Result<(), UiError> {
    let bar = InfoBar::new(Tone::Neutral, Label::key("mobile.helper.off"))
        .message(Label::key("mobile.helper.off.text"));
    b.add(list, bar, Sizing::AUTO)?;
    let open = Button::new(Label::key("mobile.helper.off.open")).variant(ButtonVariant::Primary);
    b.click(list, open, wide(), Click::HelperSettings)?;
    Ok(())
}

fn wide() -> Sizing {
    Sizing::AUTO.with_height(size::TARGET_TOUCH_MIN)
}

/// An empty conversation: what the helper is for, and a few requests to start with.
fn welcome(b: &mut Builder<'_>, list: NodeId) -> Result<(), UiError> {
    b.add(
        list,
        small_wrap(Label::key("mobile.helper.empty")),
        Sizing::AUTO,
    )?;
    for (i, key) in EXAMPLES.iter().enumerate() {
        let example = Button::new(Label::key(*key)).icon(IconId::Spark);
        b.click(list, example, wide(), Click::HelperExample(i))?;
    }
    Ok(())
}

fn bubble() -> Flex {
    Flex::column()
        .gap(Space::S8)
        .padding(Padding::symmetric(Space::S16, Space::S12))
}

/// One step: how it went, its area, and below it what it was about – a setting or a switch in the
/// words the system asks for it, an app by its name.
fn step(b: &mut Builder<'_>, reply: NodeId, step: &Step) -> Result<(), UiError> {
    let (word, tone, sign) = outcome(step.outcome);
    let row = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let row = b.flex(reply, row, Sizing::AUTO)?;
    b.add(row, Icon::new(sign).small(), Sizing::AUTO)?;
    let spec = TextSpec::new(TypeSize::S15).weight(Weight::Semibold);
    let area = Text::new(Label::key(area_key(step.area))).spec(spec.overflow(Overflow::Ellipsis));
    b.add(row, area, Sizing::grow(1))?;
    b.add(row, Badge::new(Label::key(word)).tone(tone), Sizing::AUTO)?;
    let tr = b.ui.translator();
    let say = |text: &BusText| text_of(text, tr).unwrap_or_default();
    let words = ultar_dialog_core::named::told(step, &|_| None, &say);
    let detail = words.unwrap_or_else(|| app_name(&step.detail, tr));
    let detail: String = detail.chars().take(DETAIL).collect();
    if !detail.is_empty() {
        b.add(reply, small_wrap(Label::data(&detail)), Sizing::AUTO)?;
    }
    Ok(())
}

/// The answer: a sentence of the shell or the helper, or the model's words part by part.
fn answer(b: &mut Builder<'_>, reply: NodeId, said: &BusText) -> Result<(), UiError> {
    let tr = b.ui.translator().clone();
    if words_of(said).is_none() {
        let spec = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
        let text = Text::new(label_of(said, &tr)).spec(spec);
        return b.add(reply, text, Sizing::AUTO).map(|_| ());
    }
    let say = |text: &BusText| text_of(text, &tr).unwrap_or_default();
    parts(b, reply, &agent_words::parts(said, &say))
}

/// The row after the steps while the request runs.
fn live(b: &mut Builder<'_>, reply: NodeId, now: &Live, loading: bool) -> Result<(), UiError> {
    match now {
        Live::Running => {
            let row = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
            let row = b.flex(reply, row, Sizing::AUTO)?;
            b.add(row, Icon::new(IconId::Clock).small(), Sizing::AUTO)?;
            let key = if loading {
                "mobile.helper.thinking.loading"
            } else {
                "mobile.helper.thinking"
            };
            b.add(row, small_wrap(Label::key(key)), Sizing::grow(1))?;
        }
        // which action, and on what, stands in the dialog: only that one is the system's
        Live::Waiting(_) => {
            let bar = InfoBar::new(Tone::Warning, Label::key("mobile.helper.waiting"))
                .message(Label::key("mobile.helper.waiting.text"));
            b.add(reply, bar, Sizing::AUTO)?;
        }
    }
    Ok(())
}

/// One request: the person's words at the end side, then a card with the steps and the answer.
fn turn(b: &mut Builder<'_>, list: NodeId, t: &Turn, loading: bool) -> Result<(), UiError> {
    let indent = Padding {
        start: Some(Space::S32),
        ..Padding::default()
    };
    let line = b.flex(list, Flex::column().padding(indent), Sizing::AUTO)?;
    let own = b.add(line, Card::new().raised().flex(bubble()), Sizing::AUTO)?;
    let spec = TextSpec::new(TypeSize::S15)
        .weight(Weight::Semibold)
        .overflow(Overflow::Wrap);
    let asked: String = t.asked.chars().take(ASKED).collect();
    let asked = Text::new(Label::data(&asked)).spec(spec);
    b.add(own, asked.align(TextAlign::End), Sizing::AUTO)?;
    let reply = b.add(list, Card::new().flex(bubble()), Sizing::AUTO)?;
    for s in &t.steps {
        step(b, reply, s)?;
    }
    if let Some(said) = &t.said {
        return answer(b, reply, said);
    }
    // the words so far stand where the answer will stand, and grow into it
    if let (Some(words), None) = (&t.saying, &t.waiting) {
        return parts(b, reply, &agent_words::blocks(words));
    }
    match t.live() {
        Some(now) => live(b, reply, &now, loading),
        None => Ok(()),
    }
}

/// What the helper proposes by itself: its sentence, "Do it" and "Not now".
fn proposal(b: &mut Builder<'_>, card: NodeId, (id, text): &(u64, BusText)) -> Result<(), UiError> {
    let tr = b.ui.translator().clone();
    let title = small(Label::key("mobile.helper.proposal"));
    b.add(card, title, Sizing::AUTO)?;
    let spec = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
    let words = Text::new(label_of(text, &tr)).spec(spec);
    b.add(card, words.color(ColorRole::Text), Sizing::AUTO)?;
    let row = b.flex(card, Flex::row().gap(Space::S8), Sizing::AUTO)?;
    let yes = Button::new(Label::key("mobile.helper.proposal.yes")).variant(ButtonVariant::Primary);
    b.click(row, yes, wide(), Click::HelperProposal(*id, true))?;
    let no = Button::new(Label::key("mobile.helper.proposal.no")).variant(ButtonVariant::Quiet);
    b.click(row, no, wide(), Click::HelperProposal(*id, false))?;
    Ok(())
}

/// The proposal as a notice above the navigation bar of the other pages (board HelperSuggestion);
/// in the quiet it only waits on the helper's page.
pub fn notice(b: &mut Builder<'_>, root: NodeId, m: &Mobile) -> Result<(), UiError> {
    let elsewhere = !matches!(m.screen, Screen::Helper | Screen::Lock | Screen::Mesh);
    let shown = elsewhere && !m.locked && !m.quick.is_on(Toggle::Dnd);
    let Some(proposed) = m.status.helper.proposed.as_ref().filter(|_| shown) else {
        return Ok(());
    };
    let card = b.add(root, Card::new().floating().flex(bubble()), Sizing::AUTO)?;
    proposal(b, card, proposed)
}

/// The field with "Send" – "Stop" while a request runs.
fn ask(b: &mut Builder<'_>, root: NodeId, helper: &Helper) -> Result<(), UiError> {
    let row = Flex::row()
        .gap(Space::S8)
        .cross(CrossAlign::Center)
        .padding(Padding::symmetric(Space::S16, Space::S8));
    let row = b.flex(root, row, Sizing::AUTO)?;
    let field = SearchField::new(Label::key("mobile.helper.field"))
        .placeholder(Label::key("mobile.helper.field"))
        .text(&helper.query);
    b.built.ask = Some(b.add(row, field, Sizing::grow(1))?);
    if helper.talk.busy() {
        let stop = Button::new(Label::key("mobile.helper.stop")).icon(IconId::Close);
        b.click(row, stop, wide(), Click::HelperStop)?;
    } else {
        let send = Button::new(Label::key("mobile.helper.send")).variant(ButtonVariant::Primary);
        b.click(row, send, wide(), Click::HelperSend)?;
    }
    Ok(())
}

/// What the person should know before they ask: the helper only explains, or nothing is kept.
fn notes(b: &mut Builder<'_>, list: NodeId, helper: &Helper) -> Result<(), UiError> {
    if helper.acts != Some(true) {
        b.add(
            list,
            small_wrap(Label::key("mobile.helper.acts_off")),
            Sizing::AUTO,
        )?;
    }
    if helper.incognito {
        b.add(
            list,
            small_wrap(Label::key("mobile.helper.incognito")),
            Sizing::AUTO,
        )?;
    }
    Ok(())
}

/// Where the figure's surface is around the figure: with room for its shadow, as far as the screen
/// has any.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Around {
    /// Top-left corner of the surface (screen points).
    pub at: (i32, i32),
    /// Its size.
    pub surface: Size,
    /// The room at the left, at the right and at the top.
    room: (Option<Space>, Option<Space>, Option<Space>),
}

impl Around {
    /// The surface around a figure at `at` on a screen of `screen` points.
    pub fn of(at: (f32, f32), screen: Size) -> Around {
        let room = |free: f32| (free >= ROOM.points()).then_some(ROOM);
        let points = |room: Option<Space>| room.map_or(0.0, Space::points);
        let left = room(at.0); // physical
        let right = room(screen.w - at.0 - FIGURE_EDGE); // physical
        let (top, below) = (room(at.1), room(screen.h - at.1 - FIGURE_EDGE));
        Around {
            at: ((at.0 - points(left)) as i32, (at.1 - points(top)) as i32), // physical
            surface: Size::new(
                points(left) + FIGURE_EDGE + points(right), // physical
                points(top) + FIGURE_EDGE + points(below),
            ),
            room: (left, right, top), // physical
        }
    }

    /// The middle of the figure on the screen.
    pub fn middle(&self) -> Point {
        let points = |room: Option<Space>| room.map_or(0.0, Space::points) + FIGURE_EDGE / 2.0;
        Point::new(
            self.at.0 as f32 + points(self.room.0),
            self.at.1 as f32 + points(self.room.2),
        )
    }
}

/// The room for the figure's shadow.
const ROOM: Space = Space::S16;

/// What the figure is called for how the helper is.
fn figure_key(mood: FigureMood) -> &'static str {
    match mood {
        FigureMood::Working => "mobile.helper.figure.working",
        FigureMood::Waiting => "mobile.helper.figure.waiting",
        FigureMood::Incognito => "mobile.helper.figure.incognito",
        FigureMood::Rest | FigureMood::Off => "mobile.helper.figure",
    }
}

/// Builds the figure (board CompactHelperFigure): one round brick on a clear ground; a tap opens
/// the helper's page, a drag moves it.
pub fn figure(ui: &mut Ui, mood: FigureMood, around: &Around) -> Result<Built, UiError> {
    let (left, right, top) = around.room; // physical
    let rtl = ui.env().direction == ultar_i18n::Direction::Rtl;
    ui.set_transparent_background();
    ui.set_root_flex(Flex::column().cross(CrossAlign::Start).padding(Padding {
        start: if rtl { right } else { left }, // physical
        end: None,
        top,
        bottom: None,
    }));
    let brick = Brick::new(BrickKind::Figure(mood), Label::key(figure_key(mood)));
    let node = ui.add(ui.root(), brick)?;
    ui.set_draggable(node, true)?;
    Ok(Built {
        clicks: vec![(node, Click::Helper)],
        ..Built::default()
    })
}

/// Builds the page.
pub fn body(b: &mut Builder<'_>, root: NodeId, m: &Mobile) -> Result<(), UiError> {
    let helper = &m.status.helper;
    head(b, root, helper)?;
    let column = Flex::column()
        .gap(Space::S12)
        .padding(Padding::symmetric(Space::S16, Space::S8));
    let mut list = Scroll::new()
        .name(Label::key("mobile.helper.talk"))
        .flex(column);
    if !helper.talk.is_empty() {
        list = list.from_end();
    }
    let list = b.add(root, list, Sizing::grow(1))?;
    if helper.state.is_none() {
        return off(b, list);
    }
    notes(b, list, helper)?;
    if helper.talk.is_empty() {
        welcome(b, list)?;
    }
    for t in helper.talk.iter() {
        turn(b, list, t, helper.loading())?;
    }
    if let Some(proposed) = &helper.proposed {
        let card = b.add(list, Card::new().flex(bubble()), Sizing::AUTO)?;
        proposal(b, card, proposed)?;
    }
    ask(b, root, helper)
}
