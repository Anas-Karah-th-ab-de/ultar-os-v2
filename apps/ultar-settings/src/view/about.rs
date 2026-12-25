//! Settings › About (docs/referenz/MARKE.md §4): the mark 96, the product, the company logo, then
//! name, version, build, company, developer, website, contact, the device identity (device code,
//! IMEI when there is a modem, KM serial number; docs/archiv/DEVICE-IDENTITY.md §12) and licences. Names come from `ultar-brand`
//! (`brand.*` keys of the translator); version and build from the installed release, never a
//! constant. A warning stands above the facts when the system was moved to other hardware.

use super::{k, spec, title, Cx};
use crate::action::Act;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Brick, BrickKind, Button, Card, Icon, InfoBar, Label, Row, Text, Tone};

/// Size of the mark on the About page (BRAND.md §4).
pub const MARK: u16 = 96;
/// Width of the company logo on the About page (points).
pub const LOGO: u16 = 220;

/// The rows: label key and value.
pub fn rows(cx: &Cx<'_>) -> Vec<(&'static str, Label)> {
    let unknown = || k("app.settings.about.unknown");
    let (version, build) = match &cx.state.more.release {
        Some((v, b)) if b.is_empty() => (Label::data(v), unknown()),
        Some((v, b)) => (Label::data(v), Label::data(b)),
        None => (unknown(), unknown()),
    };
    vec![
        ("brand.about.name", k("brand.product")),
        ("brand.about.version", version),
        ("brand.about.build", build),
        ("brand.about.vendor", k("brand.vendor")),
        ("brand.about.developer", k("brand.developer")),
        ("brand.about.website", Label::data(ultar_brand::WEBSITE)),
        (
            "brand.about.contact",
            Label::data(ultar_brand::CONTACT_EMAIL),
        ),
    ]
}

/// Builds the page.
pub fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    title(cx, content, k("app.settings.area.about"))?;
    let head = cx.ui.add(
        content,
        Flex::column()
            .gap(Space::S8)
            .cross(CrossAlign::Center)
            .padding(Padding::symmetric(Space::S16, Space::S16)),
    )?;
    let mark = Icon::new(IconId::Mark)
        .sized(MARK)
        .color(ColorRole::AccentText)
        .name(k("brand.label.mark"));
    cx.ui.add(head, mark)?;
    cx.ui
        .add(head, Text::new(k("brand.product")).spec(spec::page_title()))?;
    let logo = Brick::new(
        BrickKind::Logo {
            width: LOGO,
            quiet: false,
        },
        k("brand.label.logo"),
    );
    cx.ui.add(head, logo)?;
    if cx.state.more.identity.foreign {
        moved(cx, content)?;
    }
    let card = cx.ui.add_sized(content, Card::new(), Sizing::AUTO)?;
    let rows = rows(cx);
    for (key, value) in rows {
        value_row(cx, card, key, value)?;
    }
    device_code(cx, card)?;
    if let Some(imei) = cx.state.more.identity.imei.clone() {
        copy_row(
            cx,
            card,
            "app.settings.about.imei",
            &imei,
            Act::AboutCopyImei,
        )?;
    }
    if let Some(serial) = cx.state.more.identity.serial.clone() {
        value_row(cx, card, "app.settings.about.serial", Label::data(&serial))?;
    }
    let row = Row::new(k("brand.about.licences"))
        .sublabel(k("app.settings.about.third_party"))
        .last();
    let row = cx.ui.add(card, row)?;
    cx.ui.add(
        row,
        Text::new(k("brand.about.licence.system")).color(ColorRole::TextMuted),
    )?;
    Ok(())
}

/// A row of the facts card: label and muted value.
fn value_row(cx: &mut Cx<'_>, card: NodeId, key: &str, value: Label) -> Result<(), UiError> {
    let row = cx.ui.add(card, Row::new(k(key)))?;
    cx.ui
        .add(row, Text::new(value).color(ColorRole::TextMuted))
        .map(|_| ())
}

/// The device code with its copy button (as the device id of the mesh page), or "not
/// available" when `ultar-ident` published none.
fn device_code(cx: &mut Cx<'_>, card: NodeId) -> Result<(), UiError> {
    let key = "app.settings.about.code";
    let Some(code) = cx.state.more.identity.code.clone() else {
        return value_row(cx, card, key, k("app.settings.about.code.none"));
    };
    copy_row(cx, card, key, &code, Act::AboutCopy)
}

/// A row with its value as sublabel and a copy button.
fn copy_row(
    cx: &mut Cx<'_>,
    card: NodeId,
    key: &str,
    value: &str,
    act: Act,
) -> Result<(), UiError> {
    let row = cx
        .ui
        .add(card, Row::new(k(key)).sublabel(Label::data(value)))?;
    let copy = Button::new(k("app.settings.about.code.copy")).icon(IconId::Copy);
    cx.act(row, copy, act).map(|_| ())
}

/// The warning that the system runs on other hardware than it was set up on.
fn moved(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let bar = InfoBar::new(Tone::Warning, k("app.settings.about.moved"))
        .message(k("app.settings.about.moved.sub"));
    cx.ui.add(content, bar).map(|_| ())
}
