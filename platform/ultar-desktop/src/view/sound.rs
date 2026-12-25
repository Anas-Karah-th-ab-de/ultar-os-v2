//! qs.output: the sound page of the quick settings, in the same sheet as the tiles – the
//! output devices (the one in use marked; a click uses another), the volume of the output
//! in use and, only while something records, the microphone's level (`audio.level`, watched
//! while the page is open). What a device is called: `audio::DeviceName`.

use super::{Target, View};
use crate::model::Desktop;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Icon, Label, List, ListItem, Progress, Text};

/// Why the page cannot offer sound: no audio service, or no sound device.
pub fn missing(d: &Desktop) -> Option<&'static str> {
    match &d.svc.audio {
        None => Some("desk.reason.no_service"),
        Some(a) if !a.present => Some("desk.reason.no_audio_device"),
        Some(_) => None,
    }
}

/// The page: back and title, the outputs, the volume, the microphone while it is in use.
pub fn page(view: &mut View, card: NodeId, d: &Desktop) -> Result<(), UiError> {
    super::wifi::head(view, card, "desk.sound.title", None)?;
    if let Some(reason) = missing(d) {
        view.ui.add(card, Text::new(Label::key(reason)))?;
        return Ok(());
    }
    outputs(view, card, d)?;
    if let Some(audio) = d.svc.audio.as_ref() {
        super::quick::volume_row(view, card, audio, d, false)?;
    }
    microphone(view, card, d)
}

/// The output devices; before `audio.outputs` answered, the one in use.
fn outputs(view: &mut View, card: NodeId, d: &Desktop) -> Result<(), UiError> {
    view.ui
        .add(card, Text::new(Label::key("desk.sound.outputs")))?;
    let list = view
        .ui
        .add(card, List::new().name(Label::key("desk.sound.outputs")))?;
    let current = d.svc.audio.as_ref().map(|a| {
        let id = a.output_id.clone().unwrap_or_default();
        (id, a.output.text(view.ui.translator()), true)
    });
    let shown: Vec<(String, String, bool)> = if d.svc.more.outputs.is_empty() {
        current.into_iter().collect()
    } else {
        d.svc.more.outputs.clone()
    };
    for (id, name, active) in shown {
        let item = ListItem::new(Label::name(&name)).icon(IconId::Speaker);
        let item = if active { item.selected() } else { item };
        let node = view.ui.add(list, item)?;
        view.mark(node, Target::OutputChoice(id));
    }
    Ok(())
}

/// The microphone's level, only while a program records (the recording mark says who).
fn microphone(view: &mut View, card: NodeId, d: &Desktop) -> Result<(), UiError> {
    if !d.svc.signs.mic.in_use {
        return Ok(());
    }
    let row = view
        .ui
        .add(card, Flex::row().gap(Space::S12).cross(CrossAlign::Center))?;
    view.ui
        .add(row, Icon::new(IconId::Mic).color(ColorRole::TextMuted))?;
    let column = view
        .ui
        .add_sized(row, Flex::column().gap(Space::S4), Sizing::grow(1))?;
    view.ui
        .add(column, Text::new(Label::key("desk.sound.mic_in_use")))?;
    match d.svc.more.mic_level {
        Some(level) => {
            let bar = Progress::new(Label::key("desk.sound.mic_level"))
                .value(f32::from(level.min(100)) / 100.0);
            view.ui.add(column, bar)?;
        }
        None => {
            let text = Text::new(Label::key("desk.sound.mic_waiting")).color(ColorRole::TextMuted);
            view.ui.add(column, text)?;
        }
    }
    Ok(())
}
