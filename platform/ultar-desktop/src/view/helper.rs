//! The helper's sheet (boards HelperSheet, HelperConfirm; UI plan §3.4): the field to ask
//! on top, where it thinks (local, a paired device by name, the cloud), Stop always there,
//! the last requests with every step – area, what it was used on, how it went –, the
//! answer, and the earlier requests. A step that waits for the person says so; the question itself is the
//! system's dialog. Requests, details and the model's words are data.

use super::geometry::{self, Placement};
use super::{helper_steps, Look, Target, View};
use crate::model::helper::{Helper, MODES};
use crate::model::Desktop;
use ultar_bus::messages::agent::{Area, AskMode, Brain};
use ultar_i18n::Translator;
use ultar_ui::geom::Size;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Badge, Button, ButtonVariant, Icon, IconButton, InfoBar, Label, SearchField, Tabs, Text, Tone,
};

/// Sheet width (`g(128)`).
pub const WIDTH: f32 = 128.0 * Space::S4.points();
/// Requests shown, newest last (older ones are in Settings › Assistant).
pub const SHOWN: usize = 2;

/// Icon of an area.
pub fn area_icon(area: Area) -> IconId {
    match area {
        Area::Help => IconId::Info,
        Area::Apps => IconId::Apps,
        Area::Sound => IconId::Volume,
        Area::Network => IconId::Wifi,
        Area::Screen => IconId::Shot,
        Area::Settings => IconId::Gear,
        Area::Notifications => IconId::Bell,
        Area::Storage => IconId::Disk,
        Area::Devices => IconId::Mesh,
        Area::Power => IconId::Power,
        Area::Documents => IconId::Office,
    }
}

/// Where the helper thinks, as the badge of the head: local, through a paired device (by
/// name), or the cloud – which the helper only uses when the person switched it on.
pub fn brain(brain: &Brain) -> (&'static str, Tone) {
    match brain {
        Brain::Local => ("desk.helper.brain.local", Tone::Success),
        Brain::Mesh(_) => ("desk.helper.brain.mesh", Tone::Success),
        Brain::Cloud => ("desk.helper.brain.cloud", Tone::Warning),
        Brain::Minimal => ("desk.helper.brain.minimal", Tone::Neutral),
    }
}

/// The badge's label: a paired device is named (its name from `agent.state`, else the
/// name the mesh knows for its id).
fn brain_label(d: &Desktop, now: &Brain) -> Label {
    let (key, _) = brain(now);
    let Brain::Mesh(id) = now else {
        return Label::key(key);
    };
    let lender = &d.overview.helper.lender;
    let known = d.svc.mesh.state.iter().flat_map(|m| &m.peers);
    let name = if lender.is_empty() {
        known
            .filter(|p| &p.id == id)
            .map(|p| p.name.clone())
            .next()
            .unwrap_or_else(|| id.clone())
    } else {
        lender.clone()
    };
    let name: String = name.chars().take(48).collect();
    Label::key_with(key, &[("device", &name)])
}

fn muted(label: Label) -> Text {
    Text::new(label)
        .spec(TextSpec::new(TypeSize::S13))
        .color(ColorRole::TextMuted)
}

fn head(view: &mut View, card: NodeId, d: &Desktop) -> Result<(), UiError> {
    let helper = &d.overview.helper;
    let row = Flex::row().cross(CrossAlign::Center).gap(Space::S8);
    let row = view.ui.add(card, row)?;
    view.ui.add(row, Icon::new(IconId::Spark))?;
    let title = Text::new(Label::key("desk.helper.title"))
        .spec(TextSpec::new(TypeSize::S17).weight(Weight::Semibold));
    view.ui.add_sized(row, title, Sizing::grow(1))?;
    // Stop is always there; it works at once while a request runs (S31)
    let stop = Button::new(Label::key("desk.helper.stop")).icon(IconId::Close);
    let stop = view.ui.add(row, stop)?;
    view.ui.set_disabled(stop, !helper.busy())?;
    view.mark(stop, Target::HelperStop);
    let hide = if helper.incognito {
        "desk.helper.incognito.on"
    } else {
        "desk.helper.incognito.off"
    };
    let hide = view.ui.add(row, Button::new(Label::key(hide)))?;
    // without the helper's service there is nothing to keep out of a list: the switch
    // could not be set (the helper turns incognito off at its start anyway)
    view.ui.set_disabled(hide, !d.overview.sources.helper)?;
    view.mark(hide, Target::HelperIncognito);
    let gear = IconButton::new(IconId::Gear, Label::key("desk.helper.reach"));
    let gear = view.ui.add(row, gear)?;
    view.mark(gear, Target::HelperSettings);
    // where it thinks, on a line of its own: local, a paired device by name, or the cloud
    if let Some(now) = &helper.brain {
        let (_, tone) = brain(now);
        let line = Flex::row().cross(CrossAlign::Center).gap(Space::S8);
        let line = view.ui.add(card, line)?;
        view.ui
            .add(line, Badge::new(brain_label(d, now)).tone(tone))?;
    }
    Ok(())
}

