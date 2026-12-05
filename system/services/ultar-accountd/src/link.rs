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

/// The server the account uses unless the person chose another (§12.1).
pub const DEFAULT_SERVER: &str = "ultar.code-craft.tech";

/// The company portal that signs Ultar accounts in (`docs/PORTAL-KONTO.md`): the account is a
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

/// The account server as the link needs it. `server` is a host name (with `:port` if any).
pub trait Server {
    /// The server answers.
    fn health(&self, server: &str) -> Result<(), LinkError>;
    /// Account token for user and password.
    fn login(&self, server: &str, user: &str, password: &str) -> Result<String, LinkError>;
    /// Creates the account; its token.
    fn register(&self, server: &str, user: &str, password: &str) -> Result<String, LinkError>;
    /// Registers this device in the account (once; again later gives the same number) and
    /// opens a device session.
    fn enroll(&self, server: &str, token: &str, name: &str) -> Result<Enrolled, LinkError>;
    /// The account's devices, asked as this device.
    fn devices(&self, server: &str, token: &str) -> Result<Vec<RemoteDevice>, LinkError>;
    /// New password; the new account token.
    fn change_password(
        &self,
        server: &str,
        token: &str,
        old: &str,
        new: &str,
    ) -> Result<String, LinkError>;
    /// Removes another device from the account (its tokens end at once).
    fn remove_device(&self, server: &str, token: &str, device: &str) -> Result<(), LinkError>;
    /// The device key's first frame on the signalling socket.
    fn signal_hello(&self, server: &str) -> Result<String, LinkError>;
    /// The device key's answer to the signalling socket's challenge (only for `server`).
    fn signal_answer(&self, server: &str, challenge: &str) -> Result<String, LinkError>;
    /// The device's public key.
    fn device_key(&self) -> Result<[u8; 32], LinkError>;
    /// Signature over `message` with the device key.
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, LinkError>;
    /// TURN credentials: `host:port`, user, password.
    fn turn(&self, server: &str, token: &str) -> Result<(String, String, String), LinkError>;
    /// The paid functions of the account with their end (Unix seconds).
    fn features(&self, server: &str, token: &str) -> Result<Vec<(String, u64)>, LinkError>;
    /// Starts a sign-in at the company portal (`portal` is a base address).
    fn portal_start(&self, portal: &str, name: &str) -> Result<PortalCode, LinkError>;
    /// Asks the portal about a started sign-in.
    fn portal_poll(&self, portal: &str, device_code: &str) -> Result<PortalAnswer, LinkError>;
    /// Trades the portal's confirmation for an account token and the account's e-mail. An older
    /// account is attached: the one of `older_token`, or the one of `user` and `password`.
    fn portal_sign_in(
        &self,
        server: &str,
        assertion: &str,
        older_token: Option<&str>,
        user: &str,
        password: &str,
    ) -> Result<(String, String), LinkError>;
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
    ]
    .contains(&method)
}

