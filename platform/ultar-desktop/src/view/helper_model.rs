//! The model card of the helper's sheet (board HelperModelSheet; OFFEN-PLAN 5.14b): the same
//! card as "Set up the helper" in Settings › Assistant – what the device offers, the sizes of
//! the language model with how each fits (one that does not fit is shown disabled with the
//! reason), the installed model with "Remove", "Later" and "Install". Installing and removing
//! ask in the system dialog of the model-pack service; every pack is signed and checked before
//! use. A pack goes by its size class ([`pack_name`]); sizes are data.

use super::{Target, View};
use crate::model::helper::{Helper, ModelCard};
use ultar_bus::messages::model::{Fit, ModelState, Pack, Phase};
use ultar_shell_host::pack_name::{self, Words};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, Icon, Label, RadioGroup, RadioLayout, Row, Text,
};

/// Bytes in gigabytes with one decimal (data).
pub fn gigabytes(bytes: u64) -> String {
    let tenths = bytes / 100_000_000;
    format!("{}.{} GB", tenths / 10, tenths % 10)
}

/// The words for how a pack fits (the reason of a size that cannot be chosen).
pub fn fit_key(fit: Fit) -> &'static str {
    match fit {
        Fit::Best => "desk.helper.model.fit.best",
        Fit::Fits => "desk.helper.model.fit.fits",
        Fit::Memory => "desk.helper.model.fit.memory",
        Fit::Graphics => "desk.helper.model.fit.graphics",
        Fit::Space => "desk.helper.model.fit.space",
        Fit::Addition => "desk.helper.model.fit.addition",
    }
}

fn muted(label: Label) -> Text {
    Text::new(label)
        .spec(TextSpec::new(TypeSize::S13))
        .color(ColorRole::TextMuted)
}

/// The text `key` with what `p` is called.
fn named(view: &View, model: &ModelCard, key: &str, args: &[(&str, &str)], p: &Pack) -> Label {
    let state = model.state.as_ref();
    let words = Words {
        packs: state.map_or(&[], |s| s.packs.as_slice()),
        prefix: "desk.helper.model.tier",
        lang: view.ui.env().lang,
    };
    pack_name::label(key, args, p, words)
}

fn facts(state: &ModelState) -> Label {
    let ram = gigabytes(state.ram_mb.saturating_mul(1_048_576));
    let free = gigabytes(state.free);
    let key = if state.vulkan {
        "desk.helper.model.device.gpu"
    } else {
        "desk.helper.model.device"
    };
    Label::key_with(key, &[("ram", &ram), ("free", &free)])
}

fn head(view: &mut View, card: NodeId, state: &ModelState) -> Result<(), UiError> {
    let row = Flex::row().cross(CrossAlign::Center).gap(Space::S8);
    let row = view.ui.add(card, row)?;
    view.ui
        .add(row, Icon::new(IconId::Spark).color(ColorRole::AccentText))?;
    let texts = view.ui.add_sized(row, Flex::column(), Sizing::grow(1))?;
    let title = Text::new(Label::key("desk.helper.model.title"))
        .spec(TextSpec::new(TypeSize::S15).weight(Weight::Semibold));
    view.ui.add(texts, title)?;
    view.ui.add(texts, muted(facts(state)))?;
    Ok(())
}

/// The sizes that are not installed, with how each fits; the chosen one selected.
fn tiers(view: &mut View, card: NodeId, model: &ModelCard) -> Result<(), UiError> {
    let offered: Vec<&Pack> = model.packs().into_iter().filter(|p| !p.installed).collect();
    if offered.is_empty() {
        return Ok(());
    }
    let labels = offered
        .iter()
        .map(|p| {
            let size = gigabytes(p.size);
            named(view, model, "desk.helper.model.size", &[("size", &size)], p)
        })
        .collect();
    let mut group =
        RadioGroup::new(Label::key("desk.helper.model.tiers"), labels).layout(RadioLayout::Cards);
    let chosen = model.choice().map(|p| p.id.clone());
    for (i, p) in offered.iter().enumerate() {
        if ModelCard::fits(p) {
            group = group.detail(i, Label::key(fit_key(p.fit)));
        } else {
            group = group.unavailable(i, Label::key(fit_key(p.fit)));
        }
        if chosen.as_deref() == Some(p.id.as_str()) {
            group = group.selected(i);
        }
    }
    let group = view.ui.add(card, group)?;
    view.ui.set_disabled(group, model.busy())?;
    view.mark(group, Target::ModelTier);
    Ok(())
}

fn installed(view: &mut View, card: NodeId, model: &ModelCard) -> Result<(), UiError> {
    let Some(p) = model.installed() else {
        return Ok(());
    };
    let box_ = view.ui.add(card, Card::new())?;
    let what = named(view, model, "desk.helper.model.installed", &[], p);
    let size = Label::key_with(
        "desk.helper.model.installed.sub",
        &[("size", &gigabytes(p.size))],
    );
    let row = view.ui.add(box_, Row::new(what).sublabel(size).last())?;
    let remove = Button::new(Label::key("desk.helper.model.remove"))
        .variant(ButtonVariant::Danger)
        .icon(IconId::Trash);
    let remove = view.ui.add(row, remove)?;
    view.ui.set_disabled(remove, model.busy())?;
    view.mark(remove, Target::ModelRemove);
    Ok(())
}

fn phase(view: &mut View, card: NodeId, state: &ModelState) -> Result<(), UiError> {
    let key = match state.phase {
        Phase::Idle => return Ok(()),
        Phase::Confirming => "desk.helper.model.phase.confirming",
        Phase::Copying => "desk.helper.model.phase.copying",
        Phase::Assembling => "desk.helper.model.phase.assembling",
        Phase::Done => "desk.helper.model.phase.done",
        Phase::Failed => "desk.helper.model.phase.failed",
    };
    view.ui.add(card, muted(Label::key(key)))?;
    Ok(())
}

fn buttons(view: &mut View, card: NodeId, model: &ModelCard) -> Result<(), UiError> {
    let row = Flex::row().gap(Space::S8).main(MainAlign::End);
    let row = view.ui.add(card, row)?;
    let later = Button::new(Label::key("desk.helper.model.later")).variant(ButtonVariant::Quiet);
    let later = view.ui.add(row, later)?;
    view.mark(later, Target::ModelLater);
    let Some(choice) = model.choice() else {
        return Ok(());
    };
    let label = named(view, model, "desk.helper.model.install", &[], choice);
    let install = Button::new(label)
        .variant(ButtonVariant::Primary)
        .icon(IconId::Download);
    let install = view.ui.add(row, install)?;
    view.ui.set_disabled(install, model.busy())?;
    view.mark(install, Target::ModelInstall);
    Ok(())
}

/// Adds the card when it is shown ([`ModelCard::shown`]).
pub fn card(view: &mut View, parent: NodeId, helper: &Helper) -> Result<(), UiError> {
    let model = &helper.model;
    let Some(state) = model.state.as_ref() else {
        return Ok(());
    };
    if !model.shown(helper.brain.as_ref()) {
        return Ok(());
    }
    let flex = Flex::column()
        .gap(Space::S12)
        .padding(Padding::all(Space::S16));
    let card = view.ui.add(parent, Card::new().flex(flex))?;
    head(view, card, state)?;
    tiers(view, card, model)?;
    installed(view, card, model)?;
    phase(view, card, state)?;
    view.ui
        .add(card, muted(Label::key("desk.helper.model.system")))?;
    buttons(view, card, model)
}
