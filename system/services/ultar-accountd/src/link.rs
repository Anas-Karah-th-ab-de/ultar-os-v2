//! The Ultar account of this device (DESKTOP-SPEC §12.1): the link to the account server
//! (`ultraos-server`, default `ultar.code-craft.tech`).
//!
//! [`Link`] holds the state and decides; the server is a port ([`Server`], real one in
//! [`crate::link_cloud`]) and the files are in [`crate::link_store`]. The device stays fully
//! usable without an account (§12.5): nothing here is needed to start or use the device.
//!
//! * Signing in or creating an account registers this device with its own key and gets its
//!   Ultar number; the account token stays in this service's folder (`0600`), apps never see it.
//! * The device token for the Verbund relay is written to a file only the mesh service may read
//!   (`--relay-token`), and removed on sign-out.
//! * Only a refused password uses up one of [`SIGN_IN_ATTEMPTS`]; then sign-in waits
//!   [`LOCK_MINUTES`]. A server that cannot be reached leaves all attempts.
//! * Signed in and the server away: phase `Offline` with the last known state.

use crate::link_store::{Saved, Store};
use crate::refusal::{refuse, Key};
use std::time::{Duration, Instant};
use ultar_bus::messages::account_device::{
    DeviceAnswer, DeviceReply, CALL_SIGN_LABEL, MAX_CHALLENGE,
};
use ultar_bus::messages::account_service::{
    AccountService, AccountState, ChangePassword, Create, Delete, DeviceEntry, DeviceRemove,
    DeviceSignOut, PaidFeature, Pairing, Phase, PortalCancel, PortalStart, Refusal, Reply,
    SetServer, SetService, SignIn, SignOut, Status, MAX_DEVICES, MAX_PASSWORD, MAX_SERVER,
    MAX_USER,
};
use ultar_bus::{Call, Text};

mod device;
mod portal;
mod remote;
mod server;
mod steer;

pub use device::{decode_device, is_device_method, DeviceCall};
pub use remote::{RemoteCommand, COMMAND_POLL};
pub use server::Server;

/// The server the account uses unless the person chose another (§12.1).
pub const DEFAULT_SERVER: &str = "ultar.code-craft.tech";

/// The company portal that signs Ultar accounts in (`docs/archiv/PORTAL-KONTO.md`): the account is a
/// customer account there, its e-mail is mandatory.
pub const DEFAULT_PORTAL: &str = ultar_cloud::DEFAULT_PORTAL;

/// Shortest and longest wait between two questions to the portal.
const POLL_MIN: Duration = Duration::from_secs(2);
const POLL_MAX: Duration = Duration::from_secs(30);

/// Sign-in attempts before the sign-in is locked for a while. Nothing but a refused password
/// uses one up: a server that cannot be reached leaves all of them (owner's VMware finding:
/// "0 attempts left" after the first try without a server).
pub const SIGN_IN_ATTEMPTS: u32 = 5;

/// Minutes a locked sign-in waits.
pub const LOCK_MINUTES: u32 = 15;

/// Why the server said no (or could not be asked).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// User name or password wrong.
    WrongPassword,
    /// The user name is taken.
    NameTaken,
    /// The server refused the form of the request (user name or password not allowed).
    Rejected,
    /// The server cannot be reached.
    Unreachable,
    /// Too many requests; the server asks to wait.
    Throttled,
    /// The token is no longer valid (password changed elsewhere, device removed).
    SessionEnded,
    /// This device may not manage the account's other devices (yet).
    NotManager,
    /// The account signs in through the company portal now (an older account is attached).
    PortalRequired,
    /// Another Ultar account belongs to the customer, or the older account to another one.
    PortalAlreadyLinked,
    /// The portal's confirmation was refused (expired, used): start again.
    PortalRejected,
    /// Anything else the server answered.
    Server,
}

/// A sign-in started at the portal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortalCode {
    /// Secret of this device (only sent back to the portal).
    pub device_code: String,
    /// The code to show: `XXXX-XXXX`.
    pub user_code: String,
    /// Where to type it.
    pub url: String,
    /// The same with the code (QR code).
    pub url_complete: String,
    /// Seconds it stays valid.
    pub expires_in: u64,
    /// Seconds between two questions.
    pub interval: u64,
}

/// What the portal says about a started sign-in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortalAnswer {
    /// Not confirmed yet.
    Pending,
    /// Asked too early.
    SlowDown,
    /// Declined by the customer.
    Denied,
    /// Ran out (or unknown).
    Expired,
    /// Confirmed: the signed confirmation for the account server.
    Approved(String),
}

