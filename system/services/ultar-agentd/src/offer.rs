//! Which tools the model is offered: only those that can work here and now (OFFEN-PLAN 5,
//! tool inventory in `docs/archiv/integration/ultar-agentd.md`).
//!
//! A tool of an app that is not installed, of a part the device does not have, of a paired device
//! when none is paired, or of the notes while nothing may be kept can only fail: a small model tries it all the same and the
//! person waits for nothing. Such a tool is left out of the list the model gets, and the rules
//! say in one line what is missing, so the model can tell the person. Leaving a tool out is no
//! protection and closes nothing – that is [`Limits::closes`](crate::tools::Limits::closes); a
//! flow or a model that names it anyway gets the tool's own clear answer.

use crate::tools::{Limits, Tool, TOOLS, WORKSHOP};
use std::time::{Duration, Instant};
use ultar_bus::messages::audio::AudioState;
use ultar_bus::messages::bluetooth::BluetoothState;
use ultar_bus::messages::doc_actions::{DOC, PDF, SHEET};
use ultar_bus::messages::net::NetState;
use ultar_bus::messages::power::PowerActions;
use ultar_bus::messages::{appbuilder, codewerk, office, web_lookup};
use ultar_bus::{Client, Topic, TypedSubscription};

/// What a tool needs to be able to work at all.
#[derive(Clone, Copy, Debug)]
enum Needs {
    /// One of these apps is installed.
    App(&'static [&'static str]),
    /// A paired device.
    Device,
    /// A folder for flows.
    Flows,
    /// Notes and tasks may be kept (not incognito).
    Notes,
    /// This part of the device ([`Parts`]).
    Part(fn(&Parts) -> Option<bool>),
    /// Nothing beyond the system.
    Nothing,
}

fn needs(tool: &str) -> Needs {
    match tool {
        "office_tools" | "office_read" | "office_change" => Needs::App(&[office::APP]),
        "file_open" => Needs::App(&[PDF, SHEET, DOC, office::APP]),
        "file_read" => Needs::App(&[PDF, SHEET, DOC]),
        "file_search" | "find_documents" | "find_files" => Needs::App(&[PDF]),
        "web_lookup" => Needs::App(&[web_lookup::APP]),
        "sheet_write" | "sheet_add" => Needs::App(&[SHEET]),
        "doc_insert" | "doc_replace" => Needs::App(&[DOC]),
        "store_search" | "store_show" => Needs::App(&["store"]),
        "check_project" | "build_package" | "install_package" | "app_start" | "app_change"
        | "app_templates" | "app_show" => Needs::App(&[appbuilder::APP]),
        "workshop" => Needs::App(&[codewerk::APP]),
        name if WORKSHOP.contains(&name) => Needs::App(&[codewerk::APP]),
        "continue_on" | "send_file" | "ask_device" => Needs::Device,
        "flows" | "flow_save" | "flow_run" | "flow_delete" | "usual_save" | "start_usual"
        | "usual_delete" => Needs::Flows,
        "remember" | "recall" | "forget" | "task_add" | "tasks" | "task_done" | "task_delete" => {
            Needs::Notes
        }
        "wifi" => Needs::Part(|p| p.wifi),
        "bluetooth" => Needs::Part(|p| p.bluetooth),
        "airplane" => Needs::Part(|p| p.airplane),
        "set_volume" | "mute" => Needs::Part(|p| p.sound),
        "suspend" => Needs::Part(|p| p.suspend),
        "restart" => Needs::Part(|p| p.restart),
        "power_off" => Needs::Part(|p| p.power_off),
        _ => Needs::Nothing,
    }
}

/// How long the parts of the device are looked up: their states are retained, so they are there
/// at once or the service is not.
const PARTS_TIME: Duration = Duration::from_millis(200);

/// What this device has, as its services say (`None`: the service has not said).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Parts {
    /// A Wi-Fi radio.
    pub wifi: Option<bool>,
    /// A Bluetooth radio.
    pub bluetooth: Option<bool>,
    /// Radios airplane mode can switch.
    pub airplane: Option<bool>,
    /// A sound output.
    pub sound: Option<bool>,
    /// It can sleep.
    pub suspend: Option<bool>,
    /// It can restart.
    pub restart: Option<bool>,
    /// It can switch itself off.
    pub power_off: Option<bool>,
}

impl Parts {
    fn of(client: &Client) -> Self {
        let net = client.subscribe::<NetState>().ok();
        let bluetooth = client.subscribe::<BluetoothState>().ok();
        let sound = client.subscribe::<AudioState>().ok();
        let power = client.subscribe::<PowerActions>().ok();
        let end = Instant::now() + PARTS_TIME;
        let net = net.and_then(|s| soon(&s, end));
        let power = power.and_then(|s| soon(&s, end));
        Self {
            wifi: net.as_ref().map(|n| n.wifi_present),
            bluetooth: bluetooth.and_then(|s| soon(&s, end)).map(|b| b.present),
            airplane: net.as_ref().map(|n| n.airplane_possible),
            sound: sound.and_then(|s| soon(&s, end)).map(|a| a.present),
            suspend: power.as_ref().map(|p| p.suspend),
            restart: power.as_ref().map(|p| p.restart),
            power_off: power.as_ref().map(|p| p.power_off),
        }
    }
}

fn soon<T: Topic>(state: &TypedSubscription<T>, end: Instant) -> Option<T> {
    state
        .recv_timeout(end.saturating_duration_since(Instant::now()))
        .ok()
}

