//! Clicks of Settings › Mesh (docs/archiv/ui/mesh.md §2.1–2.3): the switch, the folder for
//! received files (chosen in Files), pairing in both directions, the page of one paired
//! device with its grants, and unpairing.

use super::{ask, close, dialog_error, fields, Ctl, Outcome};
use crate::action::Act;
use crate::areas::PageKind;
use crate::service::Ports;
use crate::state::mesh::{GRANTS, OFFER_WAIT};
use crate::state::{DialogPurpose, State, SubPage};
use std::time::Instant;
use ultar_bus::messages::filepick::{Picked, Purpose};
use ultar_bus::messages::mesh::{Grant, PairJoin};
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// Reads the mesh. A code this device shows is done as soon as one more device is paired;
/// the page of a device closes when the device is no longer paired.
pub fn load(state: &mut State, ports: &mut Ports) {
    let before = state.status.mesh.paired().len();
    let mesh = &mut state.status.mesh;
    match ports.mesh.state() {
        Ok(s) => {
            mesh.state = Some(s);
            mesh.error = None;
        }
        Err(e) => {
            mesh.state = None;
            mesh.error = Some(e.text());
        }
    }
    // the relay and the refused devices: nothing said is nothing shown
    mesh.relay = mesh.state.as_ref().and_then(|_| ports.mesh.relay().ok());
    let shows = matches!(&state.dialog, Some(d) if d.purpose == DialogPurpose::MeshPairShow);
    if shows && mesh.paired().len() > before {
        mesh.code = None;
        state.dialog = None;
    }
    if state.sub == SubPage::MeshDevice && mesh.open().is_none() {
        mesh.device = None;
        state.sub = SubPage::None;
    }
}

/// Reads the mesh and where received files go – the latter once, when the page opens or
/// the folder was chosen (`load` runs on every refresh).
pub fn open(state: &mut State, ports: &mut Ports) {
    load(state, ports);
    let known = state.status.mesh.state.is_some();
    state.status.mesh.inbox = known.then(|| ports.mesh.inbox().ok()).flatten();
}

/// Takes a pairing the camera read from a QR code. Nothing is paired by it: [`poll_offer`]
/// opens the dialog once the device is in reach, and the person confirms there.
pub fn offer(state: &mut State, join: PairJoin, now: Instant) {
    state.status.mesh.offer = Some((join, now));
}

/// Follows a waiting [`offer`] while the mesh page is open: its device in reach opens the
/// join dialog with the code filled in; a device already paired, this device itself or five
/// minutes without the device end the wait. `Some` when the page must be redrawn.
pub fn poll_offer(state: &mut State, now: Instant) -> Option<Outcome> {
    if state.page() != PageKind::Mesh || state.dialog.is_some() {
        return None;
    }
    let mesh = &mut state.status.mesh;
    let (join, since) = mesh.offer.as_ref()?;
    let is = |p: &&ultar_bus::messages::mesh::Peer| p.id == join.device;
    let own = mesh.state.as_ref().is_some_and(|s| s.id == join.device);
    if mesh.paired().iter().any(is) {
        mesh.offer = None;
        return Some(Outcome {
            rebuild: true,
            ..Outcome::toast(Tone::Success, "app.settings.mesh.paired_now")
        });
    }
    if own || now.saturating_duration_since(*since) > OFFER_WAIT {
        mesh.offer = None;
        return Some(Outcome {
            rebuild: true,
            ..Outcome::toast(Tone::Warning, "app.settings.mesh.scan.gone")
        });
    }
    if !mesh.near().iter().any(is) {
        return None;
    }
    let (join, _) = mesh.offer.take()?;
    mesh.join = Some(join.device);
    mesh.scanned = Some(join.code);
    Some(Outcome {
        rebuild: true,
        ..ask(state, DialogPurpose::MeshPairJoin)
    })
}

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::MeshToggle
            | Act::MeshCopy
            | Act::MeshInbox
            | Act::MeshPair
            | Act::MeshDevice(_)
            | Act::MeshNearPair(_)
            | Act::MeshForget(_)
            | Act::MeshBack
            | Act::MeshGrant(_)
            | Act::MeshUnpair
            | Act::MeshScan
    )
}

