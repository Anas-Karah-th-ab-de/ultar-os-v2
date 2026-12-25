//! Clicks of the Apps, Storage and Updates pages and what the Users page reads: taking an
//! app's permission back through the launcher or having the person asked for it, the mounted
//! drives, and the updater's progress. The clicks of the Users page are in [`super::users`].

use super::{Ctl, Outcome};
use crate::action::Act;
use crate::service::Ports;
use crate::state::more::MoreState;
use crate::state::{State, SubPage};
use crate::view::names;
use ultar_bus::{Text, TextArg};
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// Reads what the page of settingsd panel `panel` shows besides its rows.
pub fn load(state: &mut State, ports: &mut Ports, panel: &str) {
    let more = &mut state.more;
    match panel {
        "users" => {
            match ports.system.users() {
                Ok(users) => (more.users, more.users_error) = (users, None),
                Err(e) => more.users_error = Some(e.text()),
            }
            more.auto_login_possible = ports.system.auto_login_possible();
        }
        // the page of one app knows it by its place in the list: that stays as it is there
        crate::view::notify_app::PANEL if state.sub == SubPage::None => apps(more, ports),
        "apps" => {
            super::net::load_for_apps(state, ports);
            let more = &mut state.more;
            apps(more, ports);
            // the default-app rows offer the installed apps that declare each kind
            // the first kind the launcher cannot answer ends the asking (no timeout per kind)
            more.candidates.clear();
            for kind in ultar_bus::messages::launcher::Kind::ALL {
                match ports.system.candidates(kind) {
                    Ok(apps) => more.candidates.push((kind.key(), apps)),
                    Err(_) => break,
                }
            }
        }
        "storage" => match ports.system.drives() {
            Ok(drives) => (more.drives, more.drives_error) = (drives, None),
            Err(e) => more.drives_error = Some(e.text()),
        },
        "updates" => state.drivers.firmware = ports.update.progress(),
        super::security::PANEL => super::security::load(state, ports),
        super::developer::PANEL => {
            super::developer::load(state, ports);
            super::app_test::load(state, ports);
        }
        "accessibility" => state.status.lines.reader = ports.settings.reader().ok(),
        _ => {}
    }
}

/// The installed apps with their permissions.
fn apps(more: &mut MoreState, ports: &mut Ports) {
    match ports.system.apps() {
        Ok(apps) => (more.apps, more.apps_view.error) = (apps, None),
        Err(e) => more.apps_view.error = Some(e.text()),
    }
}

/// `true` for the actions of these pages.
pub fn owns(act: Act) -> bool {
    matches!(act, Act::AppRevoke(_, _))
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    match (act, kind) {
        (Act::AppRevoke(app, permission), ActionKind::Toggled(false)) => revoke(c, app, permission),
        (Act::AppRevoke(app, permission), ActionKind::Toggled(true)) => give(c, app, permission),
        _ => Outcome::default(),
    }
}

fn named(state: &State, app: usize, permission: usize) -> Option<(String, String)> {
    let entry = state.more.apps.get(app)?;
    let (name, _) = entry.permissions.get(permission)?;
    Some((entry.id.clone(), name.clone()))
}

/// A permission switched on: the launcher asks the person in the system dialog. This app gives
/// none itself; until the answer is there the switches wait.
fn give(c: &mut Ctl<'_>, app: usize, permission: usize) -> Outcome {
    let Some((id, name)) = named(c.state, app, permission) else {
        return Outcome::default();
    };
    match c.ports.system.app_ask(&id, &name) {
        Ok(()) => c.state.more.apps_view.asking = Some(id),
        Err(e) => {
            return Outcome {
                rebuild: true,
                ..Outcome::error(&e)
            }
        }
    }
    poll(c).unwrap_or_else(Outcome::rebuild)
}

/// The person's answer in the system dialog, once it is there.
pub(super) fn poll(c: &mut Ctl<'_>) -> Option<Outcome> {
    c.state.more.apps_view.asking.as_ref()?;
    let answer = c.ports.system.app_asked()?;
    let app = c.state.more.apps_view.asking.take()?;
    if c.state.page() == crate::areas::PageKind::Panel("apps") {
        load(c.state, c.ports, "apps");
    }
    let toast = match answer {
        // what an app may reach is fixed when it starts
        Ok(reply) if reply.granted && reply.next_start => {
            let app = names::app_text(c.ui.translator(), &app);
            let text = Text::key("app.settings.apps.next_start");
            Some((Tone::Info, text.with(TextArg::Verbatim(app))))
        }
        Ok(_) => None,
        Err(e) => Some((Tone::Danger, e.text())),
    };
    Some(Outcome {
        rebuild: true,
        toast,
        ..Outcome::default()
    })
}

fn revoke(c: &mut Ctl<'_>, app: usize, permission: usize) -> Outcome {
    let Some((id, name)) = named(c.state, app, permission) else {
        return Outcome::default();
    };
    let result = c.ports.system.app_revoke(&id, &name);
    load(c.state, c.ports, "apps");
    match result {
        Ok(_) => Outcome::rebuild(),
        Err(e) => Outcome {
            rebuild: true,
            ..Outcome::error(&e)
        },
    }
}
