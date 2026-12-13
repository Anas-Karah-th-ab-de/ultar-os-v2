//! The workshop's tools (WERKSTATT-PLAN W3/W5): typed calls to the bus service `codewerk`,
//! which the Code-Werkstatt offers from its own cell (`ultar-codewerk-agent`), started by the
//! launcher when a call finds nobody – as the App-Builder's.
//!
//! The service programs an app in Rust (sources judged before they are written, built and
//! tested offline with the toolchain of its package) and studies a Windows program to rebuild
//! it. Packing and installing stay the App-Builder's dangerous tools, confirmed by the person.

use crate::toolbox::{done, BusTools};
use crate::toolbox_office::away;
use crate::tools::{Call as ToolCall, Outcome, CODEWERK_AWAY, WORKSHOP};
use std::time::Duration;
use ultar_bus::messages::codewerk::{self, Act};
use ultar_bus::BusError;

/// What a failed call tells the model.
fn failure(error: &BusError) -> &'static str {
    if away(error) {
        CODEWERK_AWAY
    } else {
        "the Code-Werkstatt could not do this (an argument too long or unknown)"
    }
}

impl BusTools<'_> {
    /// The workshop's tools; `None` for every other tool.
    pub(crate) fn run_codewerk(&self, name: &str, call: &ToolCall) -> Option<Outcome> {
        if !WORKSHOP.contains(&name) {
            return None;
        }
        let act = Act {
            tool: name.to_owned(),
            args: call
                .args
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        };
        let wait = Duration::from_millis(codewerk::CALL_TIMEOUT_MS);
        Some(match self.wake(codewerk::APP, &act, wait) {
            Ok(reply) => done(reply.ok, &reply.text),
            Err(error) => done(false, failure(&error)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::{find, Risk};
    use ultar_bus::messages::agent::Area;

    #[test]
    fn the_workshop_tools_are_the_services_tools() {
        assert_eq!(WORKSHOP.to_vec(), codewerk::TOOLS.to_vec());
        for name in WORKSHOP {
            let tool = find(name).unwrap();
            assert_eq!(tool.area, Area::Apps, "{name}");
            assert_ne!(tool.risk, Risk::Dangerous, "{name}");
        }
        let manifest = include_str!("../../../../apps/ultar-codewerk/ultar-app.toml");
        for name in WORKSHOP {
            assert!(manifest.contains(&format!("\"{name}\"")), "{name}");
        }
    }

    #[test]
    fn a_missing_workshop_is_told_apart() {
        let gone = BusError::Remote(ultar_bus::ErrorCode::UnknownService);
        assert_eq!(failure(&gone), CODEWERK_AWAY);
        assert_eq!(
            crate::tools::fixed_answer(failure(&gone)),
            Some("agent.codewerk.unavailable")
        );
    }
}
