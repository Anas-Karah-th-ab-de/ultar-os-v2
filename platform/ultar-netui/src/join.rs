//! Joining a network that needs a password: the state while the password is asked for,
//! starting the one `net.join` call, and what its answer means for the surface (connected,
//! the password step shows why it failed, the password step opens, or a notice).

use crate::wifi::Wifi;
use ultar_bus::messages::net::{JoinOutcome, NetCode, WifiSecurity};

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
    /// A hidden network: the name and the security are typed and chosen in the step.
    pub hidden: bool,
    /// A code the person scanned named the network and its password.
    pub offered: bool,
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
            hidden: false,
            offered: false,
        }
    }

    /// The last try failed because of the password: the way out is typing it again (the
    /// typed text stays in the field).
    pub fn type_again(&self) -> bool {
        self.failed.is_some_and(retry_password)
    }
}

/// The securities a person can choose for a hidden network, in the order offered.
pub const HIDDEN_SECURITY: [WifiSecurity; 3] = [
    WifiSecurity::Wpa2Personal,
    WifiSecurity::Wpa3Personal,
    WifiSecurity::Open,
];

/// What is wrong with the hidden-network step (shown at the field).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiddenProblem {
    /// The name is empty or longer than 32 octets.
    Name,
    /// A secured network needs a password.
    Password,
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

    /// Opens the step of a network a scanned code names (`settings://wifi/join?…`): the person
    /// sees which one it is and says yes. The surface puts the password of the code into the
    /// field; it is not kept here. `false` while another join runs.
    pub fn ask_offered(&mut self, net: &NetCode) -> bool {
        if self.join_running().is_some() {
            return false;
        }
        let mut j = Joining::new(&net.ssid, net.security);
        j.hidden = net.hidden;
        j.offered = !net.password.is_empty();
        self.joining = Some(j);
        true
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

    /// Opens the step of a hidden network (name, security, password; saved by default).
    pub fn ask_hidden(&mut self) {
        let mut j = Joining::new("", HIDDEN_SECURITY[0]);
        j.hidden = true;
        self.joining = Some(j);
    }

    /// The security chosen in the hidden-network step.
    pub fn set_hidden_security(&mut self, security: WifiSecurity) {
        if let Some(j) = self.joining.as_mut().filter(|j| j.hidden) {
            j.security = security;
        }
    }

    /// Starts the try of the hidden-network step with the typed name: the name, the
    /// security and whether to save it, for the one `net.join_hidden` call. `Ok(None)`: no
    /// such step, or a try runs.
    pub fn begin_hidden(
        &mut self,
        typed_name: &str,
        password_typed: bool,
    ) -> Result<Option<(String, WifiSecurity, bool)>, HiddenProblem> {
        let Some(j) = self.joining.as_mut().filter(|j| j.hidden && !j.busy) else {
            return Ok(None);
        };
        let name = typed_ssid(typed_name).ok_or(HiddenProblem::Name)?;
        if j.security != WifiSecurity::Open && !password_typed {
            return Err(HiddenProblem::Password);
        }
        j.ssid = name.clone();
        j.busy = true;
        j.failed = None;
        Ok(Some((name, j.security, j.remember)))
    }

    /// Starts a join without password step (open or saved network); `false` while another
    /// join runs.
    pub fn begin_direct(&mut self, ssid: &str) -> bool {
        let busy = self.joining.as_ref().is_some_and(|j| j.busy);
        if busy || self.connecting.is_some() {
            return false;
        }
        self.connecting = Some(ssid.to_owned());
        true
    }

    /// The network whose join runs now (password step or direct).
    pub fn join_running(&self) -> Option<&str> {
        let step = self
            .joining
            .as_ref()
            .filter(|j| j.busy)
            .map(|j| j.ssid.as_str());
        step.or(self.connecting.as_deref())
    }

    /// Takes the answer of `net.join` for `ssid` (`None`: the service did not answer).
    pub fn joined(&mut self, ssid: &str, outcome: Option<JoinOutcome>) -> Joined {
        self.connecting = None;
        let outcome = outcome.unwrap_or(JoinOutcome::Failed);
        if outcome == JoinOutcome::Connected {
            self.joining = None;
            return Joined::Connected;
        }
        match self.joining.as_mut() {
            Some(j) if j.ssid == ssid => {
                j.busy = false;
                j.failed = Some(outcome);
                // said to be open, and it is not: the step asks for the password
                if retry_password(outcome) && j.security == WifiSecurity::Open {
                    j.security = WifiSecurity::Wpa2Personal;
                }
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
/// octets; `None` when it cannot be a network name. The network service probes for it by
/// name (`net.join_hidden`).
pub fn typed_ssid(typed: &str) -> Option<String> {
    let name = typed.trim();
    (!name.is_empty() && name.len() <= 32).then(|| name.to_owned())
}

#[cfg(test)]
#[path = "join_tests.rs"]
mod tests;