/// The Ultar account link of this device.
pub struct Link<S: Server> {
    server: S,
    default_server: String,
    portal: String,
    pending: Option<Pending>,
    features: Vec<PaidFeature>,
    store: Store,
    device_name: String,
    kind: String,
    saved: Saved,
    token: Option<String>,
    devices: Vec<RemoteDevice>,
    phase: Phase,
    error: Option<Text>,
    attempts: u32,
    locked_until: Option<Instant>,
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
            device_name: device_name.to_owned(),
            kind: kind.to_owned(),
            saved,
            token,
            devices: Vec::new(),
            phase,
            error: None,
            attempts: SIGN_IN_ATTEMPTS,
            locked_until: None,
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
        let pairing = self.pending.as_ref().map(|p| Pairing {
            code: p.code.user_code.clone(),
            url: p.code.url.clone(),
            url_complete: p.code.url_complete.clone(),
            minutes_remaining: (p
                .until
                .saturating_duration_since(now)
                .as_secs()
                .div_ceil(60) as u32)
                .max(1),
        });
        let devices = self
            .devices
            .iter()
            .take(MAX_DEVICES)
            .map(|d| DeviceEntry {
                id: d.id.clone(),
                name: d.name.clone(),
                kind: if d.current {
                    self.kind.clone()
                } else {
                    "desktop".into()
                },
                this_device: d.current,
                last_seen: if d.current { 0 } else { d.last_seen },
            })
            .collect();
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
            .enroll(&host, &token, &self.device_name)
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
        let enrolled = match self.server.enroll(&host, &token, &self.device_name) {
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
    pub fn next_wake(&self) -> Option<Instant> {
        self.pending.as_ref().map(|p| p.next.min(p.until))
    }

    fn portal_start(&mut self, user: &str, password: &str, now: Instant) -> Result<(), Refusal> {
        // an older account signed in here may be attached; a working account must sign out first
        if self.signed_in() && self.phase != Phase::LinkRequired {
            return Err(refuse(Key::AlreadySignedIn));
        }
        if user.len() > MAX_USER || password.len() > MAX_PASSWORD {
            return Err(refuse(Key::LinkRejected));
        }
        let code = self
            .server
            .portal_start(&self.portal, &self.device_name)
            .map_err(|e| {
                self.error = Some(text(reason(&e)));
                refuse(reason(&e))
            })?;
        let every = Duration::from_secs(code.interval).clamp(POLL_MIN, POLL_MAX);
        self.pending = Some(Pending {
            until: now + Duration::from_secs(code.expires_in.min(3600)),
            next: now + every,
            every,
            code,
            older_user: user.to_owned(),
            older_password: password.to_owned(),
        });
        self.error = None;
        Ok(())
    }

    /// Asks the portal when it is time; finishes the sign-in once the customer confirmed.
    /// True when the state changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(p) = self.pending.as_mut() else {
            return false;
        };
        if now >= p.until {
            self.pending = None;
            self.error = Some(text(Key::PortalExpired));
            return true;
        }
        if now < p.next {
            return false;
        }
        p.next = now + p.every;
        let device_code = p.code.device_code.clone();
        match self.server.portal_poll(&self.portal, &device_code) {
            // the portal away for a moment: the code stays, ask again later
            Ok(PortalAnswer::Pending) | Err(LinkError::Unreachable) => false,
            Ok(PortalAnswer::SlowDown) => {
                p.every = (p.every + POLL_MIN).min(POLL_MAX);
                false
            }
            Ok(PortalAnswer::Denied) => {
                self.pending = None;
                self.error = Some(text(Key::PortalDenied));
                true
            }
            Ok(PortalAnswer::Expired) | Err(_) => {
                self.pending = None;
                self.error = Some(text(Key::PortalExpired));
                true
            }
            Ok(PortalAnswer::Approved(assertion)) => {
                let p = self.pending.take();
                let (user, password) = p.map_or((String::new(), String::new()), |p| {
                    (p.older_user, p.older_password)
                });
                if let Err(r) = self.finish_portal(&assertion, &user, &password) {
                    self.error = Some(r.reason);
                }
                true
            }
        }
    }

    fn finish_portal(
        &mut self,
        assertion: &str,
        user: &str,
        password: &str,
    ) -> Result<(), Refusal> {
        let host = self.host();
        let older = self.token.clone();
        let (token, email) = self
            .server
            .portal_sign_in(&host, assertion, older.as_deref(), user, password)
            .map_err(|e| refuse(reason(&e)))?;
        let enrolled = self
            .server
            .enroll(&host, &token, &self.device_name)
            .map_err(|e| refuse(reason(&e)))?;
        self.attempts = SIGN_IN_ATTEMPTS;
        self.locked_until = None;
        self.saved.user = email;
        self.saved.number = enrolled.number;
        if !self.store.save_token(&token) {
            return Err(refuse(Key::StoreFailed));
        }
        self.store.write_relay_token(&enrolled.device_token);
        self.store.save(&self.saved);
        self.token = Some(token.clone());
        self.devices = self.server.devices(&host, &token).unwrap_or_default();
        self.load_features(&host, &token);
        self.phase = Phase::SignedIn;
        self.error = None;
        Ok(())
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

    fn set_server(&mut self, server: &str) -> Result<(), Refusal> {
        if self.signed_in() {
            return Err(refuse(Key::AlreadySignedIn));
        }
        let server = server.trim().to_ascii_lowercase();
        if !valid_host(&server) {
            return Err(refuse(Key::LinkRejected));
        }
        self.server
            .health(&server)
            .map_err(|e| refuse(reason(&e)))?;
        self.saved.server = if server == self.default_server {
            String::new()
        } else {
            server
        };
        self.store.save(&self.saved);
        self.error = None;
        Ok(())
    }

    fn set_service(&mut self, service: AccountService, on: bool) -> Result<(), Refusal> {
        if !self.signed_in() {
            return Err(refuse(Key::NeedsAccount));
        }
        // VPN and calls are bought in the portal; switching on needs the running function (asked
        // again first: it may have been bought a moment ago)
        if let Some(f) = service
            .paid_feature()
            .filter(|f| on && !self.feature_runs(f))
        {
            if let Some(token) = self.token.clone() {
                let host = self.host();
                self.load_features(&host, &token);
            }
            if !self.feature_runs(f) {
                return Err(refuse(Key::NotPurchased));
            }
        }
        self.saved.services.retain(|s| *s != service);
        if on {
            self.saved.services.push(service);
        }
        self.store.save(&self.saved);
        Ok(())
    }

    fn change_password(&mut self, old: &str, new: &str) -> Result<(), Refusal> {
        let token = self
            .token
            .clone()
            .ok_or_else(|| refuse(Key::NeedsAccount))?;
        if new.is_empty() || new.len() > MAX_PASSWORD {
            return Err(refuse(Key::LinkRejected));
        }
        match self.server.change_password(&self.host(), &token, old, new) {
            Ok(new_token) => {
                if !self.store.save_token(&new_token) {
                    return Err(refuse(Key::StoreFailed));
                }
                self.token = Some(new_token);
                // every earlier token ended, the relay's too
                self.refresh();
                Ok(())
            }
            Err(LinkError::SessionEnded) => {
                self.end_session(Some(Key::SessionEnded));
                Err(refuse(Key::SessionEnded))
            }
            Err(e) => Err(refuse(reason(&e))),
        }
    }

    fn remove_device(&mut self, device: &str) -> Result<(), Refusal> {
        let token = self
            .token
            .clone()
            .ok_or_else(|| refuse(Key::NeedsAccount))?;
        if self.devices.iter().any(|d| d.current && d.id == device) {
            // this device leaves with "sign out"
            return Err(refuse(Key::NotOffered));
        }
        let host = self.host();
        match self.server.remove_device(&host, &token, device) {
            Ok(()) => {
                self.devices = self.server.devices(&host, &token).unwrap_or_default();
                Ok(())
            }
            Err(LinkError::SessionEnded) => {
                self.end_session(Some(Key::SessionEnded));
                Err(refuse(Key::SessionEnded))
            }
            Err(e) => Err(refuse(reason(&e))),
        }
    }
}

