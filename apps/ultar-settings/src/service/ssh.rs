//! The developer access (`ultar-sshd schalter`, OFFEN-PLAN 7.6a) behind Sharing › Developer
//! access, as a port: over the bus ([`BusSsh`]) and for tests ([`SshWorld`]). The service asks
//! an administrator in the system dialog before it changes the list of keys and checks the
//! grant itself; here nothing is decided.

use super::asking::Asking;
use super::bus::{call, Retained, CALL_TIMEOUT};
use super::{PortError, PortResult};
use std::time::Duration;
use ultar_bus::messages::ssh::{
    AddKey, KeyInfo, Keys, RemoveKey, SshError, SshState, CALL_TIMEOUT_MS, MAX_KEY_LINE,
};
use ultar_bus::{Client, Text};

/// A change of the list of keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyChange {
    /// Allow the key of this line (`ssh-ed25519 AAAA… name`).
    Add(String),
    /// Take back the key with this fingerprint.
    Remove(String),
}

/// What the page asks of the developer access.
pub trait SshPort {
    /// Whether it is on, and the allowed keys (`Err`: no such service on this device).
    fn keys(&mut self) -> PortResult<(SshState, Vec<KeyInfo>)>;
    /// Asks for a change; the system dialog opens and the answer comes later
    /// ([`SshPort::changed`]).
    fn change(&mut self, change: KeyChange) -> PortResult<()>;
    /// The answer to the change asked for, once the person decided.
    fn changed(&mut self) -> Option<PortResult<()>>;
}

/// The kinds of keys the access takes, as their lines begin.
const KINDS: [&str; 5] = [
    "ssh-ed25519",
    "ssh-rsa",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
];

/// Whether `line` looks like one public key – said at once in the dialog; the service reads the
/// key itself and has the last word.
pub fn looks_like_key(line: &str) -> bool {
    let mut words = line.split_whitespace();
    let (Some(kind), Some(blob)) = (words.next(), words.next()) else {
        return false;
    };
    let base64 = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=');
    line.len() <= MAX_KEY_LINE
        && !line.contains(['\n', '\r'])
        && KINDS.contains(&kind)
        && blob.len() >= 40
        && blob.starts_with("AAAA")
        && blob.chars().all(base64)
}

/// What a refusal of the service says.
pub fn error_key(code: u32) -> Option<&'static str> {
    Some(match SshError::of(code)? {
        SshError::BadKey => "app.settings.developer.error.bad_key",
        SshError::UnknownKey => "app.settings.developer.error.unknown_key",
        SshError::Known => "app.settings.developer.error.known",
        SshError::Full => "app.settings.developer.error.full",
        SshError::NotConfirmed => "app.settings.developer.error.not_confirmed",
        SshError::Storage => "app.settings.developer.error.storage",
    })
}

/// `ssh` over the bus.
pub struct BusSsh {
    client: Client,
    state: Retained<SshState>,
    asking: Asking<()>,
}

impl std::fmt::Debug for BusSsh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BusSsh")
    }
}

impl BusSsh {
    /// Follows `ssh.state` over `client`.
    pub fn new(client: &Client) -> BusSsh {
        BusSsh {
            client: client.clone(),
            state: Retained::new(client),
            asking: Asking::default(),
        }
    }
}

/// One change is asked for at a time: the system dialog shows one question.
fn busy() -> PortError {
    PortError::Refused(Text::key("app.settings.developer.asking"))
}

impl SshPort for BusSsh {
    fn keys(&mut self) -> PortResult<(SshState, Vec<KeyInfo>)> {
        let state = self.state.get()?;
        let keys = call(&self.client, &Keys {}, CALL_TIMEOUT)?.keys;
        Ok((state, keys))
    }

    fn change(&mut self, change: KeyChange) -> PortResult<()> {
        if self.asking.busy() {
            return Err(busy());
        }
        let client = self.client.clone();
        let wait = Duration::from_millis(CALL_TIMEOUT_MS);
        self.asking.begin("ssh-key", move || match change {
            KeyChange::Add(line) => call(&client, &AddKey { line }, wait).map(|_| ()),
            KeyChange::Remove(fingerprint) => {
                call(&client, &RemoveKey { fingerprint }, wait).map(|_| ())
            }
        })
    }

    fn changed(&mut self) -> Option<PortResult<()>> {
        self.asking.answer()
    }
}

/// The developer access of the test world.
#[derive(Debug, Clone, Default)]
pub struct SshWorld {
    /// On or off (`None`: no such service).
    pub state: Option<SshState>,
    /// The allowed keys.
    pub keys: Vec<KeyInfo>,
    /// What the person answers in the system dialog (`None`: not answered yet).
    pub answer: Option<bool>,
    /// The change that waits for the answer.
    pub asked: Option<KeyChange>,
}

impl SshWorld {
    fn done(&mut self, change: KeyChange) -> PortResult<()> {
        match change {
            KeyChange::Add(line) => {
                let comment = line.split_whitespace().nth(2).unwrap_or_default();
                self.keys.push(KeyInfo {
                    fingerprint: format!("SHA256:neu{}", self.keys.len()),
                    comment: comment.to_owned(),
                    fixed: false,
                });
            }
            KeyChange::Remove(f) => self.keys.retain(|k| k.fingerprint != f),
        }
        Ok(())
    }

    /// The service's list (tests).
    pub fn list(&self) -> PortResult<(SshState, Vec<KeyInfo>)> {
        let state = self.state.ok_or(PortError::Unavailable)?;
        Ok((state, self.keys.clone()))
    }

    /// Takes the question (tests).
    pub fn ask(&mut self, change: KeyChange) -> PortResult<()> {
        if self.asked.is_some() {
            return Err(busy());
        }
        self.asked = Some(change);
        Ok(())
    }

    /// The person's answer, once there is one (tests).
    pub fn take(&mut self) -> Option<PortResult<()>> {
        let yes = self.answer?;
        let change = self.asked.take()?;
        if yes {
            return Some(self.done(change));
        }
        let no = error_key(SshError::NotConfirmed.code()).unwrap_or_default();
        Some(Err(PortError::Refused(Text::key(no))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_line_is_told_from_other_text() {
        let blob = "AAAAC3NzaC1lZDI1NTE5AAAAIAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8g";
        assert!(looks_like_key(&format!("ssh-ed25519 {blob} anna@pc")));
        assert!(
            looks_like_key(&format!("  ssh-ed25519   {blob}")),
            "no name"
        );
        for bad in [
            "",
            "ssh-ed25519",
            blob,
            &format!("ssh-dss {blob}"),
            &format!("ssh-ed25519 {}", &blob[..20]),
            &format!("ssh-ed25519 {blob}!"),
            &format!("ssh-ed25519 {blob}\nssh-ed25519 {blob}"),
            "-----BEGIN OPENSSH PRIVATE KEY-----",
        ] {
            assert!(!looks_like_key(bad), "{bad:?}");
        }
    }

    #[test]
    fn every_refusal_has_its_text() {
        let mut keys: Vec<_> = SshError::ALL.iter().map(|e| error_key(e.code())).collect();
        assert!(keys.iter().all(Option::is_some));
        keys.dedup();
        assert_eq!(keys.len(), SshError::ALL.len());
        assert_eq!(error_key(0), None);
    }
}
