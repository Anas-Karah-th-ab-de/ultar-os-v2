//! Contract of the account service (`account`): the Ultar account of this device
//! (DESKTOP-SPEC §12.1, board *Account*). The service holds the token in the key store and
//! talks to the server; apps never see a token or the stored password.
//!
//! [`AccountState`] (retained) is published after every change; the calls answer with the
//! new state or a [`Refusal`] whose reason is an i18n [`Text`]. Passwords travel only inside
//! calls to this service (the broker forwards them to its owner only) and are never logged.

use crate::message::{Call, Message, Text, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "account";
/// Longest user name in bytes.
pub const MAX_USER: usize = 64;
/// Longest password in bytes.
pub const MAX_PASSWORD: usize = 256;
/// Longest server address in bytes.
pub const MAX_SERVER: usize = 253;
/// Most devices listed.
pub const MAX_DEVICES: usize = 32;

/// Where the account stands.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    /// No account on this device.
    #[default]
    SignedOut,
    /// A sign-in is running.
    SigningIn,
    /// Signed in; the server answered last time.
    SignedIn,
    /// Signed in, but the server cannot be reached: the last known state is shown.
    Offline,
    /// Too many wrong passwords; sign-in is refused until `locked_minutes` passed.
    Locked,
    /// A sign-in through the company portal is waiting for the customer's confirmation: the
    /// code and its address are in [`AccountState::pairing`].
    Pairing,
    /// Signed in to an account from before the portal: it works again once it is linked to a
    /// customer account of the portal (sign in with the portal; the account is attached).
    LinkRequired,
}

/// A paid function of the account (bought in the company portal) with its end.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct PaidFeature {
    /// `vpn` (Ultar VPN), `calls` (calls over the Ultar number) or `helper` (the helper's key
    /// functions).
    pub feature: String,
    /// Valid until, Unix seconds.
    pub until: u64,
}

/// A sign-in through the company portal waiting for confirmation (shown as code and QR code).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Pairing {
    /// The code to type in the portal: `XXXX-XXXX`.
    pub code: String,
    /// Where to type it.
    pub url: String,
    /// The same address with the code (for the QR code).
    pub url_complete: String,
    /// Minutes until the code runs out (at least 1 while it is valid). The name on the bus stays
    /// `minutes_left` (older peers).
    #[serde(rename = "minutes_left")]
    pub minutes_remaining: u32,
}

/// A service of the account that can be switched per device (§12.1 "Dienste des Kontos").
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum AccountService {
    /// Receive Ultar calls on this device.
    Calls,
    /// Ultar VPN.
    Vpn,
    /// Store purchases and licences.
    StorePurchases,
    /// Encrypted backup in the account.
    Backup,
    /// Mesh over the internet.
    MeshOverInternet,
}

impl AccountService {
    /// Every service in display order.
    pub const ALL: [AccountService; 5] = [
        AccountService::Calls,
        AccountService::Vpn,
        AccountService::StorePurchases,
        AccountService::Backup,
        AccountService::MeshOverInternet,
    ];
}

/// One device registered in the account.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct DeviceEntry {
    /// Stable id on the server.
    pub id: String,
    /// Name the owner gave it.
    pub name: String,
    /// Kind: `laptop`, `desktop`, `phone`, `tablet`, `server`.
    pub kind: String,
    /// It is this device.
    pub this_device: bool,
    /// Last seen, seconds since the Unix epoch (`0` = active now).
    pub last_seen: u64,
}

/// `account.state` – the account as this device knows it (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AccountState {
    /// Where it stands.
    pub phase: Phase,
    /// User name (empty while signed out).
    pub user: String,
    /// Server address.
    pub server: String,
    /// The Ultar number `UOS-XXXX-XXXX` (empty while signed out).
    pub number: String,
    /// Services switched on for this device.
    pub services: Vec<AccountService>,
    /// Devices of the account.
    pub devices: Vec<DeviceEntry>,
    /// Why the last operation failed (wrong password, server not reachable, time wrong).
    pub error: Option<Text>,
    /// Sign-in attempts left before the lock.
    pub attempts_remaining: u32,
    /// Minutes until a locked sign-in is allowed again.
    pub locked_minutes: u32,
    /// The waiting sign-in through the portal (phase [`Phase::Pairing`]).
    pub pairing: Option<Pairing>,
    /// Paid functions of the account with their end (expired ones too). The VPN and calls work
    /// only while theirs runs; the VPN stays off until the person switches it on.
    pub features: Vec<PaidFeature>,
}

