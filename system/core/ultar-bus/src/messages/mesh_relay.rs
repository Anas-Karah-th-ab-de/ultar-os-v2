//! How devices of the mesh are reached and why some are not (`mesh.relay`, retained): the
//! relay of the account server, the paired devices reached through it and the paired devices
//! the mesh refused with the reason (`docs/OFFEN-PLAN.md` 6.3c). Re-exported by [`super::mesh`].

use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// The way to devices in other networks (the relay of the account server).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum RelayState {
    /// This device uses no relay (`--relay` not set), or the mesh is off.
    #[default]
    None,
    /// Not signed in: not tried yet, or the relay cannot be reached (tried again).
    Offline,
    /// Signed in.
    Online,
    /// Nobody is signed in to the account on this device.
    NoToken,
    /// This device has no binding of its mesh key (no device key).
    NoBinding,
    /// The relay refused the device token.
    TokenRefused,
    /// The relay refused the binding: the device key is not an active device of the
    /// account, or relay and device do not agree on the binding.
    BindingRefused,
}

/// Why the mesh refused a paired device (`docs/OFFEN-PLAN.md` 6.3c).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum RefusalReason {
    /// Its binding ended (a binding holds 90 days from its signing).
    Expired,
    /// It presents no binding although one was kept for it: the binding was withdrawn there
    /// (the device left the account, or the account withdrew it).
    Withdrawn,
    /// It proves another device key than the one kept at pairing: another account, or the
    /// device was set up anew.
    OtherDevice,
    /// Its binding does not verify: changed, signed for another mesh key, or an end further
    /// ahead than a binding may run.
    Signature,
}

/// A paired device the mesh refused, and why.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Refused {
    /// The device's id.
    pub device: String,
    /// Why.
    pub reason: RefusalReason,
    /// For [`RefusalReason::Expired`]: whole days since the binding ended (else 0).
    pub days: u32,
}

/// `mesh.relay` – how devices are reached and why some are not (retained): the relay, the
/// paired devices reached through it, and the paired devices that were refused with the
/// reason (`docs/OFFEN-PLAN.md` 6.3c). Settings shows "over the relay" and the reason instead
/// of a bare "not paired".
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct RelayStatus {
    /// The relay.
    pub relay: RelayState,
    /// Paired devices whose channel key matches but whose binding does not prove the device
    /// key kept at pairing (or proves none): refused, with the reason. A device stays here
    /// after its link ended, until it proves its binding again, is paired anew or unpaired.
    pub refused: Vec<Refused>,
    /// Paired devices linked right now through the relay (not in the local network).
    pub relayed: Vec<String>,
}

impl Message for RelayState {
    const VERSION: u16 = 1;
}

impl Message for RefusalReason {
    const VERSION: u16 = 1;
}

impl Message for Refused {
    const VERSION: u16 = 1;
}

/// Version 2: `refused` names the reason, `relayed` is new (UI-6, 21.12.2026).
impl Message for RelayStatus {
    const VERSION: u16 = 2;
}

impl Topic for RelayStatus {
    const TOPIC: &'static str = "mesh.relay";
    const RETAINED: bool = true;
}
