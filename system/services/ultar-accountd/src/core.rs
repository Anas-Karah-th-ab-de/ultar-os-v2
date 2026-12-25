//! The local accounts: who may change what, the checks every change must
//! pass, and the change itself (credential store, home folder, account
//! file – each step undone when a later one fails).
//!
//! Rules (DESKTOP-SPEC §8 "Benutzer"):
//! * the signed-in user may change their own display name and picture, and
//!   their own password with the current one;
//! * everything else – another user, administrator or standard, automatic
//!   sign-in, creating, removing, a password without the current one –
//!   needs an administrator's password in the system dialog;
//! * there is always at least one administrator; the signed-in user cannot
//!   be removed; system names and ids are never given to a person.

use crate::names::{valid_display, valid_name, SystemIds};
use crate::ports::{Belongings, Check, CredError, Credentials, Homes};
use crate::refusal::{refuse, refuse_wait, Key};
use crate::store::{self, StoreError, Stored, UserRecord};
use crate::throttle::Failures;
use std::path::PathBuf;
use ultar_bus::messages::account_local::{
    LocalUser, LocalUsers, Picture, PictureInfo, RemoveData, UserKind, BUILTIN_PICTURES,
    MAX_LOCAL_USERS, MAX_PICTURE_BYTES,
};
use ultar_bus::messages::account_service::Refusal;
use ultar_bus::messages::auth::{Secret, MAX_SECRET};
use ultar_bus::messages::launcher::PersonRemove;

/// Where and with which ids.
#[derive(Clone, Debug)]
pub struct Config {
    /// The service's own directory (account file, pictures).
    pub dir: PathBuf,
    /// First and last id given to people.
    pub uids: (u32, u32),
    /// Names and ids of the system.
    pub system: SystemIds,
    /// The kernel's state of the encrypted data partition (`none`, `locked`, `open`); automatic
    /// sign-in only with `open`. `None` or unreadable: never (fail closed).
    pub crypt: Option<PathBuf>,
    /// The kernel's verity state (`/proc/ultar/verity`): a laboratory kernel (`bau labor`) allows
    /// automatic sign-in also on plain data – a test machine of the owner, driven without a person
    /// (G1, 16.12.2026). `None` or unreadable: only the encrypted, open data partition counts.
    pub lab: Option<PathBuf>,
}

/// A change of local users.
#[derive(Clone, Debug)]
pub enum Op {
    /// A new user.
    Create(ultar_bus::messages::account_local::CreateUser),
    /// Display name.
    Rename(ultar_bus::messages::account_local::RenameUser),
    /// Picture.
    Picture(ultar_bus::messages::account_local::SetPicture),
    /// Password.
    Password(ultar_bus::messages::account_local::SetPassword),
    /// Administrator or standard.
    Kind(ultar_bus::messages::account_local::SetKind),
    /// Automatic sign-in.
    AutoLogin(ultar_bus::messages::account_local::SetAutoLogin),
    /// Removal.
    Remove(ultar_bus::messages::account_local::RemoveUser),
}

impl Op {
    /// The account the change is about (`None`: the device's setting).
    pub fn target(&self) -> Option<&str> {
        match self {
            Op::Create(c) => Some(&c.name),
            Op::Rename(c) => Some(&c.user),
            Op::Picture(c) => Some(&c.user),
            Op::Password(c) => Some(&c.user),
            Op::Kind(c) => Some(&c.user),
            Op::AutoLogin(c) => c.user.as_deref(),
            Op::Remove(c) => Some(&c.user),
        }
    }

    /// Word of the change (i18n key part, log word).
    pub fn word(&self) -> &'static str {
        match self {
            Op::Create(_) => "create",
            Op::Rename(_) => "rename",
            Op::Picture(_) => "picture",
            Op::Password(_) => "password",
            Op::Kind(_) => "kind",
            Op::AutoLogin(_) => "auto_login",
            Op::Remove(_) => "remove",
        }
    }
}

/// The ports one change uses.
pub struct Ports<'a> {
    /// Credential store.
    pub credentials: &'a dyn Credentials,
    /// Home folders.
    pub homes: &'a dyn Homes,
    /// The files and the app data of people.
    pub belongings: &'a dyn Belongings,
}

