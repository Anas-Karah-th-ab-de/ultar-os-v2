//! Settings › Sound (plan UI-UMBAU B11, S13): the output (a choice when there are several),
//! its volume and mute, the microphone ("automatic" lets the sound service choose) with its
//! level (drawn in place while the page is open), the volume and the output of each app that
//! plays, and the devices of calls ([`super::sound_routes`]).
//! Apps have the names a person knows ([`super::names`]).
//! Only what the sound service's contract offers is shown: an output without volume control
//! has no slider, a device without sound card says so and shows no control. What a device is
//! called: `audio::DeviceName`.

use super::line::line;
use super::{k, names, section, sound_routes as routes, Cx};
use crate::action::Act;
use ultar_bus::messages::audio::{AudioState, Output};
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{InfoBar, Label, Progress, Row, Select, Slider, Switch, Text, Tone};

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
    input(cx, content)?;
    apps(cx, content)?;
    routes::calls(cx, content)
}

/// An app of the list: its place in [`routes::app_ids`] and its id, its place among those that play and
/// how loud it is, and whether its output can be chosen.
struct Playing<'a> {
    n: usize,
    app: &'a str,
    volume: Option<(usize, u8)>,
    output: bool,
    last: bool,
}

/// The apps that play now, each with its own volume; where there are several outputs also the
/// one it was given, and the apps that have one and are quiet now.
fn apps(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let sound = cx.state.status.sound.clone();
    let Some(playing) = sound.apps.clone() else {
        return Ok(());
    };
    let apps = routes::app_ids(&sound);
    let many = routes::many_outputs(&sound);
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.sound.apps"),
        Some(k("app.settings.sound.apps.sub")),
    )?;
    if apps.is_empty() {
        let none = Row::new(k("app.settings.sound.apps.none")).last();
        return cx.ui.add(card, none).map(|_| ());
    }
    for (n, app) in apps.iter().enumerate() {
        let volume = playing.iter().position(|a| a.app == *app);
        let one = Playing {
            n,
            app,
            volume: volume.map(|i| (i, playing[i].percent.min(100))),
            output: many || routes::output_of(&sound, app).is_some(),
            last: n + 1 == apps.len(),
        };
        if super::content_width(cx.ui) < ONE_LINE_MIN {
            two_lines(cx, card, &one)?;
        } else {
            one_line(cx, card, &one)?;
        }
    }
    Ok(())
}

/// Narrowest page on which name, volume and output of an app stand in one line.
const ONE_LINE_MIN: f32 = 720.0;

fn volume(cx: &Cx<'_>, app: &str, percent: u8) -> Slider {
    let name = names::app_text(cx.tr, app);
    let label = Label::key_with("app.settings.sound.apps.volume", &[("app", &name)]);
    Slider::new(label, 0.0, 100.0, 1.0).value(f32::from(percent))
}

/// The line of the board *SettingsSoundRoutes*: sign, name, volume, output.
fn one_line(cx: &mut Cx<'_>, card: NodeId, one: &Playing<'_>) -> Result<(), UiError> {
    let sign = Some(names::sign(one.app));
    let words = (names::app(cx.tr, one.app), None);
    let row = line(cx, card, sign, words, one.last)?;
    let row = super::controls(cx, row)?;
    if let Some((i, percent)) = one.volume {
        let slider = volume(cx, one.app, percent);
        let width = Sizing::width(super::metrics::app_volume_width());
        cx.act_sized(row, slider, width, Act::SoundApp(i))?;
    }
    match one.output {
        true => routes::app_select(cx, row, one.n, one.app),
        false => Ok(()),
    }
}

/// The same where one line is too narrow, as on a phone: the volume as wide as the page, the output
/// below it.
fn two_lines(cx: &mut Cx<'_>, card: NodeId, one: &Playing<'_>) -> Result<(), UiError> {
    if let Some((i, percent)) = one.volume {
        let mut row = Row::new(names::app(cx.tr, one.app));
        if one.last && !one.output {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        let slider = volume(cx, one.app, percent);
        cx.act_sized(row, slider, Sizing::grow(1), Act::SoundApp(i))?;
    }
    if one.output {
        let mut row = Row::new(match one.volume {
            Some(_) => k("app.settings.sound.device"),
            None => names::app(cx.tr, one.app),
        });
        if one.last {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        routes::app_select(cx, row, one.n, one.app)?;
    }
    Ok(())
}

fn output(cx: &mut Cx<'_>, content: NodeId, audio: &AudioState) -> Result<(), UiError> {
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.sound.output"),
        None,
    )?;
    let outputs = cx.state.status.sound.outputs.clone().unwrap_or_default();
    let row = cx.ui.add(card, Row::new(k("app.settings.sound.device")))?;
    if outputs.len() > 1 {
        let automatic = cx.state.status.sound.output_automatic;
        let name = k("app.settings.sound.device");
        let select = device_select(cx, name, &outputs, automatic);
        cx.act(row, select, Act::SoundOutput)?;
    } else {
        let name = Label::name(&audio.output.text(cx.tr));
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

/// The devices of a list: "automatic" first, which names the one it took, then each one the service
/// lists. As wide as what it says: the name is what it is for.
fn device_select(cx: &Cx<'_>, name: Label, devices: &[Output], automatic: bool) -> Select {
    let used = devices.iter().position(|o| o.active);
    let named: Vec<String> = devices.iter().map(|o| o.name.text(cx.tr)).collect();
    let first = match used.filter(|_| automatic) {
        Some(i) => Label::key_seen("app.settings.sound.mic.auto.now", &[("device", &named[i])]),
        None => k("app.settings.sound.mic.auto"),
    };
    let mut names = vec![first];
    names.extend(named.iter().map(|n| Label::name(n)));
    let chosen = used.filter(|_| !automatic).map_or(0, |i| i + 1);
    Select::new(name, names).selected(chosen).fit()
}

/// The microphones and the level of the one in use.
fn input(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let mics = cx.state.status.sound.inputs.clone().unwrap_or_default();
    if mics.inputs.is_empty() {
        return Ok(());
    }
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.sound.input"),
        Some(k("app.settings.sound.input.sub")),
    )?;
    let row = cx.ui.add(card, Row::new(k("app.settings.sound.mic")))?;
    let name = k("app.settings.sound.mic");
    let select = device_select(cx, name, &mics.inputs, mics.automatic);
    cx.act(row, select, Act::SoundInput)?;
    // the level: drawn in place at every look while the page is open (the microphone mark
    // of the bar shows that Settings listens)
    let row = Row::new(k("app.settings.sound.level")).sublabel(k("app.settings.sound.level.sub"));
    let row = cx.ui.add(card, row.last())?;
    let meter = Progress::new(k("app.settings.sound.level")).value(0.0);
    cx.act_sized(row, meter, Sizing::grow(1), Act::SoundLevel)
        .map(|_| ())
}
