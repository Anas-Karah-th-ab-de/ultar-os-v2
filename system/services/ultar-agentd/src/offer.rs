//! Which tools the model is offered: only those that can work here and now (OFFEN-PLAN 5,
//! tool inventory in `docs/integration/ultar-agentd.md`).
//!
//! A tool of an app that is not installed, of a paired device when none is paired, or of the
//! notes while nothing may be kept can only fail: a small model tries it all the same and the
//! person waits for nothing. Such a tool is left out of the list the model gets, and the rules
//! say in one line what is missing, so the model can tell the person. Leaving a tool out is no
//! protection and closes nothing – that is [`Limits::closes`](crate::tools::Limits::closes); a
//! flow or a model that names it anyway gets the tool's own clear answer.

use crate::tools::{Limits, Tool, TOOLS, WORKSHOP};
use ultar_bus::messages::doc_actions::{DOC, PDF, SHEET};
use ultar_bus::messages::{appbuilder, codewerk, office};

/// What a tool needs to be able to work at all.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Needs {
    /// One of these apps is installed.
    App(&'static [&'static str]),
    /// A paired device.
    Device,
    /// A folder for flows.
    Flows,
    /// Notes and tasks may be kept (not incognito).
    Notes,
    /// Nothing beyond the system.
    Nothing,
}

fn needs(tool: &str) -> Needs {
    match tool {
        "office_tools" | "office_read" | "office_change" => Needs::App(&[office::APP]),
        "file_open" => Needs::App(&[PDF, SHEET, DOC, office::APP]),
        "file_read" => Needs::App(&[PDF, SHEET, DOC]),
        "file_search" => Needs::App(&[PDF]),
        "sheet_write" | "sheet_add" => Needs::App(&[SHEET]),
        "doc_insert" | "doc_replace" => Needs::App(&[DOC]),
        "store_show" => Needs::App(&["store"]),
        "check_project" | "build_package" | "install_package" | "app_start" | "app_change"
        | "app_templates" | "app_show" => Needs::App(&[appbuilder::APP]),
        "workshop" => Needs::App(&[codewerk::APP]),
        name if WORKSHOP.contains(&name) => Needs::App(&[codewerk::APP]),
        "continue_on" | "send_file" | "ask_device" => Needs::Device,
        "flows" | "flow_save" | "flow_run" | "flow_delete" => Needs::Flows,
        "remember" | "recall" | "forget" | "task_add" | "tasks" | "task_done" | "task_delete" => {
            Needs::Notes
        }
        _ => Needs::Nothing,
    }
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
}

impl Here {
    /// With the apps the launcher lists now (left unknown when it does not answer).
    pub fn with_apps(mut self, client: &ultar_bus::Client) -> Self {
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
        ];
        Here {
            apps: Some(apps.iter().map(|a| (*a).to_owned()).collect()),
            device: true,
            flows: true,
            notes: true,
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
        ] {
            assert!(!rules.contains(&format!("- {gone}(")), "{gone}");
        }
        for there in ["file_read", "file_search", "store_show", "flows", "devices", "wifi"] {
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
