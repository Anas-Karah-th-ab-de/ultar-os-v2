//! The disk step where Ultar OS is on the chosen disk already, and what follows it (board
//! *InstallerRepair*): what a repair writes anew and what stays, the name of the disk typed, the
//! hint at the recovery key, and the summary.

use super::{k, label_spec, muted, summary, Cx};
use crate::action::Act;
use crate::wizard::{Step, Wizard};
use ultar_i18n::Translator;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Badge, BarEdge, Button, ButtonVariant, Card, Icon, InfoBar, Label, Row, Text, TextField, Tone,
};

/// Width of the column beside the disk card (board: 440 = 110 × 4).
const SIDE: f32 = 110.0 * Space::S4.points();
/// Longest name of a disk that can be typed.
const MAX_NAME: usize = 128;

/// A line about a repair: its key, its icon and, where it has one, its badge.
type Part = (&'static str, IconId, Option<(Tone, IconId)>);
/// What is written anew, what stays and what holds afterwards.
const PARTS: [Part; 3] = [
    ("new", IconId::Update, Some((Tone::Info, IconId::Update))),
    ("kept", IconId::Secure, Some((Tone::Success, IconId::Check))),
    ("after", IconId::Info, None),
];

/// The chosen disk by its name and size (data).
pub(super) fn disk_line(w: &Wizard, tr: &Translator) -> String {
    let chosen = w.disk.unwrap_or(usize::MAX);
    let called = super::disk::disk_names(&w.disks, tr);
    let line = w.disks.get(chosen).zip(called.get(chosen));
    line.map_or_else(String::new, |(d, called)| {
        format!("{called} · {}", super::disk::size_text(d.bytes))
    })
}

/// The badge that says what is on the disk.
pub(super) fn found(w: &Wizard) -> Badge {
    let label = match w.layout.repair.found() {
        Some(found) => Label::key_with("installer.repair.found.version", &[("version", &found)]),
        None => k("installer.repair.found"),
    };
    Badge::new(label).tone(Tone::Success).with_icon()
}

/// The column beside the disk card.
pub(super) fn side(cx: &mut Cx<'_>, row: NodeId) -> Result<(), UiError> {
    let column = Flex::column().gap(Space::S12);
    let side = cx.ui.add_sized(row, column, Sizing::width(SIDE))?;
    let card = cx.ui.add(side, Card::new())?;
    for (n, part) in PARTS.iter().enumerate() {
        line(cx, card, part, n + 1 == PARTS.len())?;
    }
    name_field(cx, side)?;
    let key = InfoBar::new(Tone::Warning, k("installer.repair.key"));
    cx.ui
        .add(side, key.message(k("installer.repair.key.sub")))?;
    Ok(())
}

/// One line of the card: the icon, what it is about and in which parts, and its badge.
fn line(
    cx: &mut Cx<'_>,
    card: NodeId,
    (name, icon, badge): &Part,
    last: bool,
) -> Result<(), UiError> {
    let flex = Flex::row()
        .padding(Padding::symmetric(Space::S16, Space::S8))
        .gap(Space::S16)
        .cross(CrossAlign::Center);
    let row = match last {
        true => cx.ui.add(card, flex)?,
        false => cx.ui.add(card, Card::rule(BarEdge::Bottom).flex(flex))?,
    };
    cx.ui
        .add(row, Icon::new(*icon).color(ColorRole::TextMuted))?;
    let texts = cx.ui.add_sized(row, Flex::column(), Sizing::grow(1))?;
    let key = format!("installer.repair.{name}");
    cx.ui.add(texts, Text::new(k(&key)).spec(label_spec()))?;
    muted(cx.ui, texts, k(&format!("{key}.sub")))?;
    if let Some((tone, glyph)) = badge {
        let badge = Badge::new(k(&format!("{key}.badge"))).tone(*tone);
        cx.ui.add(row, badge.with(*glyph))?;
    }
    Ok(())
}

/// The name of the disk, typed: the confirmation that its system is written anew.
fn name_field(cx: &mut Cx<'_>, side: NodeId) -> Result<(), UiError> {
    let ask = &cx.model.wizard.layout.repair;
    let hint = Label::key_with("installer.repair.name.hint", &[("disk", &ask.shown)]);
    let field = TextField::new(k("installer.repair.name"))
        .labelled()
        .placeholder(hint)
        .max_len(MAX_NAME)
        .text(&ask.typed);
    let card = cx.ui.add(side, Card::padded())?;
    cx.act(card, field, Act::RepairName).map(|_| ())
}

/// The summary of a repair: the disk, what is written on it and what stays.
pub(super) fn summary(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let card = cx.ui.add(content, Card::new())?;
    let row = cx.ui.add(card, Row::new(k("installer.disk")))?;
    let pair = Flex::row().gap(Space::S12).cross(CrossAlign::Center);
    let pair = cx.ui.add(row, pair)?;
    let disk = Label::name(&disk_line(&cx.model.wizard, cx.tr));
    cx.ui
        .add(pair, Text::new(disk).color(ColorRole::TextMuted))?;
    let edit = Button::new(k("installer.edit")).variant(ButtonVariant::Quiet);
    let edit = cx.act(pair, edit, Act::Edit(Step::Disk))?;
    let what = cx.tr.t("installer.disk").into_owned();
    let name = Label::key_with("installer.edit.name", &[("what", &what)]);
    cx.ui.set_accessible_name(edit, Some(name))?;
    for (n, part) in PARTS.iter().enumerate() {
        line(cx, card, part, n + 1 == PARTS.len())?;
    }
    summary::product(cx, content)
}
