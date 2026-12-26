//! Settings, switches and flows in the words of a question: the setting by its name in the
//! Settings app, a flow by when it runs and by what each of its steps asks alone. Whatever has no
//! name in the catalogue keeps the words of the caller, so that nothing is agreed to unseen
//! ("ui_theme" and "every 5m" stood in the dialog, G1, 25.12.2026).

use crate::shown::{cut, on_drives, shown, words, Drives, Say};
use ultar_bus::messages::agent_flows::FlowTrigger;
use ultar_bus::messages::settings::{ACTION_RESET, ACTION_SET};
use ultar_bus::messages::sysdialog::ActionSubject;
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::{Text, TextArg};

/// The helper's tool that changes a setting.
const SETTING: &str = "setting_set";
/// The helper's tool that keeps a flow.
const FLOW: &str = "flow_save";
/// Tools whose one argument switches something on or off.
const SWITCHES: [&str; 4] = ["wifi", "bluetooth", "airplane", "mute"];

fn arg<'a>(subject: &'a ActionSubject, name: &str) -> Option<&'a str> {
    let found = subject.args.iter().find(|(n, _)| n == name);
    found.map(|(_, value)| value.as_str())
}

/// The text of `key`, when the catalogue has it.
fn known(key: &str, say: Say<'_>) -> Option<String> {
    let said = say(&Text::key(key));
    (said != key).then_some(said)
}

/// The words for a subject of this file (`None`: another one, or it has no name).
pub(crate) fn named(subject: &ActionSubject, drives: Drives<'_>, say: Say<'_>) -> Option<Text> {
    match subject.tool.as_str() {
        SETTING | ACTION_SET | ACTION_RESET => setting(subject, say),
        FLOW => flow(subject, drives, say),
        "media" => {
            let key = format!("agent.change.media_{}", arg(subject, "button")?);
            known(&key, say).map(|_| Text::key(&key))
        }
        tool if SWITCHES.contains(&tool) => {
            let on = if on_of(arg(subject, "on")?)? {
                "on"
            } else {
                "off"
            };
            Some(Text::key(&format!("agent.change.{tool}_{on}")))
        }
        _ => None,
    }
}

fn on_of(value: &str) -> Option<bool> {
    match value {
        "true" | "on" | "1" => Some(true),
        "false" | "off" | "0" => Some(false),
        _ => None,
    }
}

/// How the catalogue calls the setting `key`, and the screen or app it is for where there is one
/// for each (`display.eDP-1.scale`: `display.scale` of `eDP-1`).
fn stem_of(key: &str, say: Say<'_>) -> Option<(String, Option<String>)> {
    let there = |stem: &str| known(&format!("settings.{stem}.label"), say).is_some();
    if there(key) {
        return Some((key.to_owned(), None));
    }
    let parts: Vec<&str> = key.split('.').collect();
    (1..parts.len().saturating_sub(1)).find_map(|at| {
        let mut rest = parts.clone();
        let one = rest.remove(at).to_owned();
        let stem = rest.join(".");
        there(&stem).then_some((stem, Some(one)))
    })
}

/// A setting by its panel and its name, and what it gets: a switch is switched on or off, a
/// choice has its name, everything else its value. The settings service asks in its own words
/// (only an administrator changes it).
fn setting(subject: &ActionSubject, say: Say<'_>) -> Option<Text> {
    let (stem, of) = stem_of(arg(subject, "key")?, say)?;
    let panel = arg(subject, "panel").and_then(|id| known(&format!("settings.panel.{id}"), say));
    let mut place = panel.map_or_else(String::new, |panel| format!("{panel} › "));
    place.push_str(&known(&format!("settings.{stem}.label"), say)?);
    if let Some(of) = of {
        place.push_str(&format!(" ({of})"));
    }
    let on = match arg(subject, "on") {
        Some(on) => Some(on_of(on)?),
        None => None,
    };
    let value = arg(subject, "value").map(|value| {
        let choice = known(&format!("settings.{stem}.choice.{value}"), say);
        choice.unwrap_or_else(|| cut(value, say))
    });
    if subject.tool == SETTING {
        return Some(match on {
            Some(true) => words("agent.change.setting_on", vec![place]),
            Some(false) => words("agent.change.setting_off", vec![place]),
            None => words("agent.change.setting", vec![place, value?]),
        });
    }
    let switched = |on| {
        known(
            if on {
                "agent.change.on"
            } else {
                "agent.change.off"
            },
            say,
        )
    };
    let gets = match on {
        Some(on) => switched(on),
        None => value,
    };
    let args = [Some(place), gets].into_iter().flatten().collect();
    Some(words(&subject.tool, args))
}

