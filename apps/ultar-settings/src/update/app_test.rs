//! Clicks of Sharing › "Test your application" (OFFEN-PLAN 5.16): name an application, start –
//! the service asks an administrator in the system dialog –, stop, and look at the decisions of
//! the gate. The page follows the test while it runs.

use super::{Ctl, Outcome};
use crate::action::Act;
use crate::service::Ports;
use crate::state::{State, SubPage};
use ultar_bus::messages::apptest::{AppToTest, Phase, StartTest, Started, TestState};
use ultar_ui::event::ActionKind;
use ultar_ui::ui::NodeId;

/// Reads the report (`None` in the state: no test mode on this device).
pub fn load(state: &mut State, ports: &mut Ports) {
    let view = &mut state.more.developer.test;
    let told = ports.system.app_test().told();
    match ports.system.app_test().report() {
        Ok(report) => {
            let phase = report.end.map_or(view.phase(), Phase::Ended);
            let known = told.or(view.state).unwrap_or(TestState {
                phase,
                sent: report.sent,
                ..TestState::default()
            });
            (view.state, view.report) = (Some(known), report);
        }
        Err(_) => view.state = None,
    }
}

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::TestAddress | Act::TestPorts | Act::TestStart | Act::TestStop | Act::TestJournal
    )
}

/// Hands the wish to the service, which answers when it has looked the name up.
fn start(c: &mut Ctl<'_>) -> Outcome {
    let view = &mut c.state.more.developer.test;
    if view.busy() {
        return Outcome::default();
    }
    let wish = StartTest {
        apps: vec![AppToTest {
            address: view.address.trim().to_owned(),
            ports: view.ports.trim().to_owned(),
        }],
        ..StartTest::default()
    };
    view.refused = None;
    match c.ports.system.app_test().start(wish) {
        Ok(()) => {
            view.starting = true;
            Outcome::rebuild()
        }
        Err(e) => Outcome::error(&e),
    }
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, node: NodeId, kind: ActionKind) -> Outcome {
    use ActionKind::{Activated, Submitted, TextChanged};
    match (act, kind) {
        (Act::TestAddress | Act::TestPorts, TextChanged) => {
            let typed = c.ui.text(node).map(str::to_owned).unwrap_or_default();
            let view = &mut c.state.more.developer.test;
            match act {
                Act::TestAddress => view.address = typed,
                _ => view.ports = typed,
            }
            Outcome::default()
        }
        (Act::TestAddress | Act::TestPorts, Submitted) | (Act::TestStart, Activated) => start(c),
        (Act::TestStop, Activated) => match c.ports.system.app_test().stop() {
            Ok(()) => {
                load(c.state, c.ports);
                Outcome::rebuild()
            }
            Err(e) => Outcome::error(&e),
        },
        (Act::TestJournal, Activated) => {
            let view = &mut c.state.more.developer.test;
            view.journal = !view.journal;
            Outcome::rebuild()
        }
        _ => Outcome::default(),
    }
}

/// The service's answer to a wish, and the steps of the test while the page is open.
pub fn poll(c: &mut Ctl<'_>) -> Option<Outcome> {
    let mut changed = false;
    if c.state.more.developer.test.starting {
        if let Some(answer) = c.ports.system.app_test().started() {
            let view = &mut c.state.more.developer.test;
            view.starting = false;
            match answer {
                Ok(Started::Asked) => {}
                Ok(Started::Refused(why)) => view.refused = Some(why),
                Err(e) => return Some(Outcome::error(&e)),
            }
            changed = true;
        }
    }
    if c.state.sub == SubPage::AppTest {
        if let Some(told) = c.ports.system.app_test().told() {
            let view = &mut c.state.more.developer.test;
            view.state = Some(told);
            if let Ok(report) = c.ports.system.app_test().report() {
                view.report = report;
            }
            changed = true;
        }
    }
    changed.then(Outcome::rebuild)
}
