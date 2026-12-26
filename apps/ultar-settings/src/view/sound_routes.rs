//! The part of Settings › Sound beyond the output and the microphone in use (draft board
//! *SettingsSoundRoutes*, OFFEN-PLAN 8.2c T2): the devices of calls (a headset while the music
//! stays in the speakers), and the output an app was given. Shown only where there is something
//! to choose; a device that is unplugged keeps its place in the choice and says so. A call or an app
//! is given a card: of the speakers and the headphones of one the list has those in use (4.25).

use super::{k, section, Cx};
use crate::action::Act;
use crate::state::lines::SoundView;
use ultar_bus::messages::audio::{card_of, one_of_each_card, Output};
use ultar_ui::layout::Sizing;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Label, Row, Select};

/// The ids of the devices to choose from behind "as in use": those there now, and the chosen one
/// when it is unplugged.
pub fn offered<'a>(devices: &'a [Output], chosen: Option<&'a str>) -> Vec<&'a str> {
    let cards = one_of_each_card(devices).into_iter();
    let mut all: Vec<&str> = cards.map(|d| d.id.as_str()).collect();
    all.extend(chosen.filter(|id| !devices.iter().any(|d| card_of(&d.id) == card_of(id))));
    all
}

/// The device behind entry `index` of such a list (`None`: as in use).
pub fn picked(devices: &[Output], chosen: Option<&str>, index: usize) -> Option<String> {
    let all = offered(devices, chosen);
    all.get(index.checked_sub(1)?).map(|id| (*id).to_owned())
}

/// The list `name` of `devices` behind its entry `first`; a chosen one that is unplugged goes by
/// the name it had.
fn select(
    cx: &Cx<'_>,
    (name, first): (Label, &str),
    devices: &[Output],
    chosen: Option<&str>,
) -> Select {
    let all = offered(devices, chosen);
    let at = all
        .iter()
        .position(|id| Some(card_of(id)) == chosen.map(card_of));
    let called = |list: &[Output], id: &str| {
        let device = list.iter().find(|d| d.id == id);
        device.map(|d| d.name.text(cx.tr))
    };
    let routes = cx.state.status.sound.routes.as_ref();
    let absent = routes.map_or(&[][..], |r| r.absent.as_slice());
    let mut words = vec![k(first)];
    words.extend(all.iter().map(|id| match called(devices, id) {
        Some(name) => Label::name(&name),
        None => {
            let name = called(absent, id).unwrap_or_else(|| (*id).to_owned());
            Label::key_seen("app.settings.sound.unplugged", &[("device", &name)])
        }
    }));
    Select::new(name, words).selected(at.map_or(0, |i| i + 1))
}

/// There is more than one of `devices` that can be in use beside each other.
fn several(devices: &[Output]) -> bool {
    one_of_each_card(devices).len() > 1
}

/// There is more than one output to give an app.
pub(super) fn many_outputs(sound: &SoundView) -> bool {
    sound.outputs.as_deref().is_some_and(several)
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
pub(super) fn app_select(cx: &mut Cx<'_>, row: NodeId, n: usize, app: &str) -> Result<(), UiError> {
    let sound = cx.state.status.sound.clone();
    let outputs = sound.outputs.clone().unwrap_or_default();
    let app_name = super::names::app_text(cx.tr, app);
    let name = Label::key_with("app.settings.sound.apps.output", &[("app", &app_name)]);
    let chosen = output_of(&sound, app);
    let list = select(cx, (name, "app.settings.sound.as_output"), &outputs, chosen);
    cx.act(row, list.fit(), Act::SoundAppOutput(n)).map(|_| ())
}

/// The devices of calls; nothing on a device with one of each and no choice made.
pub(crate) fn calls(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let sound = cx.state.status.sound.clone();
    let Some(routes) = sound.routes else {
        return Ok(());
    };
    let outputs = sound.outputs.unwrap_or_default();
    let inputs = sound.inputs.unwrap_or_default().inputs;
    let chosen = routes.call_output.is_some() || routes.call_input.is_some();
    if !several(&outputs) && !several(&inputs) && !chosen {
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
        cx,
        (k(title), "app.settings.sound.as_output"),
        &outputs,
        routes.call_output.as_deref(),
    );
    cx.act(row, list, Act::SoundCallOutput)?;
    let title = "app.settings.sound.calls.input";
    let row = Row::new(k(title)).sublabel(k("app.settings.sound.calls.input.sub"));
    let row = cx.ui.add(card, row.last())?;
    let list = select(
        cx,
        (k(title), "app.settings.sound.mic.auto"),
        &inputs,
        routes.call_input.as_deref(),
    );
    cx.act(row, list, Act::SoundCallInput).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::audio::DeviceKind;

    #[test]
    fn an_unplugged_device_stays_in_the_list_and_the_first_entry_is_none() {
        let devices = [Output {
            id: "card0".into(),
            name: DeviceKind::Speakers.into(),
            active: true,
        }];
        assert_eq!(offered(&devices, None), ["card0"]);
        assert_eq!(offered(&devices, Some("usb0")), ["card0", "usb0"]);
        assert_eq!(picked(&devices, Some("usb0"), 0), None);
        assert_eq!(picked(&devices, Some("usb0"), 1).as_deref(), Some("card0"));
        assert_eq!(picked(&devices, Some("usb0"), 2).as_deref(), Some("usb0"));
        assert_eq!(picked(&devices, None, 9), None);
    }

    /// The speakers and the headphones of one card do not play different things.
    #[test]
    fn of_a_card_with_a_socket_the_end_in_use_is_offered() {
        let end = |id: &str, kind: DeviceKind, active| Output {
            id: id.into(),
            name: kind.into(),
            active,
        };
        let mut devices = vec![
            end("card0", DeviceKind::Speakers, false),
            end("card0-buchse", DeviceKind::Headphones, true),
        ];
        assert!(!several(&devices), "nothing to choose from");
        devices.push(end("usb0", DeviceKind::UsbHeadset, false));
        assert_eq!(offered(&devices, None), ["card0-buchse", "usb0"]);
        assert_eq!(offered(&devices, Some("card0")).len(), 2, "it is there");
        for d in &mut devices {
            d.active = d.id == "usb0";
        }
        assert_eq!(offered(&devices, None), ["card0", "usb0"]);
    }
}