/// What is here for the tools now.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Here {
    /// The installed apps by launcher id (`None`: the launcher did not answer – not known).
    pub apps: Option<Vec<String>>,
    /// A device is paired.
    pub device: bool,
    /// Flows are kept.
    pub flows: bool,
    /// Notes and tasks are kept (not incognito).
    pub notes: bool,
    /// What the device has.
    pub parts: Parts,
}

impl Here {
    /// With the apps the launcher lists now and the parts the services report (what nobody tells
    /// stays unknown).
    pub fn looked_up(mut self, client: &Client) -> Self {
        self.parts = Parts::of(client);
        let list = ultar_bus::messages::launcher::List {};
        let answer = client.call(&list, crate::toolbox::CALL_TIME);
        self.apps = answer
            .ok()
            .map(|list| list.apps.into_iter().map(|a| a.app).collect());
        self
    }
}

/// The tools that cannot work with what is `here`. What is not known is not held against a
/// tool.
pub fn missing(here: &Here) -> Vec<&'static str> {
    let lacks = |tool: &&Tool| match needs(tool.name) {
        Needs::App(any) => here
            .apps
            .as_ref()
            .is_some_and(|there| !any.iter().any(|a| there.iter().any(|t| t == a))),
        Needs::Device => !here.device,
        Needs::Flows => !here.flows,
        Needs::Notes => !here.notes,
        Needs::Part(there) => there(&here.parts) == Some(false),
        Needs::Nothing => false,
    };
    TOOLS.iter().filter(lacks).map(|t| t.name).collect()
}

/// The line of the rules about what is missing (empty: nothing the person might ask for).
pub fn told(limits: &Limits) -> String {
    let gone = |tool: &str| limits.missing.contains(&tool);
    let mut list = Vec::new();
    for (tool, what) in [
        ("office_read", "Ultar Office"),
        ("app_start", "the App-Builder (making apps)"),
        ("workshop", "the Code-Werkstatt (programming apps)"),
        ("file_read", "an app that reads documents"),
    ] {
        if gone(tool) {
            list.push(what);
        }
    }
    let mut text = String::new();
    if !list.is_empty() {
        text.push_str(&format!(
            "Not installed on this device: {}; when the person needs one, say so and that the \
             Store has it. ",
            list.join(", ")
        ));
    }
    if gone("ask_device") {
        text.push_str("No device is paired with this one. ");
    }
    if gone("remember") {
        text.push_str("Notes and tasks are closed now (incognito). ");
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{system_prompt, workshop_prompt};
    use crate::tools::find;

    fn everything() -> Here {
        let apps = [
            office::APP,
            appbuilder::APP,
            codewerk::APP,
            PDF,
            SHEET,
            DOC,
            "store",
            web_lookup::APP,
        ];
        Here {
            apps: Some(apps.iter().map(|a| (*a).to_owned()).collect()),
            device: true,
            flows: true,
            notes: true,
            parts: Parts::default(),
        }
    }

    fn offered(here: &Here) -> String {
        let limits = Limits {
            missing: missing(here),
            ..Limits::default()
        };
        system_prompt(&limits)
    }

    #[test]
    fn with_everything_there_nothing_is_missing() {
        assert!(missing(&everything()).is_empty());
        assert!(!offered(&everything()).contains("Not installed"));
        // a launcher that did not answer hides nothing
        let unknown = Here {
            apps: None,
            ..everything()
        };
        assert!(missing(&unknown).is_empty());
    }

    #[test]
    fn a_tool_that_cannot_work_is_not_offered_and_the_model_knows_why() {
        // the desktop as it is delivered without Ultar Office: a PDF reader and the store
        let here = Here {
            apps: Some(vec![PDF.into(), "store".into(), "files".into()]),
            device: false,
            flows: true,
            notes: false,
            parts: Parts {
                wifi: Some(false),
                bluetooth: Some(true),
                suspend: Some(false),
                ..Parts::default()
            },
        };
        let rules = offered(&here);
        for gone in [
            "office_read",
            "office_change",
            "app_start",
            "check_project",
            "workshop",
            "sheet_write",
            "doc_insert",
            "ask_device",
            "send_file",
            "remember",
            "tasks",
            "wifi",
            "suspend",
        ] {
            assert!(!rules.contains(&format!("- {gone}(")), "{gone}");
        }
        for there in [
            "file_read",
            "file_search",
            "store_show",
            "flows",
            "devices",
            "bluetooth",
            "mute",
        ] {
            assert!(rules.contains(&format!("- {there}(")), "{there}");
        }
        assert!(rules.contains("Ultar Office"), "{rules}");
        assert!(rules.contains("No device is paired"), "{rules}");
        // the workshop's own rules hold no tool of a missing app either
        let limits = Limits {
            missing: missing(&here),
            ..Limits::default()
        };
        assert!(!workshop_prompt(&limits).contains("- code_write("));
    }

    /// Leaving a tool out closes nothing: what the person closed is asked elsewhere, and a tool
    /// that is only missing still gives its own answer when it is named.
    #[test]
    fn missing_is_not_closed() {
        let limits = Limits {
            missing: missing(&Here::default()),
            ..Limits::default()
        };
        assert!(limits.missing.contains(&"ask_device"));
        assert!(limits.closes(find("ask_device").unwrap()).is_none());
    }
}