/// The local accounts.
#[derive(Debug)]
pub struct Accounts {
    config: Config,
    stored: Result<Stored, StoreError>,
    session: Option<String>,
    /// The accounts of the credential store at its last answer (`None`: not answered yet).
    known: Option<Vec<String>>,
    /// The old device setting `users.auto_login`, waiting for its user to be known.
    legacy: Option<Option<String>>,
    failures: Failures,
    warnings: Vec<&'static str>,
}

fn same_secret(a: &Secret, b: &Secret) -> bool {
    ultar_service::secret::constant_time_eq(a.expose().as_bytes(), b.expose().as_bytes())
}

fn check_new_password(new: &Secret, confirm: &Secret) -> Result<(), Refusal> {
    if new.is_empty() || new.len() > MAX_SECRET {
        return Err(refuse(Key::PasswordRejected));
    }
    if !same_secret(new, confirm) {
        return Err(refuse(Key::PasswordsDiffer));
    }
    Ok(())
}

fn check_picture(p: &Picture) -> Result<(), Refusal> {
    let ok = match p {
        Picture::Initials => true,
        Picture::Builtin(n) => *n < BUILTIN_PICTURES,
        Picture::Image(bytes) => bytes.len() <= MAX_PICTURE_BYTES && crate::picture::valid(bytes),
    };
    ok.then_some(()).ok_or_else(|| refuse(Key::PictureInvalid))
}

fn cred(e: CredError) -> Refusal {
    match e {
        CredError::Rejected => refuse(Key::PasswordRejected),
        CredError::Unknown => refuse(Key::CannotSignIn),
        CredError::Unavailable => refuse(Key::CredentialsUnavailable),
    }
}

impl Accounts {
    /// Loads the account file (a damaged file makes every change refused).
    pub fn open(config: Config) -> Accounts {
        let stored = store::load(&config.dir);
        Accounts {
            config,
            stored,
            session: None,
            known: None,
            legacy: None,
            failures: Failures::default(),
            warnings: Vec::new(),
        }
    }

    /// The service's directory.
    pub fn dir(&self) -> &std::path::Path {
        &self.config.dir
    }

    /// The account file could be read.
    pub fn usable(&self) -> bool {
        self.stored.is_ok()
    }

    fn stored(&self) -> Result<&Stored, Refusal> {
        self.stored.as_ref().map_err(|_| refuse(Key::StoreDamaged))
    }

    fn user(&self, name: &str) -> Result<&UserRecord, Refusal> {
        self.stored()?
            .users
            .iter()
            .find(|u| u.name == name)
            .ok_or_else(|| refuse(Key::UnknownUser))
    }

    /// The signed-in user.
    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// There is no account at all (first start: the first one is created
    /// without a dialog by the set-up identity).
    pub fn empty(&self) -> bool {
        self.stored.as_ref().is_ok_and(|s| s.users.is_empty())
    }

    /// What the bus sees.
    pub fn view(&self, credentials_available: bool) -> LocalUsers {
        let users = self
            .stored
            .as_ref()
            .map(|s| s.users.clone())
            .unwrap_or_default();
        LocalUsers {
            users: users
                .into_iter()
                .map(|u| LocalUser {
                    current: self.session.as_deref() == Some(&u.name),
                    can_sign_in: self.can_sign_in(&u.name),
                    name: u.name,
                    uid: u.uid,
                    display_name: u.display,
                    kind: u.kind,
                    picture: u.picture,
                    auto_login: u.auto_login,
                })
                .collect(),
            credentials_available,
            auto_login_possible: self.auto_login_possible(),
        }
    }

    /// The credential store has the account (or has not answered yet: nobody is marked).
    pub fn can_sign_in(&self, name: &str) -> bool {
        self.known
            .as_ref()
            .is_none_or(|k| k.iter().any(|n| n == name))
    }

    /// `account.session` from the sign-in screen.
    pub fn set_session(&mut self, user: Option<String>) -> Result<(), Refusal> {
        if let Some(name) = &user {
            self.user(name)?;
        }
        self.session = user;
        Ok(())
    }

