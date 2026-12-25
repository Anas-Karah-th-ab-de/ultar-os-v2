//! The sign-in at a network that asks for one (802.1X, OFFEN-PLAN 8.5): its dialog for a Wi-Fi network
//! or a cable. Who the server has to be must be said – its name, or the operator's certificate;
//! there is no way to leave the check out. A password or a key stays in the state only while the
//! dialog is open (never shown, never logged) and goes into the one call.

use super::{ask, close, net, Ctl, Outcome};
use crate::action::{Act, NetAct};
use crate::service::{PortResult, Ports};
use crate::state::net::{KeyFile, Picking, SignInField, SignInView};
use crate::state::{DialogPurpose, State};
use crate::view::net_rules::problem_key;
use crate::view::net_sign_in::{fields, METHODS};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::filepick::Choice;
use ultar_bus::messages::net::{
    JoinOutcome, JoinSignIn, JoinSignInReply, SignIn, SignInMethod, SignInProblem,
};
use ultar_bus::Text;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// Largest certificate or key read.
const MAX_FILE: u64 = 64 * 1024;

fn view(state: &mut State) -> &mut SignInView {
    &mut state.status.lines.more.sign_in
}

/// Opens the dialog for a Wi-Fi network, or (`None`) for a cable.
pub(super) fn begin(state: &mut State, ssid: Option<String>) -> Outcome {
    let cable = state.status.lines.more.cable.clone().unwrap_or_default();
    let mut sign_in = SignIn::default();
    if ssid.is_none() {
        sign_in.identity = cable.identity.unwrap_or_default();
        sign_in.method = cable.method.unwrap_or_default();
    }
    *view(state) = SignInView {
        ssid,
        sign_in,
        remember: true,
        ..SignInView::default()
    };
    ask(state, DialogPurpose::SignIn)
}

/// Handles a click.
pub(super) fn handle(c: &mut Ctl<'_>, act: NetAct, kind: ActionKind) -> Outcome {
    use ActionKind::{Activated, Selected, Toggled};
    match (act, kind) {
        (NetAct::SignInMethod, Selected(i)) => {
            read(c);
            if let Some(&method) = METHODS.get(i) {
                view(c.state).sign_in.method = method;
                view(c.state).wrong = None;
            }
            Outcome::dialog()
        }
        (NetAct::SignInFile(file), Activated) => net::choose(c, Picking::SignIn(file)),
        (NetAct::SignInRemember, Toggled(on)) => {
            view(c.state).remember = on;
            Outcome::default()
        }
        (NetAct::Cable, Activated) => begin(c.state, None),
        (NetAct::CableRemove, Activated) => {
            let result = c.ports.net.set_cable(None);
            net::follow(c.state, c.ports);
            net::said(result)
        }
        _ => Outcome::default(),
    }
}

/// Takes the typed texts into the state (the dialog is built anew with them).
fn read(c: &mut Ctl<'_>) {
    let typed = super::fields(c);
    let s = &mut view(c.state).sign_in;
    let some = |text: &str| Some(text.trim().to_owned()).filter(|t| !t.is_empty());
    for (field, text) in fields(s.method).into_iter().zip(&typed) {
        match field {
            SignInField::Identity => s.identity = text.trim().to_owned(),
            SignInField::Password => s.password = Some(Secret::new(text.clone())),
            SignInField::Domain => s.domain = some(text),
            SignInField::Outer => s.outer = some(text),
        }
    }
}

/// What is missing, and at which field.
fn missing(s: &SignIn) -> Option<(Option<SignInField>, Text)> {
    let own = s.method == SignInMethod::Certificate;
    let (field, key) = if s.identity.is_empty() {
        let key = "app.settings.signin.missing.identity";
        (Some(SignInField::Identity), key)
    } else if !own && s.password.as_ref().is_none_or(Secret::is_empty) {
        (Some(SignInField::Password), "app.settings.wifi.join.empty")
    } else if own && (s.certificate.is_none() || s.key.is_none()) {
        (None, "app.settings.signin.missing.certificate")
    } else if s.domain.is_none() && s.authority.is_none() {
        let key = "app.settings.signin.missing.server";
        (Some(SignInField::Domain), key)
    } else {
        return None;
    };
    Some((field, Text::key(key)))
}

/// The dialog's buttons.
pub(super) fn dialog(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    if act == Act::DialogCancel || kind == ActionKind::Closed {
        // what was typed goes with the dialog
        *view(c.state) = SignInView::default();
        return close(c.state);
    }
    if view(c.state).busy || (act != Act::DialogOk && kind != ActionKind::Submitted) {
        return Outcome::default();
    }
    read(c);
    let s = view(c.state);
    s.wrong = missing(&s.sign_in);
    if s.wrong.is_some() {
        return Outcome::dialog();
    }
    // what the method does not use is not sent
    let mut sign_in = s.sign_in.clone();
    if sign_in.method == SignInMethod::Certificate {
        sign_in.password = None;
    } else {
        (sign_in.certificate, sign_in.key) = (None, None);
    }
    let remember = s.remember;
    let Some(ssid) = s.ssid.clone() else {
        return cable(c, sign_in);
    };
    let join = JoinSignIn {
        ssid,
        sign_in,
        remember,
    };
    match c.ports.net.begin_sign_in(join) {
        Ok(()) => view(c.state).busy = true,
        Err(e) => view(c.state).wrong = Some((None, e.text())),
    }
    // a fast answer is taken at once
    poll(c).unwrap_or_else(Outcome::dialog)
}