impl AccountState {
    /// True when the paid function `feature` runs at `now` (Unix seconds).
    pub fn has_feature(&self, feature: &str, now: u64) -> bool {
        self.features
            .iter()
            .any(|f| f.feature == feature && f.until > now)
    }
}

impl AccountService {
    /// The paid function this service needs, if any (VPN, calls).
    pub fn paid_feature(self) -> Option<&'static str> {
        match self {
            AccountService::Vpn => Some("vpn"),
            AccountService::Calls => Some("calls"),
            _ => None,
        }
    }
}

impl Message for AccountState {
    const VERSION: u16 = 2;
}

impl Topic for AccountState {
    const TOPIC: &'static str = "account.state";
    const RETAINED: bool = true;
}

/// `account.features` – only the paid functions of the account (retained), for services that
/// need to know whether one runs without seeing the account's name, number and devices
/// (the cloud model service for the bought helper key). Empty while signed out.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AccountFeatures {
    /// As [`AccountState::features`].
    pub features: Vec<PaidFeature>,
}

impl AccountFeatures {
    /// The end of the paid function `feature` (Unix seconds; 0: never bought).
    pub fn until(&self, feature: &str) -> u64 {
        self.features
            .iter()
            .filter(|f| f.feature == feature)
            .map(|f| f.until)
            .max()
            .unwrap_or(0)
    }
}

impl Message for AccountFeatures {
    const VERSION: u16 = 1;
}

impl Topic for AccountFeatures {
    const TOPIC: &'static str = "account.features";
    const RETAINED: bool = true;
}

/// Why the service refused a call.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Refusal {
    /// Reason for the user.
    pub reason: Text,
}

/// Answer of every changing call.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Reply {
    /// The new state, or why nothing changed.
    pub outcome: Result<AccountState, Refusal>,
}

/// `account.status` – the current state.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Status {}

/// `account.sign_in`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SignIn {
    /// User name.
    pub user: String,
    /// Password.
    pub password: String,
}

/// `account.sign_out` – this device; local data stays.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SignOut {}

/// `account.create` – a new account; signs in on success.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Create {
    /// User name.
    pub user: String,
    /// Password.
    pub password: String,
    /// Optional e-mail for recovery.
    pub email: Option<String>,
}

/// `account.set_server` – only while signed out; the service checks that it answers.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SetServer {
    /// Host name.
    pub server: String,
}

/// `account.set_service` – switch one service for this device.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SetService {
    /// Which.
    pub service: AccountService,
    /// On or off.
    pub on: bool,
}

/// `account.change_password`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ChangePassword {
    /// The current password.
    pub old: String,
    /// The new password.
    pub new: String,
}

/// `account.delete` – deletes the account on the server; asks for the password.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Delete {
    /// The password.
    pub password: String,
}

/// `account.portal_start` – signs in through the company portal: the service gets a code from
/// the portal and shows it in [`AccountState::pairing`] until the customer confirmed it there.
/// An older account (from before the portal) is attached once: the one signed in on this device,
/// or the one given by `user` and `password` (both empty: none).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct PortalStart {
    /// User name of an older account to attach (optional).
    pub user: String,
    /// Its password.
    pub password: String,
}

/// `account.portal_cancel` – stops the waiting sign-in through the portal.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct PortalCancel {}

/// `account.device_sign_out` – signs another device out.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct DeviceSignOut {
    /// Device id.
    pub device: String,
}

/// `account.device_remove` – removes a device from the account.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct DeviceRemove {
    /// Device id.
    pub device: String,
}

/// `account.helper_ticket` – a short-lived ticket for the bought helper key (`helper`, see
/// `docs/archiv/PORTAL-KONTO.md` §Käufe). Only the cloud model service (`system.llmcloud`) may ask: with
/// the ticket it sends the helper's requests to the account server, which asks the large model;
/// the provider's key never comes to the device, the account token never leaves this service.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HelperTicket {}

