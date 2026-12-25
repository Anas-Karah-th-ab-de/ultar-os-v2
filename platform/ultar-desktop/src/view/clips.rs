//! The clipboard's history (Super+V, draft board *ClipboardHistory*, OFFEN-PLAN 11.14): above the
//! bar at the end side what was copied last, pinned entries first. A click or Enter pastes an
//! entry where the person was typing; beside each one its pin and "Forget". The list scrolls.

use super::geometry::{self, Placement};
use super::{Look, Target, View};
use crate::model::clips::{Clip, Content};
use crate::model::Desktop;
use ultar_i18n::Translator;
use ultar_ui::geom::Size;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{size, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, EmptyState, IconButton, Label, List, ListItem, Scroll, Text,
};

/// Width of the sheet (as the quick settings).
const WIDTH: f32 = geometry::QUICK_WIDTH;
/// Most entries visible at once; the rest is scrolled to.
const VISIBLE: usize = 6;

/// Builds the sheet; `offset_s`: the zone's offset, for the times.
pub fn build(
    d: &Desktop,
    offset_s: i32,
    look: Look,
    screen: Size,
    tr: &Translator,
) -> Result<(View, Placement), UiError> {
    let place = geometry::sheet;
    super::card_sheet(look, screen, WIDTH, tr, place, |view, card| {
        head(view, card, d)?;
        if !d.overview.clips.on {
            let off = EmptyState::new(IconId::Clipboard, Label::key("desk.clips.off"))
                .message(Label::key("desk.clips.off.text"));
            view.ui.add(card, off)?;
            let on = Button::new(Label::key("desk.clips.on")).variant(ButtonVariant::Primary);
            let on = view.ui.add(card, on)?;
            view.mark(on, Target::ClipsOn);
            return Ok(());
        }
        if d.overview.clips.is_empty() {
            let none = EmptyState::new(IconId::Clipboard, Label::key("desk.clips.none"))
                .message(Label::key("desk.clips.none.text"));
            view.ui.add(card, none)?;
            return Ok(());
        }
        let clips: Vec<&Clip> = d.overview.clips.list().collect();
        let height = clips.len().min(VISIBLE) as f32 * size::ROW_MIN;
        let room = screen.h - 2.0 * geometry::SHEET_BOTTOM - size::BAR_HEIGHT;
        let height = Sizing::AUTO.with_height(height.min(room).max(size::ROW_MIN));
        let scroll = view.ui.add_sized(card, Scroll::new(), height)?;
        let list = List::new().name(Label::key("desk.clips.title"));
        let list = view.ui.add(scroll, list)?;
        for clip in clips {
            entry(view, list, clip, offset_s, tr)?;
        }
        Ok(())
    })
}

/// The title and "Clear".
fn head(view: &mut View, card: NodeId, d: &Desktop) -> Result<(), UiError> {
    let row = Flex::row().gap(Space::S12).cross(CrossAlign::Center);
    let row = view.ui.add(card, row)?;
    let title = Text::new(Label::key("desk.clips.title"))
        .spec(TextSpec::new(TypeSize::S17).weight(Weight::Semibold));
    view.ui.add_sized(row, title, Sizing::grow(1))?;
    if d.overview.clips.on {
        let clear = Button::new(Label::key("desk.clips.clear")).variant(ButtonVariant::Quiet);
        let clear = view.ui.add(row, clear)?;
        view.mark(clear, Target::ClipsClear);
        if !d.overview.clips.clearable() {
            view.ui.set_disabled(clear, true)?;
            let why = Label::key("desk.clips.nothing");
            view.ui.set_tooltip(clear, Some(why))?;
        }
    }
    Ok(())
}

/// When it was copied; a pinned one of an earlier session has no time.
fn when(clip: &Clip, offset_s: i32, tr: &Translator) -> Option<String> {
    let local = (clip.at_ms > 0).then(|| clip.at_ms as i64 / 1000 + i64::from(offset_s))?;
    let minutes = local.rem_euclid(86_400) / 60;
    Some(ultar_i18n::session::clock(minutes as u16, tr))
}

/// One entry: the text or what the picture is, when, its pin and "Forget".
fn entry(
    view: &mut View,
    list: NodeId,
    clip: &Clip,
    offset_s: i32,
    tr: &Translator,
) -> Result<(), UiError> {
    let (icon, name) = match &clip.content {
        Content::Text(_) => (IconId::KindText, clip.content.preview().unwrap_or_default()),
        Content::Picture(_, (w, h)) => {
            let (w, h) = (w.to_string(), h.to_string());
            let args = [("width", w.as_str()), ("height", h.as_str())];
            let name = Label::key_with("desk.clips.picture", &args);
            (IconId::KindImage, name.resolve(tr).into_owned())
        }
    };
    let time = when(clip, offset_s, tr);
    let line = match (clip.pinned, time) {
        (true, Some(t)) => Label::key_with("desk.clips.pinned_at", &[("time", &t)]),
        (true, None) => Label::key("desk.clips.pinned"),
        (false, t) => Label::data(&t.unwrap_or_default()),
    };
    let item = ListItem::new(Label::data(&name)).sublabel(line).icon(icon);
    let item = view.ui.add(list, item)?;
    view.mark(item, Target::Clip(clip.id));
    let row = Flex::row().gap(Space::S4).cross(CrossAlign::Center);
    let row = view.ui.add(item, row)?;
    let key = if clip.pinned {
        "desk.clips.unpin"
    } else {
        "desk.clips.pin"
    };
    let pin = Label::key_with(key, &[("name", &name)]);
    let pin = view.ui.add(row, IconButton::new(IconId::Pin, pin))?;
    view.mark(pin, Target::ClipPin(clip.id));
    let forget = Label::key_with("desk.clips.forget", &[("name", &name)]);
    let forget = view.ui.add(row, IconButton::new(IconId::Trash, forget))?;
    view.mark(forget, Target::ClipForget(clip.id));
    Ok(())
}
