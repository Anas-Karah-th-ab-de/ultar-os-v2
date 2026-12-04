//! Settings › Sound (plan UI-UMBAU B11): the output (a choice when there are several),
//! its volume and mute, and the microphone ("automatic" lets the sound service choose).
//! Only what the sound service's contract offers is shown: an output without volume control
//! has no slider, a device without sound card says so and shows no control. Device names
//! are data from the driver.

use super::{k, section, Cx};
use crate::action::Act;
use ultar_bus::messages::audio::{AudioState, Output};
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{InfoBar, Label, Row, Select, Slider, Switch, Text, Tone};

/// Builds the page below its title (`audio.state` was read).
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let Some(audio) = cx.state.status.audio.clone() else {
        return Ok(());
    };
    if !audio.present {
        let bar = InfoBar::new(Tone::Info, k("app.settings.sound.none"))
            .message(k("app.settings.sound.none.detail"));
        return cx.ui.add(content, bar).map(|_| ());
    }
    output(cx, content, &audio)?;
    input(cx, content)
}

fn output(cx: &mut Cx<'_>, content: NodeId, audio: &AudioState) -> Result<(), UiError> {
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.sound.output"),
        None,
    )?;
    let outputs = cx.state.status.sound_devices.0.clone().unwrap_or_default();
    let row = cx.ui.add(card, Row::new(k("app.settings.sound.device")))?;
    if outputs.len() > 1 {
        let names = outputs.iter().map(|o| Label::data(&o.name)).collect();
        let chosen = outputs.iter().position(|o| o.active).unwrap_or(0);
        let select = Select::new(k("app.settings.sound.device"), names).selected(chosen);
        cx.act(row, select, Act::SoundOutput)?;
    } else {
        let name = Label::data(&audio.output_name);
        cx.ui
            .add(row, Text::new(name).color(ColorRole::TextMuted))?;
    }
    if audio.has_volume {
        let row = cx
            .ui
            .add(card, Row::new(k("app.settings.status.sound.volume")))?;
        let slider = Slider::new(k("app.settings.status.sound.volume"), 0.0, 100.0, 1.0)
            .value(f32::from(audio.volume_percent.min(100)));
        cx.act_sized(row, slider, Sizing::grow(1), Act::SoundVolume)?;
    }
    let row = cx
        .ui
        .add(card, Row::new(k("app.settings.sound.mute")).last())?;
    let mute = Switch::new(k("app.settings.sound.mute"), audio.muted);
    cx.act(row, mute, Act::SoundMute).map(|_| ())
}

/// The microphones: "automatic" first, then each one the service lists.
fn input(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let inputs: Vec<Output> = cx.state.status.sound_devices.1.clone().unwrap_or_default();
    if inputs.is_empty() {
        return Ok(());
    }
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.sound.input"),
        Some(k("app.settings.sound.input.sub")),
    )?;
    let row = cx
        .ui
        .add(card, Row::new(k("app.settings.sound.mic")).last())?;
    let mut names = vec![k("app.settings.sound.mic.auto")];
    names.extend(inputs.iter().map(|o| Label::data(&o.name)));
    let chosen = inputs.iter().position(|o| o.active).map_or(0, |i| i + 1);
    let select = Select::new(k("app.settings.sound.mic"), names).selected(chosen);
    cx.act(row, select, Act::SoundInput).map(|_| ())
}