/// The waiting sign-in through the portal.
struct Pending {
    code: PortalCode,
    until: Instant,
    next: Instant,
    every: Duration,
    older_user: String,
    older_password: String,
}

/// What this device is registered as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enrolled {
    /// The Ultar number `UOS-XXXX-XXXX`.
    pub number: String,
    /// A device token (for the Verbund relay).
    pub device_token: String,
}

/// One device of the account as the server lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteDevice {
    /// Device id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// It is this device.
    pub current: bool,
    /// Last contact, Unix seconds (`0` = unknown).
    pub last_seen: u64,
}

/// A call of `account.*` (decoded by the daemon).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkCall {
    /// `account.status`
    Status,
    /// `account.sign_in`
    SignIn(SignIn),
    /// `account.sign_out`
    SignOut,
    /// `account.create`
    Create(Create),
    /// `account.set_server`
    SetServer(SetServer),
    /// `account.set_service`
    SetService(SetService),
    /// `account.change_password`
    ChangePassword(ChangePassword),
    /// `account.delete`
    Delete(Delete),
    /// `account.device_sign_out`
    DeviceSignOut(DeviceSignOut),
    /// `account.device_remove`
    DeviceRemove(DeviceRemove),
    /// `account.portal_start`
    PortalStart(PortalStart),
    /// `account.portal_cancel`
    PortalCancel,
}

/// True for the methods of the Ultar account (`account_service`).
pub fn is_link_method(method: &str) -> bool {
    [
        Status::METHOD,
        SignIn::METHOD,
        SignOut::METHOD,
        Create::METHOD,
        SetServer::METHOD,
        SetService::METHOD,
        ChangePassword::METHOD,
        Delete::METHOD,
        DeviceSignOut::METHOD,
        DeviceRemove::METHOD,
        PortalStart::METHOD,
        PortalCancel::METHOD,
        ultar_bus::messages::account_service::HelperTicket::METHOD,
        ultar_bus::messages::account_service::MeshProof::METHOD,
    ]
    .contains(&method)
}

/// This device as the account shows it.
struct ThisDevice {
    /// Its name.
    name: String,
    /// Its kind (`laptop`, `desktop`, …).
    kind: String,
}

/// The Ultar account link of this device.
pub struct Link<S: Server> {
    server: S,
    default_server: String,
    portal: String,
    pending: Option<Pending>,
    features: Vec<PaidFeature>,
    store: Store,
    this: ThisDevice,
    saved: Saved,
    token: Option<String>,
    devices: Vec<RemoteDevice>,
    phase: Phase,
    error: Option<Text>,
    attempts: u32,
    locked_until: Option<Instant>,
    /// When to ask the server next for commands from the portal.
    next_commands: Option<Instant>,
}

fn text(key: Key) -> Text {
    Text::key(key.key())
}

fn reason(e: &LinkError) -> Key {
    match e {
        LinkError::WrongPassword => Key::LinkWrongPassword,
        LinkError::NameTaken => Key::LinkNameTaken,
        LinkError::Rejected => Key::LinkRejected,
        LinkError::Unreachable => Key::Unreachable,
        LinkError::Throttled => Key::LinkThrottled,
        LinkError::SessionEnded => Key::SessionEnded,
        LinkError::NotManager => Key::NotManager,
        LinkError::PortalRequired => Key::PortalRequired,
        LinkError::PortalAlreadyLinked => Key::PortalAlreadyLinked,
        LinkError::PortalRejected => Key::PortalExpired,
        LinkError::Server => Key::ServerError,
    }
}

fn valid_host(server: &str) -> bool {
    !server.is_empty()
        && server.len() <= MAX_SERVER
        && server
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-.:[]".contains(&b))
}

impl<S: Server> Link<S> {
    /// The link as the files left it. `default_server` is used until the person sets another;
    /// `kind` is this device's kind word (`desktop`, `phone`…).
    pub fn open(
        server: S,
        default_server: &str,
        store: Store,
        device_name: &str,
        kind: &str,
    ) -> Self {
        let saved = store.load();
        let token = store.token();
        let phase = if token.is_some() {
            Phase::Offline
        } else {
            Phase::SignedOut
        };
        Self {
            server,
            default_server: default_server.to_owned(),
            portal: DEFAULT_PORTAL.to_owned(),
            pending: None,
            features: Vec::new(),
            store,
            this: ThisDevice {
                name: device_name.to_owned(),
                kind: kind.to_owned(),
            },
            saved,
            token,
            devices: Vec::new(),
            phase,
            error: None,
            attempts: SIGN_IN_ATTEMPTS,
            locked_until: None,
            next_commands: None,
        }
    }