/// The sign-in of the cable was saved: it is used as soon as one asks for it.
fn cable(c: &mut Ctl<'_>, sign_in: SignIn) -> Outcome {
    if let Err(e) = c.ports.net.set_cable(Some(sign_in)) {
        view(c.state).wrong = Some((None, e.text()));
        return Outcome::dialog();
    }
    *view(c.state) = SignInView::default();
    net::follow(c.state, c.ports);
    close(c.state);
    Outcome {
        rebuild: true,
        dialog: true,
        toast: Some((Tone::Success, Text::key("app.settings.signin.cable.saved"))),
        ..Outcome::default()
    }
}

/// Where a problem is shown, and in which words.
fn wrong(reply: JoinSignInReply) -> (Option<SignInField>, Text) {
    let Some(problem) = reply.problem else {
        let key = match reply.outcome {
            JoinOutcome::WrongPassword => problem_key(SignInProblem::Refused),
            outcome => crate::view::wifi::join_error_key(outcome),
        };
        return (None, Text::key(key));
    };
    let field = match problem {
        SignInProblem::Refused => Some(SignInField::Password),
        SignInProblem::WrongName => Some(SignInField::Domain),
        _ => None,
    };
    (field, Text::key(problem_key(problem)))
}

fn answered(c: &mut Ctl<'_>, answer: PortResult<JoinSignInReply>) -> Outcome {
    let own = view(c.state).sign_in.method == SignInMethod::Certificate;
    view(c.state).busy = false;
    let failed = match answer {
        Ok(reply) if reply.outcome == JoinOutcome::Connected => {
            *view(c.state) = SignInView::default();
            close(c.state);
            super::wifi::reload(c.state, c.ports);
            return Outcome {
                rebuild: true,
                dialog: true,
                ..Outcome::default()
            };
        }
        // a sign-in by certificate has no password to blame
        Ok(reply) => match wrong(reply) {
            (Some(SignInField::Password), text) if own => (None, text),
            wrong => wrong,
        },
        Err(e) => (None, e.text()),
    };
    view(c.state).wrong = Some(failed);
    Outcome::dialog()
}

/// The answer of a running sign-in, or a file that was chosen, once it is there.
pub(super) fn poll(c: &mut Ctl<'_>) -> Option<Outcome> {
    if c.state.dialog.as_ref()?.purpose != DialogPurpose::SignIn {
        return None;
    }
    if std::mem::take(&mut view(c.state).chosen) {
        read(c);
        return Some(Outcome::dialog());
    }
    if !view(c.state).busy {
        return None;
    }
    let answer = c.ports.net.sign_in_answer()?;
    Some(answered(c, answer))
}

/// A certificate as PEM: as it is, or made from its binary form (`.cer`, `.der`).
pub fn certificate_of(bytes: &[u8]) -> Option<String> {
    let begin = "-----BEGIN CERTIFICATE-----";
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.contains(begin).then(|| text.to_owned());
    }
    // DER: a sequence with a long length that covers the whole file
    let [0x30, 0x82, high, low, rest @ ..] = bytes else {
        return None;
    };
    if usize::from(u16::from_be_bytes([*high, *low])) != rest.len() {
        return None;
    }
    let mut pem = format!("{begin}\n");
    for line in base64(bytes).chunks(64) {
        pem.extend(line);
        pem.push('\n');
    }
    pem.push_str("-----END CERTIFICATE-----\n");
    Some(pem)
}

fn base64(bytes: &[u8]) -> Vec<char> {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let at = |i: usize| u32::from(part.get(i).copied().unwrap_or(0));
        let word = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..4 {
            let sign = SIGNS[(word >> (18 - 6 * i) & 63) as usize];
            out.push(if i <= part.len() {
                char::from(sign)
            } else {
                '='
            });
        }
    }
    out
}

/// A key as PEM without a password.
fn key_of(bytes: Vec<u8>) -> Result<Secret, &'static str> {
    let bad = "app.settings.signin.file.no_key";
    let text = String::from_utf8(bytes).map_err(|_| bad)?;
    if text.contains("ENCRYPTED") {
        return Err("app.settings.signin.file.locked_key");
    }
    if !text.contains("PRIVATE KEY-----") {
        return Err(bad);
    }
    Ok(Secret::new(text))
}

/// Keeps the bytes of the chosen file for the call.
fn take(s: &mut SignIn, file: KeyFile, bytes: Vec<u8>) -> Result<(), &'static str> {
    if file == KeyFile::Key {
        s.key = Some(key_of(bytes)?);
        return Ok(());
    }
    let pem = certificate_of(&bytes).ok_or("app.settings.signin.file.no_certificate")?;
    match file {
        KeyFile::Authority => s.authority = Some(pem),
        _ => s.certificate = Some(pem),
    }
    Ok(())
}

/// The chosen file `choice` for `file`: read, checked and kept for the call; the dialog shows
/// its name, or why it is none.
pub(super) fn picked(state: &mut State, ports: &mut Ports, file: KeyFile, choice: &Choice) {
    let read = ports.picker.read(&choice.uri, MAX_FILE);
    let s = view(state);
    s.chosen = true;
    let taken = read
        .map_err(|e| e.text())
        .and_then(|bytes| take(&mut s.sign_in, file, bytes).map_err(Text::key));
    match taken {
        Ok(()) => (s.files[file.at()], s.wrong) = (Some(choice.name.clone()), None),
        Err(why) => s.wrong = Some((None, why)),
    }
}

#[cfg(test)]
#[path = "net_sign_in_tests.rs"]
mod tests;