/// Answer to [`HelperTicket`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Default)]
pub struct HelperTicketReply {
    /// A ticket was given (signed in, the function runs, the server offers it).
    pub ok: bool,
    /// Address of the account server (`https://…`).
    pub server: String,
    /// The ticket (never printed).
    pub ticket: String,
    /// It ends then (Unix seconds).
    pub until: u64,
}

// Never printed: a ticket must not reach a log through a debug line.
impl std::fmt::Debug for HelperTicketReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HelperTicketReply")
            .field("ok", &self.ok)
            .field("server", &self.server)
            .field("until", &self.until)
            .finish_non_exhaustive()
    }
}

impl Message for HelperTicket {
    const VERSION: u16 = 1;
}

impl Message for HelperTicketReply {
    const VERSION: u16 = 1;
}

impl Call for HelperTicket {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "helper_ticket";
    type Reply = HelperTicketReply;
}

/// `account.mesh_proof` – the device key signs that it takes part in one channel of the mesh
/// (OFFEN-PLAN 6.3b): `"ultar-device-mesh-channel-v1" ‖ 0 ‖ device key ‖ hash`, where `hash` is
/// the Noise handshake hash of that channel (both ends know it, nobody else, and it is new for
/// every channel). A copy of the mesh key and its binding on another machine cannot get this
/// signature: the device key never leaves this service. Only the mesh asks (bus policy).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct MeshProof {
    /// The channel's handshake hash, 64 lower-case hex digits.
    pub hash: String,
}

/// Answer to [`MeshProof`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct MeshProofReply {
    /// The signature (base64url, no padding); empty when this device has no device key.
    pub proof: String,
}

impl Message for MeshProof {
    const VERSION: u16 = 1;
}

impl Message for MeshProofReply {
    const VERSION: u16 = 1;
}

impl Call for MeshProof {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "mesh_proof";
    type Reply = MeshProofReply;
}

macro_rules! calls {
    ($($call:ident => $method:literal;)*) => {$(
        impl Message for $call {
            const VERSION: u16 = 1;
        }
        impl Call for $call {
            const SERVICE: &'static str = SERVICE;
            const METHOD: &'static str = $method;
            type Reply = Reply;
        }
    )*};
}

impl Message for Reply {
    const VERSION: u16 = 2;
}

calls! {
    Status => "status";
    SignIn => "sign_in";
    SignOut => "sign_out";
    Create => "create";
    SetServer => "set_server";
    SetService => "set_service";
    ChangePassword => "change_password";
    Delete => "delete";
    DeviceSignOut => "device_sign_out";
    DeviceRemove => "device_remove";
    PortalStart => "portal_start";
    PortalCancel => "portal_cancel";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};
    use crate::topic::{is_valid_name, is_valid_segment_name};

    #[test]
    fn contract_names_and_round_trip() {
        for m in [
            <Status as Call>::METHOD,
            <SignIn as Call>::METHOD,
            <SignOut as Call>::METHOD,
            <Create as Call>::METHOD,
            <SetServer as Call>::METHOD,
            <SetService as Call>::METHOD,
            <ChangePassword as Call>::METHOD,
            <Delete as Call>::METHOD,
            <DeviceSignOut as Call>::METHOD,
            <DeviceRemove as Call>::METHOD,
            <PortalStart as Call>::METHOD,
            <PortalCancel as Call>::METHOD,
            <HelperTicket as Call>::METHOD,
        ] {
            assert!(is_valid_segment_name(m), "{m}");
        }
        assert!(is_valid_name(AccountState::TOPIC));
        let state = AccountState {
            phase: Phase::SignedIn,
            user: "anas".into(),
            services: vec![AccountService::Vpn],
            ..AccountState::default()
        };
        let reply = Reply {
            outcome: Ok(state.clone()),
        };
        assert_eq!(decode::<Reply>(&encode(&reply).unwrap()).unwrap(), reply);
        let ticket = HelperTicketReply {
            ok: true,
            server: "https://ultar.code-craft.tech".into(),
            ticket: "h1.1.2.geheim".into(),
            until: 2,
        };
        assert_eq!(
            decode::<HelperTicketReply>(&encode(&ticket).unwrap()).unwrap(),
            ticket
        );
        assert!(!format!("{ticket:?}").contains("geheim"));
    }
}