    /// Another company portal (tests, a portal of one's own).
    pub fn with_portal(mut self, portal: &str) -> Self {
        portal.clone_into(&mut self.portal);
        self
    }

    fn feature_runs(&self, feature: &str) -> bool {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.features
            .iter()
            .any(|f| f.feature == feature && f.until > now)
    }

    /// Reads the paid functions of the account (kept as they were when the server is away).
    fn load_features(&mut self, host: &str, token: &str) {
        if let Ok(list) = self.server.features(host, token) {
            self.features = list
                .into_iter()
                .map(|(feature, until)| PaidFeature { feature, until })
                .collect();
        }
    }

    fn host(&self) -> String {
        if self.saved.server.is_empty() {
            self.default_server.clone()
        } else {
            self.saved.server.clone()
        }
    }

    fn signed_in(&self) -> bool {
        self.token.is_some()
    }

    /// The sign-in through the portal that waits for the person, as shown.
    fn pairing(&self, now: Instant) -> Option<Pairing> {
        self.pending.as_ref().map(|p| Pairing {
            code: p.code.user_code.clone(),
            url: p.code.url.clone(),
            url_complete: p.code.url_complete.clone(),
            minutes_remaining: (p
                .until
                .saturating_duration_since(now)
                .as_secs()
                .div_ceil(60) as u32)
                .max(1),
        })
    }

    /// The account's devices as shown (at most [`MAX_DEVICES`]); this device with its kind.
    fn device_entries(&self) -> Vec<DeviceEntry> {
        self.devices
            .iter()
            .take(MAX_DEVICES)
            .map(|d| DeviceEntry {
                id: d.id.clone(),
                name: d.name.clone(),
                kind: if d.current {
                    self.this.kind.clone()
                } else {
                    "desktop".into()
                },
                this_device: d.current,
                last_seen: if d.current { 0 } else { d.last_seen },
            })
            .collect()
    }

    /// The account as this device knows it.
    pub fn state(&self, now: Instant) -> AccountState {
        let locked = self.locked_until.filter(|t| *t > now);
        let phase = if self.pending.is_some() {
            Phase::Pairing
        } else if locked.is_some() && !self.signed_in() {
            Phase::Locked
        } else {
            self.phase
        };
        let pairing = self.pairing(now);
        let devices = self.device_entries();
        AccountState {
            phase,
            user: if self.signed_in() {
                self.saved.user.clone()
            } else {
                String::new()
            },
            server: self.host(),
            number: if self.signed_in() {
                self.saved.number.clone()
            } else {
                String::new()
            },
            // a paid service only while its function runs (the VPN is off until switched on)
            services: if self.signed_in() {
                self.saved
                    .services
                    .iter()
                    .copied()
                    .filter(|s| s.paid_feature().is_none_or(|f| self.feature_runs(f)))
                    .collect()
            } else {
                Vec::new()
            },
            features: if self.signed_in() {
                self.features.clone()
            } else {
                Vec::new()
            },
            devices,
            error: self.error.clone(),
            attempts_remaining: self.attempts,
            locked_minutes: locked.map_or(0, |t| (t - now).as_secs().div_ceil(60) as u32),
            pairing,
        }
    }

    /// Asks the server again (at start and on `status` while offline): device session, relay
    /// token and the device list.
    pub fn refresh(&mut self) {
        let Some(token) = self.token.clone() else {
            return;
        };
        let host = self.host();
        let outcome = self
            .server
            .enroll(&host, &token, &self.this.name)
            .and_then(|e| {
                let list = self.server.devices(&host, &token)?;
                Ok((e, list))
            });
        match outcome {
            Ok((enrolled, list)) => {
                self.store.write_relay_token(&enrolled.device_token);
                self.saved.number = enrolled.number;
                self.store.save(&self.saved);
                self.devices = list;
                self.load_features(&host, &token);
                self.phase = Phase::SignedIn;
                self.error = None;
            }
            Err(LinkError::SessionEnded) => self.end_session(Some(Key::SessionEnded)),
            // an account from before the portal: kept (its token attaches it), but switched off
            Err(LinkError::PortalRequired) => {
                self.phase = Phase::LinkRequired;
                self.error = Some(text(Key::PortalRequired));
            }
            Err(e) => {
                self.phase = Phase::Offline;
                self.error = Some(text(reason(&e)));
            }
        }
    }