fn reload(c: &mut Ctl<'_>, result: Result<(), crate::service::PortError>) -> Outcome {
    load(c.state, c.ports);
    Outcome {
        rebuild: true,
        toast: result.err().map(|e| (Tone::Danger, e.text())),
        ..Outcome::default()
    }
}

fn copy(c: &mut Ctl<'_>) -> Outcome {
    let id = c.state.status.mesh.state.as_ref().map(|s| s.id.clone());
    match id.map(|id| c.ports.clipboard.copy(&id)) {
        Some(Ok(())) => Outcome::toast(Tone::Success, "app.settings.mesh.copied"),
        Some(Err(e)) => Outcome::error(&e),
        None => Outcome::default(),
    }
}

/// Opens the camera to read the other device's code: this device's code is not needed any
/// more. The camera hands the link back ([`offer`]); nothing is paired before the person
/// confirms in the dialog that then opens.
fn scan(c: &mut Ctl<'_>) -> Outcome {
    match c.ports.mesh.scan() {
        Ok(()) => {
            c.state.status.mesh.code = None;
            close(c.state)
        }
        Err(e) => Outcome::error(&e),
    }
}

fn pair_show(c: &mut Ctl<'_>) -> Outcome {
    match c.ports.mesh.pair_begin() {
        Ok(code) => {
            c.state.status.mesh.code = Some(code);
            ask(c.state, DialogPurpose::MeshPairShow)
        }
        Err(e) => Outcome::error(&e),
    }
}

/// Opens Files to choose the folder for received files ([`picked`] takes the answer).
fn choose_inbox(c: &mut Ctl<'_>) -> Outcome {
    let ticket = super::panel::new_ticket();
    match c.ports.picker.open(Purpose::Folder, &ticket) {
        Ok(()) => {
            c.state.status.mesh.inbox_pick = Some(ticket);
            Outcome::default()
        }
        Err(_) => Outcome::toast(Tone::Danger, "app.settings.place.unavailable"),
    }
}

/// Takes the picker's answer with the waiting ticket: the chosen folder goes to the mesh,
/// which checks it is one of the person's. "Cancelled" and other answers change nothing.
pub(super) fn picked(state: &mut State, ports: &mut Ports, answers: &[Picked]) -> Option<Outcome> {
    let ticket = state.status.mesh.inbox_pick.clone()?;
    let answer = answers.iter().find(|a| a.ticket == ticket)?;
    state.status.mesh.inbox_pick = None;
    let choice = answer.choice.as_ref()?;
    let result = ports.mesh.set_inbox(&choice.uri);
    open(state, ports);
    Some(Outcome {
        rebuild: true,
        toast: result.err().map(|e| (Tone::Danger, e.text())),
        ..Outcome::default()
    })
}

fn grant(c: &mut Ctl<'_>, n: usize, on: bool) -> Outcome {
    let (Some(peer), Some(grant)) = (c.state.status.mesh.open(), GRANTS.get(n)) else {
        return Outcome::default();
    };
    let mut grants: Vec<Grant> = peer
        .grants()
        .iter()
        .copied()
        .filter(|r| r != grant)
        .collect();
    if on {
        grants.push(*grant);
        grants.sort();
    }
    let id = peer.id.clone();
    let result = c.ports.mesh.set_grants(&id, grants);
    reload(c, result)
}

/// A refused device has no page: "Remove" on its card asks as its page would.
fn forget(c: &mut Ctl<'_>, n: usize) -> Outcome {
    let mesh = &mut c.state.status.mesh;
    let id = mesh.refused().get(n).map(|(p, _, _)| p.id.clone());
    if id.is_none() {
        return Outcome::default();
    }
    mesh.device = id;
    ask(c.state, DialogPurpose::MeshUnpair)
}

