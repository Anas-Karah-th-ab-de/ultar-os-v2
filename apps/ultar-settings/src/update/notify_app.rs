//! The switches of the page of one app below Settings › Notifications.

use super::{load_panels, Ctl, Outcome};
use crate::action::Act;
use crate::state::SubPage;
use crate::view::notify_app::KINDS;
use ultar_bus::messages::notify_show::app_setting;
use ultar_bus::messages::settings::SettingValue;
use ultar_ui::event::ActionKind;

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(act, Act::NotifyApp(_))
}

/// Stores a switch for the open app; the page shows what the service holds then.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    let (Act::NotifyApp(what), ActionKind::Toggled(on)) = (act, kind) else {
        return Outcome::default();
    };
    let SubPage::NotifyApp(n) = c.state.sub else {
        return Outcome::default();
    };
    let app = c.state.more.apps.get(n).map(|a| a.id.as_str());
    let key = app.and_then(|app| app_setting(app, KINDS.get(what)?));
    let Some(key) = key else {
        return Outcome::default();
    };
    let result = c.ports.settings.set(&key, SettingValue::Flag(on));
    load_panels(c.state, c.ports);
    match result {
        Ok(()) => Outcome::rebuild(),
        Err(e) => Outcome {
            rebuild: true,
            ..Outcome::error(&e)
        },
    }
}