/// When a flow runs, in words.
pub fn when(trigger: &FlowTrigger) -> Text {
    let with = |key: &str, arg: String| words(key, vec![arg]);
    match trigger {
        FlowTrigger::Manual => Text::key("agent.when.manual"),
        FlowTrigger::Every { minutes: 60 } => Text::key("agent.when.hour"),
        FlowTrigger::Every { minutes } if minutes % 60 == 0 => {
            with("agent.when.hours", (minutes / 60).to_string())
        }
        FlowTrigger::Every { minutes } => with("agent.when.minutes", minutes.to_string()),
        FlowTrigger::Daily { minute } => {
            let time = format!("{:02}:{:02}", minute / 60, minute % 60);
            with("agent.when.daily", time)
        }
        FlowTrigger::Message => Text::key("agent.when.message"),
        FlowTrigger::Device => Text::key("agent.when.device"),
        FlowTrigger::Folder { name, .. } => with("agent.when.folder", name.clone()),
    }
}

/// What a flow does: each step in the words of its own question, numbered when there are more.
pub fn steps(steps: &[ActionSubject], drives: Drives<'_>, say: Say<'_>) -> String {
    let told = steps.iter().map(|step| say(&shown(step, drives, say)));
    let told: Vec<String> = told.collect();
    if let [one] = told.as_slice() {
        return one.clone();
    }
    let lines = told.iter().enumerate();
    let lines = lines.map(|(i, step)| format!("\n{}. {step}", i + 1));
    lines.collect()
}

/// Whether one of `steps` is about a drive, so that its words need the drive's name.
pub fn on_a_drive(steps: &[ActionSubject]) -> bool {
    let nothing = VolumesState::default();
    let mut drives = steps.iter().flat_map(|step| on_drives(step, &nothing));
    drives.next().is_some()
}

/// The steps of the flow `subject` keeps; `None`: no flow, none that can be read, an empty one,
/// or one with a flow in it.
pub(crate) fn steps_of(subject: &ActionSubject) -> Option<Vec<ActionSubject>> {
    let steps = arg(subject, "steps").filter(|_| subject.tool == FLOW)?;
    let steps: Vec<ActionSubject> = serde_json::from_str(steps).ok()?;
    let odd = steps.is_empty() || steps.iter().any(|step| step.tool == FLOW);
    (!odd).then_some(steps)
}

fn flow(subject: &ActionSubject, drives: Drives<'_>, say: Say<'_>) -> Option<Text> {
    let trigger: FlowTrigger = serde_json::from_str(arg(subject, "when")?).ok()?;
    let list = steps_of(subject)?;
    let name = cut(arg(subject, "name")?, say);
    let key = subject.text().key;
    let when = say(&when(&trigger));
    // (a model may have taken the name from a document: nothing in it stays hidden)
    let told = Text::key(&key).with(TextArg::name(&name));
    let told = told.with(TextArg::Verbatim(when));
    let steps = steps(&list, drives, say);
    Some(told.with(TextArg::Verbatim(cut(&steps, say))))
}

#[cfg(test)]
#[path = "named_tests.rs"]
mod tests;