    /// True when the change needs an administrator's password in the
    /// system dialog (the own display name, picture and password with the
    /// current one do not).
    pub fn needs_admin(&self, op: &Op) -> bool {
        let own = self.session.is_some() && op.target() == self.session.as_deref();
        match op {
            Op::Rename(_) | Op::Picture(_) => !own,
            Op::Password(p) => !(own && p.current.is_some()),
            _ => true,
        }
    }

    /// Checks a change before anybody is asked (no dialog for a change that
    /// would be refused anyway).
    pub fn precheck(&self, op: &Op) -> Result<(), Refusal> {
        let s = self.stored()?;
        self.precheck_signs_in(op)?;
        match op {
            Op::Create(c) => {
                if !valid_name(&c.name) {
                    return Err(refuse(Key::InvalidName));
                }
                if self.config.system.names.contains(&c.name) {
                    return Err(refuse(Key::ReservedName));
                }
                if s.users.iter().any(|u| u.name == c.name) {
                    return Err(refuse(Key::NameTaken));
                }
                if s.removed.contains(&c.name) {
                    return Err(refuse(Key::NameRetired));
                }
                if s.users.len() >= MAX_LOCAL_USERS {
                    return Err(refuse(Key::TooManyUsers));
                }
                if !valid_display(&c.display_name) {
                    return Err(refuse(Key::InvalidDisplayName));
                }
                check_new_password(&c.password, &c.confirm)
            }
            Op::Rename(r) => {
                self.user(&r.user)?;
                valid_display(&r.display_name)
                    .then_some(())
                    .ok_or_else(|| refuse(Key::InvalidDisplayName))
            }
            Op::Picture(p) => self.user(&p.user).and_then(|_| check_picture(&p.picture)),
            Op::Password(p) => self
                .user(&p.user)
                .and_then(|_| check_new_password(&p.new, &p.confirm)),
            Op::Kind(k) => self.precheck_kind(&k.user, k.kind),
            Op::AutoLogin(a) => match a.user.as_deref() {
                Some(u) => self.user(u).and_then(|_| {
                    self.auto_login_possible()
                        .then_some(())
                        .ok_or_else(|| refuse(Key::AutoLoginNeedsEncryption))
                }),
                None => Ok(()),
            },
            Op::Remove(r) => self.precheck_remove(&r.user),
        }
    }

    /// A user the credential store forgot can only be removed (no dialog for anything else).
    fn precheck_signs_in(&self, op: &Op) -> Result<(), Refusal> {
        if matches!(op, Op::Create(_) | Op::Remove(_)) {
            return Ok(());
        }
        match op.target() {
            Some(u) if self.user(u).is_ok() && !self.can_sign_in(u) => {
                Err(refuse(Key::CannotSignIn))
            }
            _ => Ok(()),
        }
    }

    /// An administrator that can sign in (one the credential store forgot manages nothing).
    fn manages(&self, u: &UserRecord) -> bool {
        u.kind == UserKind::Administrator && self.can_sign_in(&u.name)
    }

    fn admins(&self) -> usize {
        self.stored
            .as_ref()
            .map_or(0, |s| s.users.iter().filter(|u| self.manages(u)).count())
    }

    fn precheck_kind(&self, user: &str, kind: UserKind) -> Result<(), Refusal> {
        let u = self.user(user)?;
        if self.manages(u) && kind == UserKind::Standard && self.admins() <= 1 {
            return Err(refuse(Key::LastAdmin));
        }
        Ok(())
    }

    fn precheck_remove(&self, user: &str) -> Result<(), Refusal> {
        let u = self.user(user)?;
        if self.session.as_deref() == Some(user) {
            return Err(refuse(Key::CurrentUser));
        }
        if self.manages(u) && self.admins() <= 1 {
            return Err(refuse(Key::LastAdmin));
        }
        Ok(())
    }