    fn end_session(&mut self, why: Option<Key>) {
        self.features.clear();
        self.token = None;
        self.store.clear_token();
        self.store.clear_relay_token();
        self.devices.clear();
        self.phase = Phase::SignedOut;
        self.error = why.map(text);
    }

    /// Answers one call; `now` drives the sign-in lock.
    pub fn call(&mut self, call: LinkCall, now: Instant) -> Reply {
        let outcome = match call {
            LinkCall::Status => {
                if self.pending.is_some() {
                    self.tick(now);
                } else if self.phase == Phase::Offline {
                    self.refresh();
                }
                Ok(())
            }
            LinkCall::PortalStart(p) => self.portal_start(&p.user, &p.password, now),
            LinkCall::PortalCancel => {
                self.pending = None;
                Ok(())
            }
            LinkCall::SignIn(s) => self.sign_in(&s.user, &s.password, false, now),
            LinkCall::Create(c) => self.sign_in(&c.user, &c.password, true, now),
            LinkCall::SignOut => {
                self.pending = None;
                if let Some(token) = &self.token {
                    self.server.end_session(&self.host(), token);
                }
                self.end_session(None);
                Ok(())
            }
            LinkCall::SetServer(s) => self.set_server(&s.server),
            LinkCall::SetService(s) => self.set_service(s.service, s.on),
            LinkCall::ChangePassword(c) => self.change_password(&c.old, &c.new),
            // The server offers no deletion of an account; signing another device out is
            // removing it (its tokens end at once).
            LinkCall::Delete(_) => Err(refuse(Key::NotOffered)),
            LinkCall::DeviceSignOut(d) => self.remove_device(&d.device),
            LinkCall::DeviceRemove(d) => self.remove_device(&d.device),
        };
        Reply {
            outcome: outcome.map(|()| self.state(now)),
        }
    }

    fn sign_in(
        &mut self,
        user: &str,
        password: &str,
        create: bool,
        now: Instant,
    ) -> Result<(), Refusal> {
        if self.signed_in() {
            return Err(refuse(Key::AlreadySignedIn));
        }
        if self.locked_until.is_some_and(|t| t > now) {
            return Err(refuse(Key::Locked));
        }
        if user.is_empty() || user.len() > MAX_USER || password.len() > MAX_PASSWORD {
            return Err(refuse(Key::LinkRejected));
        }
        let host = self.host();
        let token = if create {
            self.server.register(&host, user, password)
        } else {
            self.server.login(&host, user, password)
        };
        let token = match token {
            Ok(t) => t,
            Err(e) => return Err(self.failed(e, now)),
        };
        let enrolled = match self.server.enroll(&host, &token, &self.this.name) {
            Ok(e) => e,
            Err(e) => {
                self.error = Some(text(reason(&e)));
                return Err(refuse(reason(&e)));
            }
        };
        self.attempts = SIGN_IN_ATTEMPTS;
        self.locked_until = None;
        self.saved.user = user.to_owned();
        self.saved.number = enrolled.number;
        if !self.store.save_token(&token) {
            return Err(refuse(Key::StoreFailed));
        }
        self.store.write_relay_token(&enrolled.device_token);
        self.store.save(&self.saved);
        self.token = Some(token.clone());
        self.devices = self.server.devices(&host, &token).unwrap_or_default();
        self.phase = Phase::SignedIn;
        self.error = None;
        Ok(())
    }

    /// When the waiting sign-in through the portal wants to ask again (the daemon wakes then).
    /// Also when commands of the portal are due (signed in only).
    pub fn next_wake(&self) -> Option<Instant> {
        let portal = self.pending.as_ref().map(|p| p.next.min(p.until));
        // signed in and never asked yet: at once
        let commands = self
            .signed_in()
            .then(|| self.next_commands.unwrap_or_else(Instant::now));
        match (portal, commands) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn failed(&mut self, e: LinkError, now: Instant) -> Refusal {
        if e == LinkError::WrongPassword {
            self.attempts = self.attempts.saturating_sub(1);
            if self.attempts == 0 {
                self.attempts = SIGN_IN_ATTEMPTS;
                self.locked_until = Some(now + Duration::from_secs(u64::from(LOCK_MINUTES) * 60));
            }
        }
        self.error = Some(text(reason(&e)));
        refuse(reason(&e))
    }
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
