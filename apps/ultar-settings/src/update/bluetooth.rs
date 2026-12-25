//! Clicks of the Bluetooth page: the radio switch (`bluetooth.set`); the search switch; a
//! device row pairs a found device, connects a paired one and disconnects a connected one;
//! "Remove" forgets a paired one.
//! The list follows the service: it is read when the page opens, whenever
//! `bluetooth.state` changes its `devices_revision`, and on every look while a search runs
//! (found devices must appear even when a stack reports them without a new revision).

use super::{Ctl, Outcome};
use crate::action::Act;
use crate::service::{BtCall, Ports};
use crate::state::StatusView;
use std::time::Instant;
use ultar_bus::messages::bluetooth::{BluetoothState, Device};
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Tone;

/// Reads the devices when the service's list changed since the last read.
pub fn load_devices(
    devices: &mut (Vec<Device>, Option<u32>),
    state: &BluetoothState,
    ports: &mut Ports,
) {
    if !state.devices_supported {
        *devices = (Vec::new(), None);
        return;
    }
    if devices.1 == Some(state.devices_revision) && !state.scanning {
        return;
    }
    if let Ok(list) = ports.status.bt_devices() {
        *devices = (list, Some(state.devices_revision));
    }
}

/// The rows with "Forget" as the page lists them now: the paired devices.
pub(super) fn show_rows(status: &mut StatusView) {
    let shown = crate::view::bluetooth::order(&status.bt_devices.0);
    let paired = shown.iter().filter(|d| d.paired);
    let rows = paired.map(|d| d.id.clone()).collect();
    status.lines.forget.show(rows, Instant::now());
}

/// `true` for the actions of this page.
pub fn owns(act: Act) -> bool {
    matches!(
        act,
        Act::BtRadio | Act::BtScan | Act::BtPair(_) | Act::BtForget(_)
    )
}

/// Handles a click.
pub fn handle(c: &mut Ctl<'_>, act: Act, kind: ActionKind) -> Outcome {
    let call = match (act, kind) {
        (Act::BtRadio, ActionKind::Toggled(on)) => BtCall::Power(on),
        (Act::BtScan, ActionKind::Toggled(on)) => BtCall::Scan(on),
        (Act::BtPair(n), ActionKind::Activated) => {
            let shown = crate::view::bluetooth::order(&c.state.status.bt_devices.0);
            match shown.get(n) {
                Some(d) if !d.paired => BtCall::Pair(d.id.clone()),
                Some(d) => BtCall::Connect(d.id.clone(), !d.connected),
                None => return Outcome::default(),
            }
        }
        (Act::BtForget(n), ActionKind::Activated) => {
            let shown = crate::view::bluetooth::order(&c.state.status.bt_devices.0);
            match shown.get(n).filter(|d| d.paired) {
                Some(d) if c.state.status.lines.may_forget(&d.id) => BtCall::Forget(d.id.clone()),
                _ => return Outcome::default(),
            }
        }
        _ => return Outcome::default(),
    };
    let result = c.ports.status.bt_call(call);
    // a changed device list is read even if the revision was already seen
    c.state.status.bt_devices.1 = None;
    // the state follows at once (scanning, pairing), the list with the next revision
    super::load_status(c.state, c.ports, crate::areas::StatusKind::Bluetooth);
    Outcome {
        rebuild: true,
        toast: result.err().map(|e| (Tone::Danger, e.text())),
        ..Outcome::default()
    }
}