    /// Carries out a checked and authorised change.
    pub fn perform(&mut self, op: Op, ports: &Ports<'_>, now: u64) -> Result<(), Refusal> {
        self.precheck(&op)?;
        match op {
            Op::Create(c) => self.create(c, ports),
            Op::Rename(r) => self.rename(&r.user, &r.display_name, ports),
            Op::Picture(p) => self.picture(&p.user, p.picture),
            Op::Password(p) => self.password(p, ports, now),
            Op::Kind(k) => self.kind(&k.user, k.kind, ports),
            Op::AutoLogin(a) => self.edit(|s| {
                for u in &mut s.users {
                    u.auto_login = a.user.as_deref() == Some(u.name.as_str());
                }
            }),
            Op::Remove(r) => self.remove(&r.user, r.data, ports),
        }
    }

    /// Applies an edit to a copy, stores it, and only then takes it.
    fn edit(&mut self, f: impl FnOnce(&mut Stored)) -> Result<(), Refusal> {
        let mut next = self.stored()?.clone();
        f(&mut next);
        store::save(&self.config.dir, &next).map_err(|_| refuse(Key::StoreFailed))?;
        self.stored = Ok(next);
        Ok(())
    }

    fn free_uid(&self) -> Option<u32> {
        self.free_uid_in(self.stored.as_ref().ok()?)
    }

    fn create(
        &mut self,
        c: ultar_bus::messages::account_local::CreateUser,
        ports: &Ports<'_>,
    ) -> Result<(), Refusal> {
        let uid = self.free_uid().ok_or_else(|| refuse(Key::NoFreeId))?;
        ports
            .homes
            .create(&c.name, uid)
            .map_err(|_| refuse(Key::HomeFailed))?;
        let admin = c.kind == UserKind::Administrator;
        let made = ports
            .credentials
            .set_password(&c.name, &c.display_name, &c.password)
            .and_then(|()| ports.credentials.update(&c.name, None, Some(admin)));
        if let Err(e) = made {
            let _ = ports.credentials.remove(&c.name);
            let _ = ports.homes.delete(&c.name);
            return Err(cred(e));
        }
        let record = UserRecord {
            name: c.name.clone(),
            uid,
            display: c.display_name.clone(),
            kind: c.kind,
            picture: PictureInfo::Initials,
            auto_login: false,
        };
        let stored = self.edit(|s| s.users.push(record));
        match stored {
            // the credential store has the account since a moment ago: what it told last does
            // not name it yet (G1: "cannot sign in" stood at the user just added)
            Ok(()) => self.known.iter_mut().for_each(|k| k.push(c.name.clone())),
            Err(_) => {
                let _ = ports.credentials.remove(&c.name);
                let _ = ports.homes.delete(&c.name);
            }
        }
        stored
    }

    fn rename(&mut self, user: &str, display: &str, ports: &Ports<'_>) -> Result<(), Refusal> {
        let old = self.user(user)?.display.clone();
        ports
            .credentials
            .update(user, Some(display), None)
            .map_err(cred)?;
        let result = self.edit(|s| {
            if let Some(u) = s.users.iter_mut().find(|u| u.name == user) {
                u.display = display.to_owned();
            }
        });
        if result.is_err() {
            let _ = ports.credentials.update(user, Some(&old), None);
        }
        result
    }

    fn picture(&mut self, user: &str, picture: Picture) -> Result<(), Refusal> {
        let dir = self.config.dir.clone();
        let counter = self.stored()?.pictures.wrapping_add(1);
        let info = match &picture {
            Picture::Initials => PictureInfo::Initials,
            Picture::Builtin(n) => PictureInfo::Builtin(*n),
            Picture::Image(bytes) => {
                store::save_picture(&dir, user, bytes).map_err(|_| refuse(Key::StoreFailed))?;
                PictureInfo::Custom(counter)
            }
        };
        let custom = matches!(info, PictureInfo::Custom(_));
        self.edit(|s| {
            if custom {
                s.pictures = counter;
            }
            if let Some(u) = s.users.iter_mut().find(|u| u.name == user) {
                u.picture = info;
            }
        })?;
        if !custom {
            store::remove_picture(&dir, user);
        }
        Ok(())
    }

