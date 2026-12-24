//! The part of Settings › Sound beyond the output and the microphone in use (draft board
//! *SettingsSoundRoutes*, OFFEN-PLAN 8.2c T2): the devices of calls (a headset while the music
//! stays in the speakers), and the output an app was given. Shown only where there is something
//! to choose; a device that is unplugged keeps its place in the choice and says so.

use super::{k, section, Cx};
use crate::action::Act;
use crate::state::lines::SoundView;
use ultar_bus::messages::audio::Output;
use ultar_ui::layout::Sizing;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Label, Row, Select};

/// The devices to choose from behind "as in use": those there now, and the chosen one when it
/// is unplugged (its id, `None` for the name).
pub fn offered(devices: &[Output], chosen: Option<&str>) -> Vec<(String, Option<String>)> {
    let mut all: Vec<_> = devices
        .iter()
        .map(|d| (d.id.clone(), Some(d.name.clone())))
        .collect();
    if let Some(id) = chosen.filter(|id| !devices.iter().any(|d| d.id == **id)) {
        all.push((id.to_owned(), None));
    }
    all
}

/// The device behind entry `index` of such a list (`None`: as in use).
pub fn picked(devices: &[Output], chosen: Option<&str>, index: usize) -> Option<String> {
    let at = index.checked_sub(1)?;
    offered(devices, chosen).into_iter().nth(at).map(|d| d.0)
}

fn select(name: Label, first: &str, devices: &[Output], chosen: Option<&str>) -> Select {
    let all = offered(devices, chosen);
    let at = all.iter().position(|(id, _)| Some(id.as_str()) == chosen);
    let mut words = vec![k(first)];
    words.extend(all.iter().map(|(id, name)| match name {
        Some(name) => Label::data(name),
        None => Label::key_with("app.settings.sound.unplugged", &[("device", id)]),
    }));
    Select::new(name, words).selected(at.map_or(0, |i| i + 1))
}

/// There is more than one output to give an app.
pub(super) fn many_outputs(sound: &SoundView) -> bool {
    sound.outputs.as_ref().is_some_and(|o| o.len() > 1)
}

/// The output an app was given.
pub(super) fn output_of<'a>(sound: &'a SoundView, app: &str) -> Option<&'a str> {
    let routes = sound.routes.as_ref()?;
    let mut apps = routes.apps.iter();
    apps.find(|a| a.app == app).map(|a| a.output.as_str())
}

/// The apps listed: those that play now, then those with an output of their own.
pub fn app_ids(sound: &SoundView) -> Vec<String> {
    let playing = sound.apps.iter().flatten().map(|a| a.app.clone());
    let mut ids: Vec<String> = playing.collect();
    for a in sound.routes.iter().flat_map(|r| &r.apps) {
        if !ids.contains(&a.app) {
            ids.push(a.app.clone());
        }
    }
    ids
}

/// The choice of the output for app `n` of [`app_ids`].
pub(super) fn app_select(
    cx: &mut Cx<'_>,
    row: NodeId,
    n: usize,
    app: &str,
) -> Result<(), UiError> {
    let sound = cx.state.status.sound.clone();
    let outputs = sound.outputs.clone().unwrap_or_default();
    let app_name = super::names::app_text(cx.tr, app);
    let name = Label::key_with("app.settings.sound.apps.output", &[("app", &app_name)]);
    let chosen = output_of(&sound, app);
    let list = select(name, "app.settings.sound.as_output", &outputs, chosen);
    cx.act(row, list, Act::SoundAppOutput(n)).map(|_| ())
}

/// The devices of calls; nothing on a device with one of each and no choice made.
pub(crate) fn calls(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let sound = cx.state.status.sound.clone();
    let Some(routes) = sound.routes else {
        return Ok(());
    };
    let outputs = sound.outputs.unwrap_or_default();
    let inputs = sound.inputs.unwrap_or_default();
    let chosen = routes.call_output.is_some() || routes.call_input.is_some();
    if outputs.len() < 2 && inputs.len() < 2 && !chosen {
        return Ok(());
    }
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.sound.calls"),
        Some(k("app.settings.sound.calls.sub")),
    )?;
    let title = "app.settings.sound.calls.output";
    let row = cx.ui.add(card, Row::new(k(title)))?;
    let list = select(
        k(title),
        "app.settings.sound.as_output",
        &outputs,
        routes.call_output.as_deref(),
    );
    cx.act(row, list, Act::SoundCallOutput)?;
    let title = "app.settings.sound.calls.input";
    let row = Row::new(k(title)).sublabel(k("app.settings.sound.calls.input.sub"));
    let row = cx.ui.add(card, row.last())?;
    let list = select(
        k(title),
        "app.settings.sound.mic.auto",
        &inputs,
        routes.call_input.as_deref(),
    );
    cx.act(row, list, Act::SoundCallInput).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unplugged_device_stays_in_the_list_and_the_first_entry_is_none() {
        let devices = [Output {
            id: "card0".into(),
            name: "Audio".into(),
            active: true,
        }];
        assert_eq!(offered(&devices, None).len(), 1);
        let gone = offered(&devices, Some("usb0"));
        assert_eq!(gone[1], ("usb0".to_owned(), None));
        assert_eq!(picked(&devices, Some("usb0"), 0), None);
        assert_eq!(picked(&devices, Some("usb0"), 1).as_deref(), Some("card0"));
        assert_eq!(picked(&devices, Some("usb0"), 2).as_deref(), Some("usb0"));
        assert_eq!(picked(&devices, None, 9), None);
    }
}
