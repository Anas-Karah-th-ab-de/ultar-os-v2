//! The helper's sheet on the phone (board CompactHelperModel; OFFEN-PLAN 5.14b): the page of the
//! assistant with its back arrow behind a dimmed scrim, and the model card at the bottom – what
//! the phone offers, the sizes of the language model with how each fits (one that does not fit
//! is disabled with the reason, the best preselected), the line of the system, "Install" and
//! "Later". Installing asks in the system dialog of the model-pack service. A pack goes by its size
//! class ([`pack_name`]); sizes are data.

use super::home::{small, small_wrap};
use super::Builder;
use crate::click::Click;
use crate::dialog::sheet::grip;
use crate::model::assistant::{ModelCard, Question};
use crate::model::{Mobile, Screen};
use ultar_bus::messages::agent_words::{blocks, Block};
use ultar_bus::messages::model::{Fit, Pack};
use ultar_shell_host::pack_name::{self, Words};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{size, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Brick, BrickKind, Button, ButtonVariant, Card, IconButton, Label, RadioGroup, RadioLayout, Text,
};

/// Bytes in gigabytes with one decimal (data).
pub fn gigabytes(bytes: u64) -> String {
    let tenths = bytes / 100_000_000;
    format!("{}.{} GB", tenths / 10, tenths % 10)
}

/// The words for how a pack fits.
pub fn fit_key(fit: Fit) -> &'static str {
    match fit {
        Fit::Best => "mobile.model.fit.best",
        Fit::Fits => "mobile.model.fit.fits",
        Fit::Memory => "mobile.model.fit.memory",
        Fit::Graphics => "mobile.model.fit.graphics",
        Fit::Space => "mobile.model.fit.space",
        Fit::Addition => "mobile.model.fit.addition",
    }
}

/// The text `key` with what `p` is called.
fn named(ui: &Ui, card: &ModelCard, key: &str, args: &[(&str, &str)], p: &Pack) -> Label {
    let state = card.state.as_ref();
    let words = Words {
        packs: state.map_or(&[], |s| s.packs.as_slice()),
        prefix: "mobile.model.tier",
        lang: ui.env().lang,
    };
    pack_name::label(key, args, p, words)
}

fn tiers(b: &mut Builder<'_>, sheet: NodeId, card: &ModelCard) -> Result<(), UiError> {
    let offered = card.offered();
    if offered.is_empty() {
        return Ok(());
    }
    let labels = offered
        .iter()
        .map(|p| {
            let size = gigabytes(p.size);
            named(b.ui, card, "mobile.model.size", &[("size", &size)], p)
        })
        .collect();
    let mut group =
        RadioGroup::new(Label::key("mobile.model.tiers"), labels).layout(RadioLayout::Cards);
    let chosen = card.choice().map(|p| p.id.clone());
    for (i, p) in offered.iter().enumerate() {
        group = if ModelCard::fits(p) {
            group.detail(i, Label::key(fit_key(p.fit)))
        } else {
            group.unavailable(i, Label::key(fit_key(p.fit)))
        };
        if chosen.as_deref() == Some(p.id.as_str()) {
            group = group.selected(i);
        }
    }
    let id = b.add(sheet, group, Sizing::AUTO)?;
    b.built.tiers = Some(id);
    Ok(())
}

/// The words of the helper part by part, one below the other; a heading stands out.
pub(super) fn parts(b: &mut Builder<'_>, sheet: NodeId, parts: &[Block]) -> Result<(), UiError> {
    for part in parts {
        let mut spec = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
        if part.strong {
            spec = spec.weight(Weight::Semibold);
        }
        b.add(
            sheet,
            Text::new(Label::data(&part.text)).spec(spec),
            Sizing::AUTO,
        )?;
    }
    Ok(())
}