    fn password(
        &mut self,
        p: ultar_bus::messages::account_local::SetPassword,
        ports: &Ports<'_>,
        now: u64,
    ) -> Result<(), Refusal> {
        let display = self.user(&p.user)?.display.clone();
        let own = self.session.as_deref() == Some(p.user.as_str());
        if let (true, Some(current)) = (own, &p.current) {
            let wait = self.failures.remaining(&p.user, now);
            if wait > 0 {
                return Err(refuse_wait(Key::Throttled, wait));
            }
            match ports.credentials.verify(&p.user, current) {
                Check::Granted => self.failures.succeed(&p.user),
                Check::Denied(ms) => {
                    let wait = self.failures.fail(&p.user, now).max(ms);
                    return Err(refuse_wait(Key::WrongPassword, wait));
                }
                Check::Throttled(ms) => return Err(refuse_wait(Key::Throttled, ms)),
                Check::Unavailable => return Err(refuse(Key::CredentialsUnavailable)),
            }
        }
        ports
            .credentials
            .set_password(&p.user, &display, &p.new)
            .map_err(cred)
    }

    fn kind(&mut self, user: &str, kind: UserKind, ports: &Ports<'_>) -> Result<(), Refusal> {
        let old = self.user(user)?.kind;
        let admin = kind == UserKind::Administrator;
        ports
            .credentials
            .update(user, None, Some(admin))
            .map_err(cred)?;
        let result = self.edit(|s| {
            if let Some(u) = s.users.iter_mut().find(|u| u.name == user) {
                u.kind = kind;
            }
        });
        if result.is_err() {
            let _ = ports
                .credentials
                .update(user, None, Some(old == UserKind::Administrator));
        }
        result
    }

    /// Who gets the files of the removed account `uid`: the administrator who is signed in (they
    /// asked for it), else the first one who stays.
    fn heir(&self, uid: u32) -> Option<u32> {
        let users = &self.stored.as_ref().ok()?.users;
        let mut managers = users.iter().filter(|u| u.uid != uid && self.manages(u));
        let here = managers
            .clone()
            .find(|u| self.session.as_ref() == Some(&u.name));
        here.or_else(|| managers.next()).map(|u| u.uid)
    }

    /// The account goes first: from then on nobody comes in with it. What was theirs goes next;
    /// when that fails the account stays listed as one that cannot sign in, and removing it
    /// again goes on where it stopped.
    fn remove(&mut self, user: &str, data: RemoveData, ports: &Ports<'_>) -> Result<(), Refusal> {
        let (uid, name) = self.user(user).map(|u| (u.uid, u.display.clone()))?;
        let heir = self.heir(uid);
        match ports.credentials.remove(user) {
            // A user the credential store forgot: only this file still names it.
            Ok(()) | Err(CredError::Unknown) => {}
            Err(e) => return Err(cred(e)),
        }
        self.known.iter_mut().for_each(|k| k.retain(|n| n != user));
        let theirs = PersonRemove {
            uid,
            name,
            data,
            heir,
        };
        if ports.belongings.remove(&theirs).is_err() {
            return Err(refuse(Key::FilesNotRemoved));
        }
        let home = match data {
            RemoveData::Keep => ports.homes.retire(user, uid),
            RemoveData::Delete => ports.homes.delete(user),
        };
        self.edit(|s| {
            s.users.retain(|u| u.name != user);
            // The id is never given again while files could still carry it, nor is the name.
            s.retired.insert(uid);
            s.removed.insert(user.to_owned());
        })?;
        store::remove_picture(&self.config.dir, user);
        self.failures.forget(user);
        if home.is_err() {
            // The account is gone; its folder stays where it was.
            self.warnings.push("home_not_removed");
        }
        Ok(())
    }

    /// The names of the accounts removed so far.
    pub fn removed(&self) -> Vec<String> {
        let stored = self.stored.as_ref().ok();
        stored.map_or_else(Vec::new, |s| s.removed.iter().cloned().collect())
    }

    /// Things worth a log record since the last call (fixed words).
    pub fn take_warnings(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.warnings)
    }
}

#[path = "adopt.rs"]
mod adopt;
#[path = "legacy.rs"]
mod legacy;
pub use adopt::Adopted;

#[cfg(test)]
#[path = "core_tests.rs"]
mod tests;
