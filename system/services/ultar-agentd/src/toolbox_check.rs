//! What is looked at before anybody is asked, and what the question then names. Values that can
//! never work – a setting there is not, a volume of 300 – go back to the model with what would be
//! right, for a call of its own and for every step of a flow alike: a flow for a setting called
//! "ui_theme" was agreed to with the password and then failed at every run (G1, 25.12.2026).

use crate::flows::{self, Flow, Step};
use crate::toolbox::{done, flag, subject_of, BusTools, CALL_TIME, NO_SUCH_APP};
use crate::toolbox_device::AWAY;
use crate::toolbox_system::{accepted, closed, shown, value_of};
use crate::tools::{self, Call, Outcome, Tool, Toolbox};
use std::cmp::Reverse;
use ultar_bus::messages::agent::StepOutcome;
use ultar_bus::messages::launcher::{launcher_id, List};
use ultar_bus::messages::settings::{ItemInfo, ItemKind, PanelInfo, SettingValue};
use ultar_bus::messages::sysdialog::ActionSubject;

/// Most settings named to a model that made one up.
const NEAR: usize = 4;
const NOT_REACHABLE: &str = "the settings are not reachable";

/// A setting as a call means it.
pub(crate) struct Setting {
    /// The panel it stands on.
    pub(crate) panel: String,
    pub(crate) item: ItemInfo,
    /// The value it gets.
    pub(crate) value: SettingValue,
}

impl Setting {
    /// What the person is asked: the setting, its value as it is kept (a switch says `on`) and
    /// where they find it.
    pub(crate) fn subject(&self) -> ActionSubject {
        let switch = matches!(self.value, SettingValue::Flag(_));
        let gets = if switch { "on" } else { "value" };
        let args = [
            ("key", self.item.key.as_str()),
            (gets, &shown(&self.value)),
            ("panel", &self.panel),
        ];
        ActionSubject::new("setting_set", &args)
    }
}

/// The words of a key, or of a name made up for one (`ui_theme`: ui, theme).
fn words(key: &str) -> Vec<String> {
    let words = key.split(|c: char| !c.is_alphanumeric());
    let words = words.filter(|w| !w.is_empty());
    words.map(str::to_lowercase).collect()
}

/// Whether `item` has a choice called `value`.
fn has_choice(item: &ItemInfo, value: &str) -> bool {
    matches!(&item.kind, ItemKind::Choice { choices } if choices.iter().any(|c| c.id == value))
}

/// What a model is told of a setting there is not: that nothing was changed, and which ones share
/// a word with `key` or know `value` (`ui_theme` = light: `appearance.theme`). Nothing is guessed
/// and set.
pub(crate) fn no_setting(panels: &[PanelInfo], key: &str, value: &str) -> String {
    let asked = words(key);
    let fit = |item: &ItemInfo| {
        let own = words(&item.key);
        let shared = asked.iter().filter(|word| own.contains(word)).count();
        let choice = asked.iter().any(|word| has_choice(item, word));
        shared + usize::from(choice) + usize::from(has_choice(item, value))
    };
    let mut near: Vec<(usize, &ItemInfo)> = panels
        .iter()
        .flat_map(|p| p.items.iter().filter(|i| closed(&p.id, i).is_none()))
        .map(|item| (fit(item), item))
        .filter(|(fit, _)| *fit > 0)
        .collect();
    // the ones that fit best first, then the shortest key
    near.sort_by_key(|(fit, item)| (Reverse(*fit), item.key.len()));
    near.truncate(NEAR);
    if near.is_empty() {
        return "no such setting; nothing was changed; settings_panels and settings_list tell the \
                keys"
            .to_owned();
    }
    let near = near
        .iter()
        .map(|(_, i)| format!("{} [{}]", i.key, accepted(&i.kind)));
    let near = near.collect::<Vec<_>>().join(", ");
    format!("no such setting; nothing was changed; settings with a name like it: {near}")
}

/// The values of `call` that no device takes, in words for the model.
fn no_value(tool: &str, call: &Call) -> Option<String> {
    let is_number = |text: &str| text.parse::<u8>().is_ok_and(|n| n <= 100);
    match tool {
        "mute" | "wifi" | "bluetooth" | "airplane" => {
            let none = flag(call.arg("on")).is_none();
            none.then(|| format!("{tool}: on is true or false"))
        }
        "set_volume" if !is_number(call.arg("percent")) => {
            Some("percent is a number from 0 to 100".to_owned())
        }
        "media" if !["play_pause", "next", "previous"].contains(&call.arg("button")) => {
            Some("button is play_pause, next or previous".to_owned())
        }
        _ => None,
    }
}

/// A step that cannot work: the step as it was written, and why, in words for the model.
pub(crate) struct Faulty {
    pub(crate) step: Step,
    pub(crate) why: String,
}