/// The handbook's question (board CompactManual): its words, "Send", then the answer. The
/// helper's words are data.
fn question(b: &mut Builder<'_>, sheet: NodeId, q: &Question) -> Result<(), UiError> {
    let words = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
    b.add(
        sheet,
        Text::new(Label::data(&q.text)).spec(words),
        Sizing::AUTO,
    )?;
    let wide = Sizing::AUTO.with_height(size::TARGET_TOUCH_MIN);
    match (&q.answer, q.sent) {
        (_, false) => {
            let send = Button::new(Label::key("mobile.helper.send"))
                .variant(ButtonVariant::Primary)
                .icon(IconId::Spark);
            b.click(sheet, send, wide, Click::AskSend)?;
        }
        (None, true) if q.saying.is_some() => {
            let so_far = q.saying.as_deref().unwrap_or_default();
            parts(b, sheet, &blocks(so_far))?;
        }
        (None, true) => {
            b.add(
                sheet,
                small(Label::key("mobile.helper.thinking")),
                Sizing::AUTO,
            )?;
        }
        (Some(Some(answer)), true) => parts(b, sheet, answer)?,
        (Some(None), true) => {
            b.add(
                sheet,
                small_wrap(Label::key("mobile.helper.failed")),
                Sizing::AUTO,
            )?;
        }
    }
    Ok(())
}

/// Builds the helper's page: the conversation – or, over it, this sheet: while the helper has no
/// model of its own and one can be had, and for the handbook's question.
pub fn body(b: &mut Builder<'_>, root: NodeId, m: &Mobile) -> Result<(), UiError> {
    if is_page(m) {
        super::helper::body(b, root, m)
    } else {
        sheet(b, root, m)
    }
}

/// The conversation with the helper fills the page (no sheet over it).
pub fn is_page(m: &Mobile) -> bool {
    let card = &m.status.assistant;
    m.screen == Screen::Helper && !card.wanted() && card.question.section.is_none()
}

fn sheet(b: &mut Builder<'_>, root: NodeId, m: &Mobile) -> Result<(), UiError> {
    let head = Flex::row()
        .gap(Space::S8)
        .cross(CrossAlign::Center)
        .padding(Padding::symmetric(Space::S16, Space::S12));
    let head = b.flex(root, head, Sizing::AUTO)?;
    let back = IconButton::new(IconId::Back, Label::key("mobile.nav.back"));
    b.click(head, back, Sizing::AUTO, Click::Back)?;
    let spec = TextSpec::title(TypeSize::S20).weight(Weight::Bold);
    let title = Text::new(Label::key("mobile.helper.title")).spec(spec);
    b.add(head, title, Sizing::grow(1))?;
    let scrim = Brick::new(BrickKind::Scrim, Label::key("mobile.dialog.scrim"));
    b.add(root, scrim, Sizing::grow(1))?;
    let padding = Padding {
        start: Some(Space::S16),
        end: Some(Space::S16),
        top: Some(Space::S16),
        bottom: Some(Space::S24),
    };
    let column = Flex::column().padding(padding).gap(Space::S12);
    let sheet = b.add(root, Card::new().raised().flex(column), Sizing::AUTO)?;
    grip(b.ui, sheet)?;
    let heading = TextSpec::title(TypeSize::S20)
        .weight(Weight::Semibold)
        .overflow(Overflow::Wrap);
    let card = &m.status.assistant;
    if card.question.section.is_some() {
        question(b, sheet, &card.question)?;
    }
    let title = Text::new(Label::key("mobile.model.title")).spec(heading);
    b.add(sheet, title, Sizing::AUTO)?;
    if let Some(state) = &card.state {
        let ram = gigabytes(state.ram_mb.saturating_mul(1_048_576));
        let free = gigabytes(state.free);
        let facts = Label::key_with("mobile.model.device", &[("ram", &ram), ("free", &free)]);
        b.add(sheet, small(facts), Sizing::AUTO)?;
    }
    tiers(b, sheet, card)?;
    b.add(
        sheet,
        small_wrap(Label::key("mobile.model.system")),
        Sizing::AUTO,
    )?;
    let wide = Sizing::AUTO.with_height(size::TARGET_TOUCH_MIN);
    if let Some(choice) = card.choice() {
        let label = named(b.ui, card, "mobile.model.install", &[], choice);
        let install = Button::new(label)
            .variant(ButtonVariant::Primary)
            .icon(IconId::Download);
        let install = b.click(sheet, install, wide, Click::ModelInstall)?;
        b.ui.set_disabled(install, card.busy())?;
    }
    let later = Button::new(Label::key("mobile.model.later"));
    b.click(sheet, later, wide, Click::ModelLater)?;
    Ok(())
}
