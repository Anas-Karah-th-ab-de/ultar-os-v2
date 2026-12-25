//! The list behind the recording tile of the bar (UI plan §3.3): who uses the camera, the
//! microphone or the screen now – from the services that hand them out – each app with
//! "Stop" (its windows are asked to close), a remote view of the mesh with "Stop" (it ends
//! on both devices), and the way to Privacy & security.

use super::bar::{launch, SETTINGS};
use super::{Effect, Opening, Outcome, Shell};
use crate::model::services::Call;
use crate::model::signs::User;
use ultar_surface::proto::WindowAction;
use ultar_ui::icon::IconId;
use ultar_ui::text::plain_name;
use ultar_ui::widgets::{Label, Menu, MenuItem};

/// Info lines are `WHO_BASE + index`, "Stop" items `STOP_BASE + index`.
const WHO_BASE: u32 = 500;
const STOP_BASE: u32 = 600;
/// Privacy & security in Settings.
const PRIVACY: u32 = 700;

/// The name the person knows (never a raw id while one is known): the app's name from the
/// catalog, else the title of its window, else what was reported (a device's name).
fn name_of(s: &Shell, user: &User) -> String {
    if !user.app {
        return plain_name(&user.name).into_owned();
    }
    let suffix = format!(".{}", user.name);
    let listed =
        s.d.catalog
            .iter()
            .find(|a| a.id == user.name || a.id.ends_with(&suffix));
    if let Some(app) = listed {
        return app.display_name(&s.tr);
    }
    let window = s.d.windows.iter().find(|w| w.app_id == user.name);
    window.map_or_else(|| user.name.clone(), |w| w.title.clone())
}

/// The menu.
pub(super) fn build(s: &Shell) -> Menu {
    let mut items = Vec::new();
    for (i, user) in s.d.svc.signs.users().iter().enumerate() {
        let who = name_of(s, user);
        // one line per user: what it is, and – where it can be – that choosing it stops it
        let line = Label::key_with(user.sensor.key(), &[("who", &who)]);
        if user.app || user.sensor.remote() {
            let what = line.resolve(&s.tr);
            let stop = Label::key_with("desk.signs.stop_what", &[("what", &what)]);
            items.push(MenuItem::new(STOP_BASE + i as u32, stop).icon(IconId::Close));
        } else {
            items.push(MenuItem::new(WHO_BASE + i as u32, line).disabled());
        }
    }
    items.push(MenuItem::new(PRIVACY, Label::key("desk.signs.privacy")).separated());
    Menu::new(items)
}

/// A chosen item: "Stop" asks every window of that app to close.
pub(super) fn chosen(s: &mut Shell, id: u32) -> Outcome {
    if id == PRIVACY {
        return launch(s, SETTINGS, Opening::settings_page("privacy"));
    }
    let users = s.d.svc.signs.users();
    let Some(user) = id
        .checked_sub(STOP_BASE)
        .and_then(|i| users.get(i as usize))
        .filter(|u| u.app || u.sensor.remote())
    else {
        return Outcome::none();
    };
    if !user.app {
        // the remote view ends on both devices (`mesh.view_stop`)
        return Outcome::effect_and_close(Effect::Service(Call::ViewStop));
    }
    Outcome {
        effects: s
            .d
            .windows
            .iter()
            .filter(|w| w.app_id == user.name)
            .map(|w| Effect::Window(w.id, WindowAction::Close))
            .collect(),
        bar: true,
        popup: true,
    }
}
