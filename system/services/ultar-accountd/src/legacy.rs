//! Automatic sign-in: whether it can take effect, and the one-time takeover of the old device
//! setting `users.auto_login`.
//!
//! The sign-in screen follows only this service's marking (`account.users`, one user at
//! most, changed by an administrator in the system dialog). It takes effect only when the
//! data partition is encrypted and was unlocked at start (the kernel's control file says
//! `open`): a device that is stolen while switched off then opens nothing. The credential
//! store has no account without a password, so there is no other case.
//!
//! The old setting is taken over once, when nobody is marked yet, as soon as the user it
//! names is known; from then on (also after a restart: a line in the account file) it is
//! ignored.

use super::Accounts;

impl Accounts {
    /// The kernel says the data partition is encrypted and open (unreadable: no) – or this is a
    /// laboratory kernel, which never ships (see [`crate::core::Config::lab`]).
    pub fn auto_login_possible(&self) -> bool {
        let read = |p: &Option<std::path::PathBuf>| {
            p.as_ref().and_then(|p| std::fs::read_to_string(p).ok())
        };
        read(&self.config.crypt).is_some_and(|s| s.trim() == "open")
            || read(&self.config.lab)
                .is_some_and(|s| s.lines().any(|l| l.trim() == "bau labor"))
    }

    /// The old setting's value as settingsd answered it at start; `true` when a user was
    /// marked because of it. Ignored once taken over.
    pub fn legacy_auto_login(&mut self, user: Option<String>) -> bool {
        self.legacy = Some(user);
        self.retry_legacy()
    }

    /// Takes over the waiting old setting if it can be decided now (see the module text).
    pub(super) fn retry_legacy(&mut self) -> bool {
        let Some(user) = self.legacy.clone() else {
            return false;
        };
        let Ok(stored) = &self.stored else {
            return false;
        };
        if stored.legacy_taken {
            self.legacy = None;
            return false;
        }
        let marked = stored.users.iter().any(|u| u.auto_login);
        let take = match user {
            Some(name) if !marked => {
                if !stored.users.iter().any(|u| u.name == name) {
                    // its user is not known yet (the credential store answers later)
                    return false;
                }
                Some(name)
            }
            _ => None,
        };
        let done = self.edit(|s| {
            s.legacy_taken = true;
            if let Some(name) = &take {
                for u in &mut s.users {
                    u.auto_login = u.name == *name;
                }
            }
        });
        if done.is_err() {
            return false;
        }
        self.legacy = None;
        take.is_some()
    }
}
