//! Joining a network that needs a password: the state while the password is asked for,
//! starting the one `net.join` call, and what its answer means for the surface (connected,
//! the password step shows why it failed, the password step opens, or a notice).

use crate::wifi::Wifi;
use ultar_bus::messages::net::{JoinOutcome, WifiSecurity};

/// The join of a network that needs a password (the surface shows its password step).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joining {
    /// The network's name.
    pub ssid: String,
    /// Its security.
    pub security: WifiSecurity,
    /// Save it (reconnect automatically).
    pub remember: bool,
    /// The join call is running.
    pub busy: bool,
    /// How the last try ended (shown at the password field).
    pub failed: Option<JoinOutcome>,
}

impl Joining {
    /// A fresh password step: saved by default, nothing tried yet.
    pub fn new(ssid: &str, security: WifiSecurity) -> Joining {
        Joining {
            ssid: ssid.to_owned(),
            security,
            remember: true,
            busy: false,
            failed: None,
        }
    }

    /// The last try failed because of the password: the way out is typing it again (the
    /// typed text stays in the field).
    pub fn type_again(&self) -> bool {
        self.failed.is_some_and(retry_password)
    }
}

/// `true` for an answer whose way out is typing the password again.
pub fn retry_password(outcome: JoinOutcome) -> bool {
    matches!(
        outcome,
        JoinOutcome::WrongPassword | JoinOutcome::BadPassword | JoinOutcome::PasswordNeeded
    )
}

/// What the answer of `net.join` means for the surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Joined {
    /// Connected; the password step (if any) is closed.
    Connected,
    /// The password step of this network shows why the try failed.
    Failed,
    /// A join without password step needs one: the step is opened with the reason.
    AskPassword,
    /// Nothing shows it: the surface says in a notice that joining failed.
    Unexpected,
}

impl Wifi {
    /// Opens the password step of `ssid`.
    pub fn ask_password(&mut self, ssid: &str, security: WifiSecurity) {
        self.joining = Some(Joining::new(ssid, security));
    }

    /// Closes the password step without joining.
    pub fn cancel_join(&mut self) {
        self.joining = None;
    }

    /// "Save this network" of the password step.
    pub fn set_remember(&mut self, on: bool) {
        if let Some(j) = self.joining.as_mut() {
            j.remember = on;
        }
    }

    /// Starts the try of the password step with a typed password: the network and whether
    /// to save it, for the `net.join` call. `None`: no step, a try runs, or nothing typed.
    pub fn begin_join(&mut self, typed: bool) -> Option<(String, bool)> {
        let j = self.joining.as_mut()?;
        if j.busy || !typed {
            return None;
        }
        j.busy = true;
        j.failed = None;
        Some((j.ssid.clone(), j.remember))
    }

    /// Takes the answer of `net.join` for `ssid` (`None`: the service did not answer).
    pub fn joined(&mut self, ssid: &str, outcome: Option<JoinOutcome>) -> Joined {
        let outcome = outcome.unwrap_or(JoinOutcome::Failed);
        if outcome == JoinOutcome::Connected {
            self.joining = None;
            return Joined::Connected;
        }
        match self.joining.as_mut() {
            Some(j) if j.ssid == ssid => {
                j.busy = false;
                j.failed = Some(outcome);
                Joined::Failed
            }
            _ if matches!(
                outcome,
                JoinOutcome::PasswordNeeded | JoinOutcome::WrongPassword
            ) =>
            {
                let security = self
                    .networks
                    .as_deref()
                    .and_then(|n| n.iter().find(|n| n.ssid == ssid))
                    .map_or(WifiSecurity::Wpa2Personal, |n| n.security);
                let mut j = Joining::new(ssid, security);
                j.failed = Some(outcome);
                self.joining = Some(j);
                Joined::AskPassword
            }
            _ => Joined::Unexpected,
        }
    }
}

/// The name typed for a network that is not listed (hidden networks): trimmed, 1–32
/// octets; `None` when it cannot be a network name. The network service does not yet probe
/// for hidden networks (its scan is a broadcast scan), so no surface offers the step yet.
pub fn typed_ssid(typed: &str) -> Option<String> {
    let name = typed.trim();
    (!name.is_empty() && name.len() <= 32).then(|| name.to_owned())
}

#[cfg(test)]
#[path = "join_tests.rs"]
mod tests;
