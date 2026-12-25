//! Saved Wi-Fi networks: the name and the derived key (PMK, 32 bytes – the
//! password itself is never stored), most recently used first, in a checked
//! state file of mode 0600 (`ultar_svckit::store`). Never logged.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ultar_netproto::wpa::Pmk;
use ultar_svckit::store::{self, StoreError};
use zeroize::Zeroize;

pub use super::flags::Choice;
use super::flags::Flags;
use super::saved_sign_in::SignIns;
use ultar_bus::messages::net::SignIn;

/// Most networks kept.
pub const MAX_SAVED: usize = 64;

#[derive(Serialize, Deserialize, Default)]
struct Stored {
    networks: Vec<(Vec<u8>, Option<[u8; 32]>)>,
}

impl Drop for Stored {
    fn drop(&mut self) {
        for (_, key) in &mut self.networks {
            if let Some(k) = key {
                k.zeroize();
            }
        }
    }
}

/// One saved network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// SSID bytes.
    pub ssid: Vec<u8>,
    /// Key of a secured network (`None`: open).
    pub pmk: Option<Pmk>,
}

/// Passwords of networks joined with SAE (WPA3): its keys depend on both addresses, so the
/// password itself is needed again. Kept in a file of its own beside the list (0600).
#[derive(Serialize, Deserialize, Default)]
struct StoredPasswords {
    passwords: Vec<(Vec<u8>, String)>,
}

impl Drop for StoredPasswords {
    fn drop(&mut self) {
        for (_, p) in &mut self.passwords {
            p.zeroize();
        }
    }
}

/// The saved networks.
#[derive(Debug)]
pub struct Saved {
    path: PathBuf,
    list: Vec<Entry>,
    passwords: Vec<(Vec<u8>, zeroize::Zeroizing<String>)>,
    flags: Flags,
    sign_ins: SignIns,
    /// Something was written since the last look ([`Saved::take_changed`]).
    changed: bool,
}

