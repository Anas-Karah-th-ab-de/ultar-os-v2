//! Sharing the internet on the Network page (`net.set_hotspot`): every switch and choice goes to the
//! network service at once, which keeps it and says where it stands (`net.hotspot`).

use super::{ask, close, dialog_error, fields, Ctl, Outcome};
use crate::action::Act;
use crate::service::connect::NetCall;
use crate::service::Ports;
use crate::state::{DialogPurpose, State};
use crate::view::net_share::{chosen, ports, BANDS};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::{HotspotPhase, HotspotSettings, SetHotspot};
use ultar_bus::Text;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// `true` for the actions of this part.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::NetShare
            | Act::NetSharePort
            | Act::NetShareLan
            | Act::NetShareStart
            | Act::NetShareBand
            | Act::NetShareWifi
            | Act::NetSharePassword
    )
}

/// Reads `net.hotspot` (`None`: the service does not tell it).
pub fn load(state: &mut State, ports: &mut Ports) {
    state.status.lines.hotspot = ports.status.hotspot().ok();
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    use ActionKind::{Activated, Selected, Toggled};
    match (act, kind) {
        (Act::NetShare, Toggled(on)) => set(c, Some(on), None, |_| {}),
        (Act::NetShareLan, Toggled(on)) => set(c, None, None, |s| s.lan = on),
        (Act::NetShareStart, Toggled(on)) => set(c, None, None, |s| s.at_start = on),
        (Act::NetSharePort, Selected(i)) => {
            let all = c
                .state
                .status
                .lines
                .hotspot
                .as_ref()
                .map(ports)
                .unwrap_or_default();
            match all.into_iter().nth(i) {
                Some((name, _)) => set(c, None, None, |s| s.interface = Some(name)),
                None => Outcome::default(),
            }
        }
        (Act::NetShareBand, Selected(i)) => match BANDS.get(i) {
            Some(band) => set(c, None, None, |s| s.band = *band),
            None => Outcome::default(),
        },
        (Act::NetShareWifi, Activated) => ask(c.state, DialogPurpose::NetShare),
        (Act::NetSharePassword, Activated) => password(c),
        _ => Outcome::default(),
    }
}

/// Shows the password a guest has to type, or hides it again.
fn password(c: &mut Ctl<'_>) -> Outcome {
    let shown = &mut c.state.status.lines.hotspot_password;
    if shown.take().is_none() {
        match c.ports.status.hotspot_password() {
            Ok(password) => *shown = password,
            Err(e) => return Outcome::error(&e),
        }
    }
    Outcome::rebuild()
}

/// The typed name and password of the guests' Wi-Fi (`None`: left as it is), or the text of what is
/// wrong.
pub fn read(name: &str, password: &str) -> Result<(Option<String>, Option<Secret>), &'static str> {
    let given = |t: &str| Some(t.to_owned()).filter(|t| !t.is_empty());
    let name = given(name.trim());
    if name
        .as_ref()
        .is_some_and(|n| n.len() > 32 || n.chars().any(char::is_control))
    {
        return Err("app.settings.wifi.hidden.name_error");
    }
    let printable = |p: &String| p.bytes().all(|b| (0x20..0x7f).contains(&b));
    let password = given(password);
    if password
        .as_ref()
        .is_some_and(|p| !(8..=63).contains(&p.len()) || !printable(p))
    {
        return Err("app.settings.net.share.wifi.error");
    }
    Ok((name, password.map(Secret::new)))
}

/// "Use" in the dialog.
pub fn dialog_ok(c: &mut Ctl<'_>) -> Outcome {
    let typed = fields(c);
    let field = |i: usize| typed.get(i).map_or("", String::as_str);
    let (name, password) = match read(field(0), field(1)) {
        Ok(given) => given,
        Err(key) => return dialog_error(c.state, Text::key(key)),
    };
    close(c.state);
    c.state.status.lines.hotspot_password = None;
    let named = |s: &mut HotspotSettings| s.ssid = name.unwrap_or_else(|| s.ssid.clone());
    Outcome {
        dialog: true,
        ..set(c, None, password, named)
    }
}

/// Gives the service what `change` makes of the settings (`on`: `None` as before).
fn set(
    c: &mut Ctl<'_>,
    on: Option<bool>,
    password: Option<Secret>,
    change: impl FnOnce(&mut HotspotSettings),
) -> Outcome {
    let Some(h) = c.state.status.lines.hotspot.clone() else {
        return Outcome::default();
    };
    let mut settings = h.settings.clone();
    settings.interface = ports(&h).into_iter().nth(chosen(&h)).map(|p| p.0);
    change(&mut settings);
    let set = SetHotspot {
        on: on.unwrap_or(h.phase != HotspotPhase::Off),
        settings: Some(settings),
        password,
    };
    let result = c.ports.status.change_net(NetCall::Hotspot(Box::new(set)));
    load(c.state, c.ports);
    Outcome {
        rebuild: true,
        toast: result.err().map(|e| (Tone::Danger, e.text())),
        ..Outcome::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_and_a_password_are_checked_and_what_is_empty_stays() {
        assert_eq!(read(" ", ""), Ok((None, None)));
        let given = read(" Bei Anna ", "lang genug").unwrap();
        assert_eq!(given.0.as_deref(), Some("Bei Anna"));
        assert_eq!(given.1.as_ref().map(Secret::expose), Some("lang genug"));
        assert!(read(&"ü".repeat(17), "").is_err_and(|e| e.ends_with("name_error")));
        for wrong in ["1234567", &"x".repeat(64), "mit Umläuten"] {
            assert!(
                read("", wrong).is_err_and(|e| e.ends_with("wifi.error")),
                "{wrong}"
            );
        }
    }
}
