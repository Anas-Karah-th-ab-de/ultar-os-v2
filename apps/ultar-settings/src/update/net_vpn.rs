//! The VPN and sharing the internet (Settings › Network): a tunnel is added from its WireGuard file –
//! chosen in Files, read, handed to the VPN service, which checks it and keeps its key –, switched
//! and removed; the hotspot is switched, named and given its password. The guests' password is
//! read only while the person wants to see it.

use super::{ask, close, dialog_error, fields, net, Ctl, Outcome};
use crate::action::NetAct;
use crate::service::{PortResult, Ports};
use crate::state::net::Picking;
use crate::state::{DialogPurpose, State};
use crate::view::net_share::BANDS;
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::filepick::Choice;
use ultar_bus::messages::net::{HotspotPhase, HotspotSettings, SetHotspot};
use ultar_bus::messages::vpn::{ImportOutcome, MAX_NAME};
use ultar_bus::{Text, TextArg};
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// Largest tunnel file read.
const MAX_CONF: u64 = 64 * 1024;
/// How often another name is tried when a tunnel of the name exists.
const TRIES: usize = 9;
/// Longest name of a hotspot in bytes (802.11).
const MAX_SSID: usize = 32;

/// Handles a click.
pub(super) fn handle(c: &mut Ctl<'_>, act: NetAct, kind: ActionKind) -> Outcome {
    use ActionKind::{Activated, Selected, Toggled};
    match (act, kind) {
        (NetAct::VpnImport, Activated) => net::choose(c, Picking::Vpn),
        (NetAct::VpnSwitch(n), Toggled(on)) => match tunnel(c.state, n) {
            Some(name) => {
                let result = c.ports.net.vpn_set(&name, on);
                changed(c, result)
            }
            None => Outcome::default(),
        },
        (NetAct::VpnRemove(n), Activated) => ask(c.state, DialogPurpose::VpnRemove(n)),
        (NetAct::Share, Toggled(on)) => {
            let set = SetHotspot {
                on,
                ..SetHotspot::default()
            };
            let result = c.ports.net.set_hotspot(set);
            changed(c, result)
        }
        (NetAct::ShareLan, Toggled(on)) => share(c, |s| s.lan = on),
        (NetAct::ShareAtStart, Toggled(on)) => share(c, |s| s.at_start = on),
        (NetAct::ShareBand, Selected(i)) => match BANDS.get(i) {
            Some(&band) => share(c, |s| s.band = band),
            None => Outcome::default(),
        },
        (NetAct::SharePassword, Activated) => password(c),
        (NetAct::ShareEdit, Activated) => ask(c.state, DialogPurpose::ShareEdit),
        _ => Outcome::default(),
    }
}

fn changed(c: &mut Ctl<'_>, result: PortResult<()>) -> Outcome {
    net::follow(c.state, c.ports);
    net::said(result)
}

fn tunnel(state: &State, n: usize) -> Option<String> {
    let vpn = state.status.lines.more.vpn.as_ref()?;
    vpn.profiles.get(n).map(|p| p.name.clone())
}

/// "Remove" was confirmed.
pub(super) fn remove(c: &mut Ctl<'_>, n: usize) -> Outcome {
    let name = tunnel(c.state, n);
    close(c.state);
    let result = match name {
        Some(name) => c.ports.net.vpn_remove(&name),
        None => Ok(()),
    };
    Outcome {
        dialog: true,
        ..changed(c, result)
    }
}

/// The name of a tunnel from the name of its file: `Büro Köln.conf` is `b-ro-k-ln` (small
/// letters, digits, `-` and `_`).
pub fn tunnel_name(file: &str) -> String {
    let stem = file.strip_suffix(".conf").unwrap_or(file).to_lowercase();
    let own = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    let sign = |c: char| if own(c) { c } else { '-' };
    let name: String = stem.chars().map(sign).take(MAX_NAME).collect();
    let words: Vec<&str> = name.split('-').filter(|w| !w.is_empty()).collect();
    match words.join("-") {
        name if name.is_empty() => "vpn".to_owned(),
        name => name,
    }
}

/// The `n`-th name tried for a tunnel called `name`: `name`, `name-2`, `name-3` …
fn another(name: &str, n: usize) -> String {
    if n == 0 {
        return name.to_owned();
    }
    let end = format!("-{}", n + 1);
    let keep: String = name.chars().take(MAX_NAME - end.len()).collect();
    format!("{keep}{end}")
}

fn import(ports: &mut Ports, choice: &Choice) -> PortResult<(String, ImportOutcome)> {
    let bytes = ports.picker.read(&choice.uri, MAX_CONF)?;
    let wanted = tunnel_name(&choice.name);
    // a file that is no text is none of these: the service says which line is wrong
    let config = Secret::new(String::from_utf8_lossy(&bytes).into_owned());
    let mut last = (wanted.clone(), ImportOutcome::Exists);
    for n in 0..TRIES {
        let name = another(&wanted, n);
        let outcome = ports.net.vpn_import(&name, config.clone())?;
        last = (name, outcome);
        if outcome != ImportOutcome::Exists {
            break;
        }
    }
    Ok(last)
}

