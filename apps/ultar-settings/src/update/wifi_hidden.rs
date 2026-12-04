//! The dialog of a hidden network: the name (field 0), the security, the password (field 1)
//! and "save". What is missing is said at its field; a complete step goes out as one
//! `net.join_hidden` (the service probes for the name) and is answered like any join.

use super::{close, start, Ctl, Outcome};
use crate::action::Act;
use crate::service::connect::JoinCall;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::WifiSecurity;
use ultar_netui::HiddenProblem;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Label;

/// Cancel closes the dialog; Connect (or Enter in a field) checks the step and joins.
pub fn hidden_dialog(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    if act == Act::DialogCancel || kind == ActionKind::Closed {
        c.state.status.wifi.cancel_join();
        return close(c.state);
    }
    let text = |c: &Ctl<'_>, i: usize| {
        let field = c.view.dialog_fields.get(i).copied();
        field
            .and_then(|f| c.ui.text(f).ok())
            .unwrap_or_default()
            .to_owned()
    };
    let (name, password) = (text(c, 0), text(c, 1));
    for f in c.view.dialog_fields.clone() {
        let _ = c.ui.set_error(f, None);
    }
    let begun = c
        .state
        .status
        .wifi
        .begin_hidden(&name, !password.is_empty());
    let (ssid, security, remember) = match begun {
        Ok(Some(step)) => step,
        Ok(None) => return Outcome::default(),
        Err(problem) => {
            let (at, key) = match problem {
                HiddenProblem::Name => (0, "app.settings.wifi.hidden.name_error"),
                HiddenProblem::Password => (1, "app.settings.wifi.join.empty"),
            };
            if let Some(f) = c.view.dialog_fields.get(at).copied() {
                let _ = c.ui.set_error(f, Some(Label::key(key)));
                let _ = c.ui.focus(f);
            }
            return Outcome::default();
        }
    };
    let secret = (security != WifiSecurity::Open).then(|| Secret::new(password));
    let join = JoinCall {
        ssid,
        secret,
        remember,
        hidden: Some(security),
    };
    start(c, join)
}