impl BusTools<'_> {
    /// The setting `key` with `value` for it; `Err`: why the helper does not set it.
    pub(crate) fn meant_setting(&self, key: &str, value: &str) -> Result<Setting, Outcome> {
        let Some(panels) = self.panels() else {
            return Err(done(false, NOT_REACHABLE));
        };
        let found = panels.iter().find_map(|p| {
            let item = p.items.iter().find(|i| i.key == key)?;
            Some((p.id.clone(), item.clone()))
        });
        let Some((panel, item)) = found else {
            return Err(done(false, &no_setting(&panels, key, value)));
        };
        if let Some(why) = closed(&panel, &item) {
            return Err((StepOutcome::NotAllowed, why.to_owned()));
        }
        let Some(value) = value_of(&item.kind, value) else {
            let kind = accepted(&item.kind);
            return Err(done(false, &format!("{key} accepts: {kind}")));
        };
        Ok(Setting { panel, item, value })
    }

    /// The refusal of a call whose values can never work. Whether an app is there is asked only
    /// where the person would be asked next: a call that runs at once tells it by itself.
    pub(crate) fn values_refused(&self, tool: &Tool, call: &Call) -> Option<Outcome> {
        if tool.name == "setting_set" {
            let setting = self.meant_setting(call.arg("key"), call.arg("value"));
            return setting.err();
        }
        if call.tainted && matches!(tool.name, "open_app" | "close_app") {
            let app = launcher_id(call.arg("app"));
            let apps = self.client.call(&List {}, CALL_TIME).ok()?.apps;
            let ids: Vec<&str> = apps.iter().map(|a| a.app.as_str()).collect();
            let told = format!("{NO_SUCH_APP}{}", ids.join(", "));
            return (!ids.contains(&app)).then(|| done(false, &told));
        }
        no_value(tool.name, call).map(|why| done(false, &why))
    }

    /// What the person is asked about `call`, as it is shown to them.
    pub(crate) fn subject(&self, tool: &Tool, call: &Call) -> ActionSubject {
        if tool.name == "setting_set" {
            let setting = self.meant_setting(call.arg("key"), call.arg("value"));
            if let Ok(setting) = setting {
                return setting.subject();
            }
        }
        subject_of(tool, call)
    }

    /// `flow` as it may be kept: every step works as far as it can be told now, its slips are set
    /// right, and what the person agrees to stands beside it. `limits_too`: a step of an area the
    /// person closed is refused as well (a model asks; on the person's own page the area may be
    /// opened later).
    pub(crate) fn checked(&self, mut flow: Flow, limits_too: bool) -> Result<Flow, Faulty> {
        flow.shown.clear();
        for step in &mut flow.steps {
            let (call, subject) = self.step_checked(step, limits_too).map_err(|why| Faulty {
                step: step.clone(),
                why,
            })?;
            step.args = call.args;
            flow.shown.push(subject);
        }
        Ok(flow)
    }

    /// One step as a call after data from outside, which it is when it runs.
    fn step_checked(&self, step: &Step, limits_too: bool) -> Result<(Call, ActionSubject), String> {
        let tool = tools::find(&step.tool).ok_or_else(|| tools::unknown(&step.tool))?;
        if !flows::fits(tool) {
            return Err(format!(
                "a flow does not take it: what it finds would be told to nobody; a flow changes \
                 something, or uses one of {}",
                flows::TELLING.join(", ")
            ));
        }
        if limits_too {
            if let Some(why) = self.limits.closes(tool) {
                return Err(why.to_owned());
            }
            if self.limits.missing.contains(&tool.name) {
                return Err("it cannot work on this device now".to_owned());
            }
        }
        let call = self.mend(Call {
            tool: step.tool.clone(),
            args: step.args.clone(),
            tainted: true,
        });
        let device = match self.meant_device(&call) {
            // (it may be back when the flow runs)
            Err((_, why)) if why == AWAY => None,
            meant => meant.map_err(|(_, why)| why)?,
        };
        let (runs, named) = device
            .as_ref()
            .map_or((&call, &call), |d| (&d.call, &d.shown));
        self.refused_before_dialog(tool, runs)
            .map_err(|(_, why)| why)?;
        let subject = self.subject(tool, named);
        Ok((call, subject))
    }
}

/// What the person agrees to when `flow` is kept: its name, when it runs, and each step as the
/// action its own question would name.
pub(crate) fn flow_subject(flow: &Flow) -> ActionSubject {
    let when = serde_json::to_string(&flows::on_bus(&flow.trigger)).unwrap_or_default();
    let steps = serde_json::to_string(&flow.as_shown()).unwrap_or_default();
    ActionSubject::new(
        "flow_save",
        &[("name", &flow.name), ("when", &when), ("steps", &steps)],
    )
}

#[cfg(test)]
#[path = "toolbox_check_tests.rs"]
mod tests;
