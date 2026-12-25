//! One list of local users (finding N11): the credential store of `ultar-authd` is where an
//! account exists. The installer writes the first account there (`ultar-firstboot`), the
//! lock screen and the sign-in screen read it there (`auth.users`). This service keeps only
//! what the credential store does not know (kernel id, picture, automatic sign-in) and takes
//! every account of the store into its file as soon as it sees it: a device installed before
//! this service listed them shows its users after the next start, once and for good.
//!
//! Adopting never writes to the credential store and never sees a hash (`auth.users` names
//! no secret). Name, display name and administrator come from the store: they are what the
//! lock screen shows and what the system dialog checks. A record of this file that the store
//! does not know stays as it is (nothing is removed without an administrator): it is listed as
//! unable to sign in, does not count as an administrator and can only be removed.
//!
//! Every user that can sign in has a home folder: this service (right `file_admin`, which it
//! holds for new users already) makes a missing one, owned by the user, mode 0700.

use super::Accounts;
use crate::names::{valid_display, valid_name};
use crate::ports::{Homes, Known};
use crate::store::{Stored, UserRecord};
use ultar_bus::messages::account_local::{PictureInfo, UserKind, MAX_LOCAL_USERS};

/// What one adoption changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Adopted {
    /// Accounts of the credential store newly taken into the file.
    pub added: usize,
    /// Records whose display name or kind followed the credential store.
    pub aligned: usize,
    /// Accounts left out: a name that is invalid or the system's, no free id, too many.
    pub skipped: usize,
    /// The old automatic sign-in setting marked its user, who arrived now.
    pub legacy: bool,
}

impl Adopted {
    /// The file changed.
    pub fn changed(&self) -> bool {
        self.added + self.aligned > 0 || self.legacy
    }
}

fn kind_of(k: &Known) -> UserKind {
    if k.admin {
        UserKind::Administrator
    } else {
        UserKind::Standard
    }
}

/// The display name the store gives, or the account name when it would not be accepted here.
fn display_of(k: &Known) -> String {
    if valid_display(&k.display) {
        k.display.clone()
    } else {
        k.name.clone()
    }
}

impl Accounts {
    /// Takes the credential store's accounts into the file (see the module text).
    /// A damaged file is never touched (fail closed); a failed write changes nothing.
    pub fn adopt(&mut self, known: &[Known]) -> Adopted {
        self.known = Some(known.iter().map(|k| k.name.clone()).collect());
        let Ok(stored) = &self.stored else {
            return Adopted::default();
        };
        let mut next = stored.clone();
        let mut out = Adopted::default();
        for k in known {
            if let Some(u) = next.users.iter_mut().find(|u| u.name == k.name) {
                out.aligned += usize::from(align(u, k));
            } else if self.admissible(&k.name)
                && !next.removed.contains(&k.name)
                && next.users.len() < MAX_LOCAL_USERS
            {
                match self.free_uid_in(&next) {
                    Some(uid) => {
                        next.users.push(record(k, uid));
                        out.added += 1;
                    }
                    None => out.skipped += 1,
                }
            } else {
                out.skipped += 1;
            }
        }
        if out.skipped > 0 {
            self.warnings.push("adopt_skipped");
        }
        if !out.changed() {
            return out;
        }
        if crate::store::save(&self.config.dir, &next).is_err() {
            self.warnings.push("adopt_failed");
            return Adopted {
                skipped: out.skipped,
                ..Adopted::default()
            };
        }
        self.stored = Ok(next);
        out.legacy = self.retry_legacy();
        out
    }

    /// Makes the missing home folder of every user that can sign in (the installer writes
    /// its account into the credential store only); a folder already there is left as it is.
    /// Nothing before the credential store answered. Returns how many were made.
    pub fn ensure_homes(&mut self, homes: &dyn Homes) -> usize {
        let (Some(_), Ok(stored)) = (&self.known, &self.stored) else {
            return 0;
        };
        let mut made = 0;
        let mut failed = false;
        for u in stored.users.iter().filter(|u| self.can_sign_in(&u.name)) {
            match homes.ensure(&u.name, u.uid) {
                Ok(true) => made += 1,
                Ok(false) => {}
                Err(_) => failed = true,
            }
        }
        if failed {
            self.warnings.push("home_not_made");
        }
        made
    }

    /// A name a person's account may carry here (not the system's).
    fn admissible(&self, name: &str) -> bool {
        valid_name(name) && !self.config.system.names.contains(name)
    }

    /// The first id for people that nobody has, had (kept files) or the system uses.
    pub(super) fn free_uid_in(&self, s: &Stored) -> Option<u32> {
        (self.config.uids.0..=self.config.uids.1).find(|id| {
            !s.users.iter().any(|u| u.uid == *id)
                && !s.retired.contains(id)
                && !self.config.system.ids.contains(id)
        })
    }
}

fn record(k: &Known, uid: u32) -> UserRecord {
    UserRecord {
        name: k.name.clone(),
        uid,
        display: display_of(k),
        kind: kind_of(k),
        picture: PictureInfo::Initials,
        auto_login: false,
    }
}

/// Display name and kind as the credential store has them; true when one changed.
fn align(u: &mut UserRecord, k: &Known) -> bool {
    let (display, kind) = (display_of(k), kind_of(k));
    let changed = u.display != display || u.kind != kind;
    u.display = display;
    u.kind = kind;
    changed
}

#[cfg(test)]
#[path = "adopt_tests.rs"]
mod tests;