impl<S: Server> Link<S> {
    /// Answers the call service (device key and relay); only while signed in.
    pub fn device(&mut self, call: DeviceCall) -> DeviceReply {
        let outcome = match self.token.clone() {
            None => Err(refuse(Key::NeedsAccount)),
            Some(token) => self.device_answer(call, &token).map_err(|e| {
                if e == LinkError::SessionEnded {
                    self.end_session(Some(Key::SessionEnded));
                }
                refuse(reason(&e))
            }),
        };
        DeviceReply { outcome }
    }

    fn device_answer(&self, call: DeviceCall, token: &str) -> Result<DeviceAnswer, LinkError> {
        let host = self.host();
        Ok(match call {
            DeviceCall::Hello => DeviceAnswer::Frame(self.server.signal_hello(&host)?),
            DeviceCall::Answer(c) if c.len() <= MAX_CHALLENGE => {
                DeviceAnswer::Frame(self.server.signal_answer(&host, &c)?)
            }
            DeviceCall::Answer(_) => return Err(LinkError::Rejected),
            DeviceCall::Key => DeviceAnswer::Key(self.server.device_key()?),
            DeviceCall::SignCall(t) => {
                let mut m = CALL_SIGN_LABEL.to_vec();
                m.extend_from_slice(&t);
                DeviceAnswer::Signature(self.server.sign(&m)?)
            }
            DeviceCall::Turn => {
                let (server, user, password) = self.server.turn(&host, token)?;
                DeviceAnswer::Turn {
                    server,
                    user,
                    password,
                }
            }
        })
    }
}

/// A call of the call service (decoded by the daemon).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeviceCall {
    /// `account.device_signal_hello`
    Hello,
    /// `account.device_signal_answer`
    Answer(String),
    /// `account.device_key`
    Key,
    /// `account.device_sign_call` (the transcript hash)
    SignCall([u8; 32]),
    /// `account.device_turn`
    Turn,
}

/// True for the call service's methods (`account_device`).
pub fn is_device_method(method: &str) -> bool {
    use ultar_bus::messages::account_device as d;
    [
        d::SignalHello::METHOD,
        d::SignalAnswer::METHOD,
        d::DeviceKey::METHOD,
        d::SignCall::METHOD,
        d::Turn::METHOD,
    ]
    .contains(&method)
}

/// The device call of a bus request (`account.device_*`), if it decodes.
pub fn decode_device(r: &ultar_bus::IncomingRequest) -> Option<DeviceCall> {
    use ultar_bus::messages::account_device as d;
    let m = r.method();
    Some(match m {
        _ if m == d::SignalHello::METHOD => DeviceCall::Hello,
        _ if m == d::SignalAnswer::METHOD => {
            DeviceCall::Answer(r.decode::<d::SignalAnswer>().ok()?.challenge)
        }
        _ if m == d::DeviceKey::METHOD => DeviceCall::Key,
        _ if m == d::SignCall::METHOD => {
            DeviceCall::SignCall(r.decode::<d::SignCall>().ok()?.transcript)
        }
        _ if m == d::Turn::METHOD => DeviceCall::Turn,
        _ => return None,
    })
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