impl Saved {
    /// Loads `path` (missing or damaged: none saved).
    pub fn load(path: PathBuf) -> Saved {
        let list = store::load::<Stored>(&path)
            .map(|s| {
                s.networks
                    .iter()
                    .take(MAX_SAVED)
                    .map(|(ssid, key)| Entry {
                        ssid: ssid.clone(),
                        pmk: key.map(Pmk::from_bytes),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let passwords = store::load::<StoredPasswords>(&Self::password_path(&path))
            .map(|s| {
                s.passwords
                    .iter()
                    .take(MAX_SAVED)
                    .map(|(ssid, p)| (ssid.clone(), zeroize::Zeroizing::new(p.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let flags = Flags::load(&path, MAX_SAVED);
        let sign_ins = SignIns::load(&path, MAX_SAVED);
        Saved {
            path,
            list,
            passwords,
            flags,
            sign_ins,
            changed: false,
        }
    }

    /// Whether something was written since the last call: whoever shares the file reads it again.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Reads the files again.
    pub fn reload(&mut self) {
        *self = Saved::load(std::mem::take(&mut self.path));
    }

    fn password_path(path: &std::path::Path) -> PathBuf {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push("-sae");
        path.with_file_name(name)
    }

    /// The password of `ssid` saved for SAE.
    pub fn password(&self, ssid: &[u8]) -> Option<&str> {
        self.passwords
            .iter()
            .find(|(s, _)| s == ssid)
            .map(|(_, p)| p.as_str())
    }

    /// Saves the password of a network joined with SAE (only for networks in the list).
    pub fn remember_password(&mut self, ssid: &[u8], password: &str) -> Result<(), StoreError> {
        self.passwords.retain(|(s, _)| s != ssid);
        self.passwords.insert(
            0,
            (ssid.to_vec(), zeroize::Zeroizing::new(password.to_owned())),
        );
        self.save_passwords()
    }

    /// The sign-in of `ssid`, a network with 802.1X.
    pub fn sign_in(&self, ssid: &[u8]) -> Option<&SignIn> {
        self.sign_ins.get(ssid)
    }

    /// Keeps the sign-in of a network in the list.
    pub fn remember_sign_in(&mut self, ssid: &[u8], s: &SignIn) -> Result<(), StoreError> {
        self.changed = true;
        let known: Vec<&[u8]> = self.list.iter().map(|e| e.ssid.as_slice()).collect();
        self.sign_ins.set(ssid, Some(s), &known)
    }

    fn save_passwords(&mut self) -> Result<(), StoreError> {
        self.changed = true;
        let known: Vec<&[u8]> = self.list.iter().map(|e| e.ssid.as_slice()).collect();
        self.passwords
            .retain(|(s, _)| known.contains(&s.as_slice()));
        let stored = StoredPasswords {
            passwords: self
                .passwords
                .iter()
                .map(|(s, p)| (s.clone(), p.as_str().to_owned()))
                .collect(),
        };
        store::save(&Self::password_path(&self.path), &stored)
    }

    /// The entry of `ssid`.
    pub fn get(&self, ssid: &[u8]) -> Option<&Entry> {
        self.list.iter().find(|e| e.ssid == ssid)
    }

    /// Nothing saved.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Names, most recently used first.
    pub fn names(&self) -> Vec<String> {
        self.list
            .iter()
            .map(|e| String::from_utf8_lossy(&e.ssid).into_owned())
            .collect()
    }

    /// Position of `ssid` (0: most recently used).
    pub fn rank(&self, ssid: &[u8]) -> Option<usize> {
        self.list.iter().position(|e| e.ssid == ssid)
    }

    fn save(&mut self) -> Result<(), StoreError> {
        self.changed = true;
        let stored = Stored {
            networks: self
                .list
                .iter()
                .map(|e| (e.ssid.clone(), e.pmk.as_ref().map(|p| *p.expose())))
                .collect(),
        };
        store::save(&self.path, &stored)
    }

    /// Saves (or moves to the front) a network.
    pub fn remember(&mut self, ssid: &[u8], pmk: Option<Pmk>) -> Result<(), StoreError> {
        self.list.retain(|e| e.ssid != ssid);
        self.list.insert(
            0,
            Entry {
                ssid: ssid.to_vec(),
                pmk,
            },
        );
        self.list.truncate(MAX_SAVED);
        self.save()
    }

    /// The choices of `ssid` ("connect automatically", hidden).
    pub fn choice(&self, ssid: &[u8]) -> Choice {
        self.flags.of(ssid)
    }

    /// Sets the choices of a saved network; `Ok(false)` when it is not saved.
    pub fn set_choice(&mut self, ssid: &[u8], choice: Choice) -> Result<bool, StoreError> {
        if self.get(ssid).is_none() {
            return Ok(false);
        }
        self.changed = true;
        let known: Vec<&[u8]> = self.list.iter().map(|e| e.ssid.as_slice()).collect();
        self.flags.set(ssid, choice, &known).map(|()| true)
    }

    /// Every saved network with its choices, most recently used first.
    pub fn with_choices(&self) -> Vec<(Vec<u8>, Choice)> {
        self.list
            .iter()
            .map(|e| (e.ssid.clone(), self.flags.of(&e.ssid)))
            .collect()
    }

    /// Hidden saved networks that are joined automatically (probed for by name).
    pub fn hidden_auto(&self) -> Vec<Vec<u8>> {
        self.with_choices()
            .into_iter()
            .filter(|(_, c)| c.hidden && c.auto_connect)
            .map(|(s, _)| s)
            .collect()
    }

    /// Removes a network; `false` when it was not saved.
    pub fn forget(&mut self, ssid: &[u8]) -> Result<bool, StoreError> {
        let before = self.list.len();
        self.list.retain(|e| e.ssid != ssid);
        if self.list.len() == before {
            return Ok(false);
        }
        if self.password(ssid).is_some() {
            self.save_passwords()?;
        }
        let known: Vec<&[u8]> = self.list.iter().map(|e| e.ssid.as_slice()).collect();
        if self.flags.has(ssid) {
            self.flags.set(ssid, Choice::default(), &known)?;
        }
        if self.sign_ins.get(ssid).is_some() {
            self.sign_ins.set(ssid, None, &known)?;
        }
        self.save().map(|()| true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn kept_0600_most_recent_first_without_the_password() {
        let dir = std::env::temp_dir().join(format!("netd-saved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wifi");
        let mut s = Saved::load(path.clone());
        assert!(s.is_empty());
        let pmk = Pmk::from_passphrase("very secret words", b"home").unwrap();
        s.remember(b"home", Some(pmk.clone())).unwrap();
        s.remember(b"cafe", None).unwrap();
        s.remember(b"home", Some(pmk.clone())).unwrap();
        assert_eq!(s.names(), vec!["home", "cafe"]);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let bytes = std::fs::read(&path).unwrap();
        assert!(!bytes.windows(17).any(|w| w == b"very secret words"));
        let again = Saved::load(path.clone());
        assert_eq!(again.get(b"home").unwrap().pmk, Some(pmk));
        assert_eq!(again.rank(b"cafe"), Some(1));
        let mut again = again;
        assert!(again.forget(b"cafe").unwrap());
        assert!(!again.forget(b"cafe").unwrap());
        for i in 0..70u8 {
            again.remember(&[b'n', i], None).unwrap();
        }
        assert_eq!(Saved::load(path.clone()).names().len(), MAX_SAVED);
        std::fs::write(&path, b"damaged").unwrap();
        assert!(Saved::load(path).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sae_passwords_are_kept_beside_the_list_and_forgotten_with_the_network() {
        let dir = std::env::temp_dir().join(format!("netd-saved-sae-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wifi");
        let mut s = Saved::load(path.clone());
        s.remember(b"home", None).unwrap();
        s.remember_password(b"home", "very secret words").unwrap();
        // a password without its network in the list is not kept
        s.remember_password(b"gone", "other words").unwrap();
        let again = Saved::load(path.clone());
        assert_eq!(again.password(b"home"), Some("very secret words"));
        assert_eq!(again.password(b"gone"), None);
        let mode = std::fs::metadata(dir.join("wifi-sae"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        let mut again = again;
        assert!(again.forget(b"home").unwrap());
        assert_eq!(Saved::load(path).password(b"home"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn choices_are_kept_beside_the_list_and_go_with_the_network() {
        let dir = std::env::temp_dir().join(format!("netd-saved-flags-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wifi");
        let mut s = Saved::load(path.clone());
        let manual = Choice {
            auto_connect: false,
            hidden: true,
        };
        assert!(!s.set_choice(b"home", manual).unwrap(), "not saved");
        s.remember(b"home", None).unwrap();
        s.remember(b"cafe", None).unwrap();
        assert_eq!(s.choice(b"home"), Choice::default(), "automatic by default");
        assert!(s.set_choice(b"home", manual).unwrap());
        let again = Saved::load(path.clone());
        assert_eq!(again.choice(b"home"), manual);
        assert_eq!(again.choice(b"cafe"), Choice::default());
        assert!(again.hidden_auto().is_empty(), "manual: not probed for");
        let mode = std::fs::metadata(dir.join("wifi-flags"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        let mut again = again;
        again.remember(b"home", None).unwrap();
        assert_eq!(
            again.choice(b"home"),
            manual,
            "joining again keeps the choice"
        );
        assert!(again.forget(b"home").unwrap());
        again.remember(b"home", None).unwrap();
        assert_eq!(Saved::load(path).choice(b"home"), Choice::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