/// Name of a tab of the quick question.
pub fn mode_key(mode: AskMode) -> &'static str {
    match mode {
        AskMode::Auto => "desk.helper.mode.auto",
        AskMode::General => "desk.helper.mode.general",
        AskMode::Screen => "desk.helper.mode.screen",
        AskMode::Act => "desk.helper.mode.act",
        AskMode::Clip => "desk.helper.mode.clip",
    }
}

fn modes(view: &mut View, card: NodeId, helper: &Helper) -> Result<(), UiError> {
    let labels = MODES.iter().map(|m| Label::key(mode_key(*m))).collect();
    let mut tabs = Tabs::new(Label::key("desk.helper.mode"), labels).pills();
    tabs.selected = MODES.iter().position(|m| *m == helper.mode).unwrap_or(0);
    let tabs = view.ui.add(card, tabs)?;
    view.mark(tabs, Target::HelperMode);
    if helper.incognito {
        let note = InfoBar::new(Tone::Neutral, Label::key("desk.helper.incognito.note"));
        view.ui.add(card, note)?;
    }
    Ok(())
}

/// The helper's service does not run (switched off in Settings › Assistant, or not part of
/// this system): the sheet says so and offers the way to its settings instead of a field
/// nobody would answer.
fn off(view: &mut View, card: NodeId) -> Result<(), UiError> {
    let bar = InfoBar::new(Tone::Neutral, Label::key("desk.helper.off"))
        .message(Label::key("desk.helper.off.text"));
    view.ui.add(card, bar)?;
    let open = Button::new(Label::key("desk.helper.off.open")).variant(ButtonVariant::Primary);
    let open = view.ui.add(card, open)?;
    view.mark(open, Target::HelperSettings);
    Ok(())
}

/// Builds the sheet; returns the view and where its surface goes.
pub fn build(
    d: &Desktop,
    look: Look,
    screen: Size,
    tr: &Translator,
) -> Result<(View, Placement), UiError> {
    let helper = &d.overview.helper;
    super::card_sheet(look, screen, WIDTH, tr, geometry::sheet, |view, card| {
        head(view, card, d)?;
        if !d.overview.sources.helper {
            return off(view, card);
        }
        // the language model (board HelperModelSheet): while the helper has none of its own
        super::helper_model::card(view, card, helper)?;
        ask(view, card, helper)?;
        if !helper.may_act() {
            let bar = InfoBar::new(Tone::Neutral, Label::key("desk.helper.acts.off"))
                .message(Label::key("desk.helper.acts.off.text"));
            view.ui.add(card, bar)?;
        }
        if helper.turns.is_empty() {
            view.ui.add(card, muted(Label::key("desk.helper.empty")))?;
        }
        let from = helper.turns.len().saturating_sub(SHOWN);
        for t in &helper.turns[from..] {
            helper_steps::turn(view, card, t, tr)?;
        }
        helper_steps::earlier(view, card, helper, SHOWN)
    })
}

/// The request on top (UI plan §3.4): the field with Send, then how it is meant.
fn ask(view: &mut View, card: NodeId, helper: &Helper) -> Result<(), UiError> {
    let row = Flex::row().cross(CrossAlign::Center).gap(Space::S8);
    let row = view.ui.add(card, row)?;
    let field = SearchField::new(Label::key("desk.helper.field"))
        .placeholder(Label::key("desk.helper.field.hint"))
        .text(&helper.query);
    let field = view.ui.add_sized(row, field, Sizing::grow(1))?;
    view.mark(field, Target::SearchField);
    let send = Button::new(Label::key("desk.helper.send")).variant(ButtonVariant::Primary);
    let send = view.ui.add(row, send)?;
    view.ui.set_disabled(send, helper.busy())?;
    view.mark(send, Target::HelperSend);
    look(view, card, helper)?;
    modes(view, card, helper)
}

/// "What is on the screen?" with what it does: the helper looks once, after the person
/// allowed it in the system dialog; system windows and the keyboard stay black.
fn look(view: &mut View, card: NodeId, helper: &Helper) -> Result<(), UiError> {
    let button = Button::new(Label::key("desk.helper.look")).icon(IconId::Shot);
    let button = view.ui.add(card, button)?;
    view.ui
        .set_disabled(button, helper.busy() || helper.incognito)?;
    view.mark(button, Target::HelperLook);
    let hint = if helper.incognito {
        "desk.helper.look.incognito"
    } else {
        "desk.helper.look.hint"
    };
    view.ui.add(card, muted(Label::key(hint)))?;
    Ok(())
}
