//! The phone's own settings dialog (the gear, `phone.settings`): ringtone with a test,
//! vibration while ringing (only on a device with a motor), who rings while "Do not disturb"
//! is on, ringing on the other devices, the blocked
//! numbers with "Set free" and a field to block one more, the app's rights in Settings.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use super::metrics::grid;
use super::parts::{heading, mono, small};
use super::Builder;
use crate::click::Click;
use crate::ring::{quiet_key, tone_key, RingSettings, NUMBER_LIMIT};
use ultar_bus::messages::call::{QuietCalls, RingTone};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::text::Weight;
use ultar_ui::tokens::{Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, Dialog as UiDialog, Label, Scroll, Select, Switch, TextDirection,
    TextField,
};

/// Blocked numbers shown without scrolling; a longer list scrolls inside the dialog.
const ROWS_SHOWN: usize = 3;

/// The dialog.
pub(crate) fn dialog(
    b: &mut Builder<'_>,
    root: NodeId,
    r: &RingSettings,
) -> Result<NodeId, UiError> {
    let column = Flex::column().gap(Space::S12);
    let title = Label::key("phone.settings");
    let d = b.add(root, UiDialog::new(title).flex(column), Sizing::AUTO)?;
    tone(b, d, r)?;
    if r.can_vibrate {
        switch_row(
            b,
            d,
            "phone.ring.vibrate",
            r.prefs.vibrate,
            Click::RingVibrate,
        )?;
    }
    let quiet = QuietCalls::ALL
        .iter()
        .map(|q| Label::key(quiet_key(*q)))
        .collect();
    let chosen = QuietCalls::ALL.iter().position(|q| *q == r.prefs.quiet);
    let select = Select::new(Label::key("phone.ring.quiet"), quiet).selected(chosen.unwrap_or(0));
    b.add(d, small(Label::key("phone.ring.quiet")), Sizing::AUTO)?;
    b.click(d, select, Sizing::AUTO, Click::RingQuiet)?;
    switch_row(
        b,
        d,
        "phone.ring.others",
        r.prefs.other_devices,
        Click::RingOthers,
    )?;
    blocked(b, d, r)?;
    let rights = Button::new(Label::key("phone.ring.rights"))
        .icon(IconId::Gear)
        .variant(ButtonVariant::Quiet);
    b.click(d, rights, Sizing::AUTO, Click::AppRights)?;
    let end = b.flex(
        d,
        Flex::row().gap(Space::S8).main(MainAlign::End),
        Sizing::AUTO,
    )?;
    let close = Button::new(Label::key("phone.ids.close"));
    let close = b.click(end, close, Sizing::AUTO, Click::CloseDialog)?;
    b.ui.set_cancel_action(d, Some(close))?;
    Ok(d)
}

/// A line with a text and its switch.
fn switch_row(
    b: &mut Builder<'_>,
    d: NodeId,
    key: &'static str,
    on: bool,
    click: Click,
) -> Result<(), UiError> {
    let row = b.flex(
        d,
        Flex::row().gap(Space::S12).cross(CrossAlign::Center),
        Sizing::AUTO,
    )?;
    let label = Label::key(key);
    b.add(
        row,
        ultar_ui::widgets::Text::new(label.clone()),
        Sizing::grow(1),
    )?;
    b.click(row, Switch::new(label, on), Sizing::AUTO, click)?;
    Ok(())
}

/// The ringtone and the button that plays it for a moment.
fn tone(b: &mut Builder<'_>, d: NodeId, r: &RingSettings) -> Result<(), UiError> {
    b.add(d, small(Label::key("phone.ring.tone")), Sizing::AUTO)?;
    let row = b.flex(
        d,
        Flex::row().gap(Space::S8).cross(CrossAlign::Center),
        Sizing::AUTO,
    )?;
    let tones = RingTone::ALL
        .iter()
        .map(|t| Label::key(tone_key(*t)))
        .collect();
    let chosen = RingTone::ALL.iter().position(|t| *t == r.prefs.tone);
    let select = Select::new(Label::key("phone.ring.tone"), tones).selected(chosen.unwrap_or(0));
    b.click(row, select, Sizing::grow(1), Click::RingTone)?;
    let test = Button::new(Label::key("phone.ring.test")).icon(IconId::Play);
    let test = b.click(row, test, Sizing::AUTO, Click::RingTest)?;
    b.ui.set_disabled(test, r.prefs.tone == RingTone::Silent)?;
    Ok(())
}

/// The blocked numbers, each with "Set free", and the field to block one more.
fn blocked(b: &mut Builder<'_>, d: NodeId, r: &RingSettings) -> Result<(), UiError> {
    let head = heading(
        Label::key("phone.ring.blocked"),
        TypeSize::S15,
        Weight::Semibold,
    );
    b.add(d, head, Sizing::AUTO)?;
    if r.blocked.is_empty() {
        b.add(
            d,
            small(Label::key("phone.ring.blocked.none")),
            Sizing::AUTO,
        )?;
    } else {
        let parent = if r.blocked.len() > ROWS_SHOWN {
            let height = grid(12.0) * ROWS_SHOWN as f32;
            let scroll = Scroll::new().name(Label::key("phone.ring.blocked"));
            b.add(d, scroll, Sizing::grow(0).with_height(height))?
        } else {
            d
        };
        let card = b.add(parent, Card::new().flex(Flex::column()), Sizing::AUTO)?;
        for (i, number) in r.blocked.iter().enumerate() {
            let flex = Flex::row()
                .padding(Padding::symmetric(Space::S12, Space::S4))
                .gap(Space::S8)
                .cross(CrossAlign::Center);
            let row = b.flex(card, flex, Sizing::AUTO)?;
            b.add(
                row,
                mono(Label::data(number), TypeSize::S15),
                Sizing::grow(1),
            )?;
            let free = Button::new(Label::key("phone.ring.unblock")).variant(ButtonVariant::Quiet);
            let free = b.click(row, free, Sizing::AUTO, Click::Unblock(i))?;
            let name = Label::key_with("phone.ring.unblock.named", &[("number", number)]);
            b.name(free, name)?;
        }
    }
    let row = b.flex(
        d,
        Flex::row().gap(Space::S8).cross(CrossAlign::Center),
        Sizing::AUTO,
    )?;
    let field = TextField::new(Label::key("phone.ring.block.number"))
        .placeholder(Label::key("phone.ring.block.number"))
        .direction(TextDirection::Ltr)
        .max_len(NUMBER_LIMIT)
        .text(&r.typed);
    b.click(row, field, Sizing::grow(1), Click::BlockNumber)?;
    let add = Button::new(Label::key("phone.ring.block")).icon(IconId::Block);
    let add = b.click(row, add, Sizing::AUTO, Click::BlockAdd)?;
    b.ui.set_disabled(add, r.typed.trim().is_empty())?;
    Ok(())
}