/// What adding a tunnel came to, in words.
fn import_said(added: PortResult<(String, ImportOutcome)>) -> (Tone, Text) {
    let (name, outcome) = match added {
        Ok(added) => added,
        Err(e) => return (Tone::Danger, e.text()),
    };
    let key = match outcome {
        ImportOutcome::Done => {
            let added = Text::key("app.settings.net.vpn.added");
            return (Tone::Success, added.with(TextArg::Verbatim(name)));
        }
        ImportOutcome::Invalid { line: 0, .. } => "app.settings.net.vpn.no_conf",
        ImportOutcome::Invalid { line, .. } => {
            let wrong = Text::key("app.settings.net.vpn.bad_line");
            return (Tone::Danger, wrong.with(TextArg::Number(i64::from(line))));
        }
        ImportOutcome::TooMany | ImportOutcome::Exists => "app.settings.net.vpn.too_many",
        ImportOutcome::Unavailable => "app.settings.net.vpn.unavailable",
        ImportOutcome::Failed | ImportOutcome::BadName => "app.settings.net.vpn.not_saved",
    };
    (Tone::Danger, Text::key(key))
}

/// The chosen file of a tunnel: added, or why not.
pub(super) fn picked(state: &mut State, ports: &mut Ports, choice: &Choice) -> Outcome {
    let added = import(ports, choice);
    net::follow(state, ports);
    Outcome {
        rebuild: true,
        toast: Some(import_said(added)),
        ..Outcome::default()
    }
}

/// Changes how the hotspot is to be; whether it is on stays.
fn share(c: &mut Ctl<'_>, change: impl FnOnce(&mut HotspotSettings)) -> Outcome {
    let Some(hotspot) = c.state.status.lines.more.share.state.clone() else {
        return Outcome::default();
    };
    let mut settings = hotspot.settings;
    change(&mut settings);
    let set = SetHotspot {
        on: hotspot.phase != HotspotPhase::Off,
        settings: Some(settings),
        password: None,
    };
    let result = c.ports.net.set_hotspot(set);
    changed(c, result)
}

/// Shows what a guest types, or hides it again.
fn password(c: &mut Ctl<'_>) -> Outcome {
    let share = &mut c.state.status.lines.more.share;
    if share.password.take().is_some() {
        return Outcome::rebuild();
    }
    match c.ports.net.hotspot_password() {
        Ok(Some(password)) => {
            share.password = Some(password);
            Outcome::rebuild()
        }
        Ok(None) => Outcome::toast(Tone::Info, "app.settings.net.share.password.none"),
        Err(e) => Outcome::error(&e),
    }
}

/// "Save" of the hotspot's name and password (an empty password: as before).
pub(super) fn edit_ok(c: &mut Ctl<'_>) -> Outcome {
    let typed = fields(c);
    let field = |i: usize| typed.get(i).map_or("", String::as_str);
    let (name, password) = (field(0).trim().to_owned(), field(1));
    if name.len() > MAX_SSID || name.chars().any(char::is_control) {
        return dialog_error(c.state, Text::key("app.settings.net.share.error.name"));
    }
    let typeable = password.bytes().all(|b| (0x20..=0x7e).contains(&b));
    if !password.is_empty() && !((8..=63).contains(&password.len()) && typeable) {
        return dialog_error(c.state, Text::key("app.settings.net.share.error.password"));
    }
    let password = Some(password.to_owned()).filter(|p| !p.is_empty());
    let Some(hotspot) = c.state.status.lines.more.share.state.clone() else {
        return close(c.state);
    };
    let set = SetHotspot {
        on: hotspot.phase != HotspotPhase::Off,
        settings: Some(HotspotSettings {
            ssid: name,
            ..hotspot.settings
        }),
        password: password.map(Secret::new),
    };
    c.state.status.lines.more.share.password = None;
    close(c.state);
    let result = c.ports.net.set_hotspot(set);
    Outcome {
        dialog: true,
        ..changed(c, result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tunnel_is_named_after_its_file() {
        for (file, name) in [
            ("office.conf", "office"),
            ("Büro Köln.conf", "b-ro-k-ln"),
            ("wg0", "wg0"),
            ("--.conf", "vpn"),
            ("مكتب.conf", "vpn"),
            ("A_b-C.conf", "a_b-c"),
        ] {
            assert_eq!(tunnel_name(file), name, "{file}");
        }
        let long = tunnel_name(&"x".repeat(80));
        assert_eq!(long.len(), MAX_NAME);
        assert_eq!(another(&long, 0), long);
        let second = another(&long, 1);
        assert!(second.len() == MAX_NAME && second.ends_with("-2"));
        assert_eq!(another("office", 2), "office-3");
    }
}