fn open_device(c: &mut Ctl<'_>, n: usize) -> Outcome {
    let id = c.state.status.mesh.paired().get(n).map(|p| p.id.clone());
    if id.is_none() {
        return Outcome::default();
    }
    c.state.status.mesh.device = id;
    c.state.sub = SubPage::MeshDevice;
    Outcome::rebuild()
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    match (act, kind) {
        (Act::MeshToggle, ActionKind::Toggled(on)) => {
            let result = c.ports.mesh.set_enabled(on);
            reload(c, result)
        }
        (Act::MeshGrant(n), ActionKind::Toggled(on)) => grant(c, n, on),
        (Act::MeshCopy, ActionKind::Activated) => copy(c),
        (Act::MeshScan, ActionKind::Activated) => scan(c),
        (Act::MeshInbox, ActionKind::Activated) => choose_inbox(c),
        (Act::MeshPair, ActionKind::Activated) => pair_show(c),
        (Act::MeshDevice(n), ActionKind::Activated) => open_device(c, n),
        (Act::MeshNearPair(n), ActionKind::Activated) => {
            let id = c.state.status.mesh.near().get(n).map(|p| p.id.clone());
            if id.is_none() {
                return Outcome::default();
            }
            c.state.status.mesh.join = id;
            // a code typed by hand: nothing a QR code said stays in the field
            c.state.status.mesh.scanned = None;
            ask(c.state, DialogPurpose::MeshPairJoin)
        }
        (Act::MeshBack, ActionKind::Activated) => {
            c.state.status.mesh.device = None;
            c.state.sub = SubPage::None;
            Outcome::rebuild()
        }
        (Act::MeshForget(n), ActionKind::Activated) => forget(c, n),
        (Act::MeshUnpair, ActionKind::Activated) => ask(c.state, DialogPurpose::MeshUnpair),
        _ => Outcome::default(),
    }
}

/// The code as typed: with the gap it is shown with ("482 913") and in the digits of the
/// person's keyboard.
fn typed_code(field: &str) -> String {
    let code = ultar_i18n::numbers::to_western_digits(field);
    code.chars().filter(|c| !c.is_whitespace()).collect()
}

fn join(c: &mut Ctl<'_>) -> Outcome {
    let code = fields(c).first().map(|f| typed_code(f));
    let code = code.unwrap_or_default();
    let digits = code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit());
    let Some(device) = c.state.status.mesh.join.clone().filter(|_| digits) else {
        let wrong = ultar_bus::Text::key("app.settings.mesh.error.digits");
        return dialog_error(c.state, wrong);
    };
    match c.ports.mesh.pair_join(&device, &code) {
        Ok(()) => {
            c.state.status.mesh.join = None;
            c.state.status.mesh.scanned = None;
            close(c.state);
            let out = reload(c, Ok(()));
            Outcome {
                toast: Some((
                    Tone::Success,
                    ultar_bus::Text::key("app.settings.mesh.paired_now"),
                )),
                dialog: true,
                ..out
            }
        }
        Err(e) => dialog_error(c.state, e.text()),
    }
}

/// The primary button of one of this page's dialogs.
pub fn dialog_ok(c: &mut Ctl<'_>, purpose: DialogPurpose) -> Outcome {
    match purpose {
        DialogPurpose::MeshPairJoin => join(c),
        DialogPurpose::MeshUnpair => {
            let Some(id) = c.state.status.mesh.device.clone() else {
                return close(c.state);
            };
            let result = c.ports.mesh.unpair(&id);
            close(c.state);
            let out = reload(c, result);
            Outcome {
                dialog: true,
                ..out
            }
        }
        // the code is shown until the other device typed it; the one button ends it
        _ => {
            c.state.status.mesh.code = None;
            close(c.state)
        }
    }
}
