//! The badge "Helper" on the windows of the app the helper operates (UI plan §3.4, rule
//! R8): while a step works in an app, `agent.operating` names it; the shell marks that app's
//! windows and the mark goes when the step ends – whichever way it ends.

use ultar_bus::messages::agent_marks::Operating;
use ultar_bus::messages::{appbuilder, codewerk, office};
use ultar_bus::Client;

/// The app a tool works in (`None`: the tool works in no app's window).
pub fn operated_app(tool: &str) -> Option<&'static str> {
    match tool {
        "office_tools" | "office_read" | "office_change" => Some(office::APP),
        "check_project" | "build_package" | "install_package" | "app_start" | "app_change"
        | "app_templates" | "app_show" => Some(appbuilder::APP),
        name if crate::tools::WORKSHOP.contains(&name) => Some(codewerk::APP),
        name => crate::toolbox_docs::app_for(name),
    }
}

/// A step in an app: named while it lives, taken back when it is dropped.
pub struct Marked<'a> {
    client: &'a Client,
    on: bool,
}

impl<'a> Marked<'a> {
    /// The step with `tool` begins.
    pub fn begin(client: &'a Client, tool: &str) -> Self {
        let on = operated_app(tool).is_some_and(|app| client.publish(&Operating::of(app)).is_ok());
        Self { client, on }
    }
}

impl Drop for Marked<'_> {
    fn drop(&mut self) {
        if self.on {
            let _ = self.client.publish(&Operating::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_tools_of_an_app_mark_its_windows() {
        assert_eq!(operated_app("office_change"), Some(office::APP));
        assert_eq!(operated_app("office_read"), Some(office::APP));
        assert_eq!(operated_app("install_package"), Some(appbuilder::APP));
        assert_eq!(operated_app("set_volume"), None);
        assert_eq!(operated_app("open_app"), None, "opening is not operating");
    }
}
