//! The phone lock screen on the bus: it offers `lock.lock`, asks the authentication service
//! (`auth.users`, `auth.verify`), asks the session service to let the person in, follows who
//! is in front (`session.state`) and whose home screen the shell shows (`shell.person`), and
//! counts the waiting notifications per app (never their content). It follows the person's look
//! (`settings.changed`), what the start proved (`security.state`, for the line "encrypted")
//! and whether the mobile network can carry an emergency call (`call.state`); the emergency
//! call itself carries no number (`call.emergency`).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::auth::{self, Method, Outcome, Secret, UserInfo};
use ultar_bus::messages::call::{CallState, Cellular, Emergency};
use ultar_bus::messages::lock::{Lock, SERVICE};
use ultar_bus::messages::security::SecurityFacts;
use ultar_bus::messages::settings::Changed;
use ultar_bus::messages::session::SessionOutcome;
use ultar_bus::messages::shell::ShellPerson;
use ultar_bus::messages::{notify, power, session};
use ultar_bus::{Client, ClientOptions, IncomingRequest, ServiceEndpoint, TypedSubscription};

/// How long one call may take.
const CALL: Duration = Duration::from_secs(3);
/// `auth.verify` may take longer (the hash is slow on purpose).
const VERIFY: Duration = Duration::from_secs(10);

/// The lock screen's bus connection.
pub struct LockLink {
    client: Client,
    endpoint: Option<ServiceEndpoint>,
    posted: Option<TypedSubscription<notify::Posted>>,
    dismissed: Option<TypedSubscription<notify::Dismissed>>,
    /// Waiting notifications: id → app.
    notes: BTreeMap<u64, String>,
    changed: Option<TypedSubscription<Changed>>,
    facts: Option<TypedSubscription<SecurityFacts>>,
    calls: Option<TypedSubscription<CallState>>,
    sessions: Option<TypedSubscription<session::SessionState>>,
    shell: Option<TypedSubscription<ShellPerson>>,
}

impl std::fmt::Debug for LockLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LockLink").finish_non_exhaustive()
    }
}

impl LockLink {
    /// Tells the bus whether the session is locked now (`lock.state`, retained): the helper
    /// and voice control act only for a person who is there (SECURITY-AUDIT S-05).
    pub fn tell_locked(&self, locked: bool) {
        let _ = self
            .client
            .publish(&ultar_bus::messages::lock::LockStatus { locked });
    }

    /// Connects, offers `lock` and follows the notifications; `None` without a bus.
    pub fn connect(path: &Path, name: &str) -> Option<LockLink> {
        let client = Client::connect(path, ClientOptions::named(name)).ok()?;
        let endpoint = client.register(SERVICE).ok();
        // Like the desktop's lock screen: only what is posted while it runs is counted
        // (its rights allow no list of notifications and no content).
        let posted = client.subscribe().ok();
        let dismissed = client.subscribe().ok();
        let notes = BTreeMap::new();
        Some(LockLink {
            endpoint,
            posted,
            dismissed,
            notes,
            changed: client.subscribe().ok(),
            facts: client.subscribe().ok(),
            calls: client.subscribe().ok(),
            sessions: client.subscribe().ok(),
            shell: client.subscribe().ok(),
            client,
        })
    }

    /// Waiting notifications per app, by app id.
    pub fn counts(&self) -> Vec<(String, usize)> {
        let mut by_app: BTreeMap<&str, usize> = BTreeMap::new();
        for app in self.notes.values() {
            *by_app.entry(app.as_str()).or_default() += 1;
        }
        by_app.into_iter().map(|(a, n)| (a.to_owned(), n)).collect()
    }

    /// Takes new and dismissed notifications; `true` when the counts changed.
    pub fn poll_notes(&mut self) -> bool {
        let mut changed = false;
        while let Some(Ok(Some(p))) = self.posted.as_ref().map(|s| s.try_recv()) {
            self.notes
                .insert(p.id, super::bus::shell_id(&p.post.app_id));
            changed = true;
        }
        while let Some(Ok(Some(d))) = self.dismissed.as_ref().map(|s| s.try_recv()) {
            changed |= self.notes.remove(&d.id).is_some();
        }
        changed
    }

    /// Reads the look once (start).
    pub fn read_look(&self, look: &mut super::look::Follow) {
        look.read(&self.client);
    }

    /// Follows the look; `true` when it changed.
    pub fn poll_look(&self, look: &mut super::look::Follow) -> bool {
        look.poll(&self.changed)
    }

    /// The last `security.state`, when a new one came.
    pub fn poll_facts(&self) -> Option<SecurityFacts> {
        let mut last = None;
        while let Some(Ok(Some(f))) = self.facts.as_ref().map(|s| s.try_recv()) {
            last = Some(f);
        }
        last
    }

    /// The mobile network's availability, when a new call state came.
    pub fn poll_cellular(&self) -> Option<Cellular> {
        let mut last = None;
        while let Some(Ok(Some(c))) = self.calls.as_ref().map(|s| s.try_recv()) {
            last = Some(c.lines.cellular);
        }
        last
    }

    /// Starts the emergency call (the call service dials the configured number); `false`
    /// when it could not.
    pub fn emergency(&self) -> bool {
        self.client.call(&Emergency {}, CALL).is_ok()
    }

    /// The next `lock.lock` request; other methods are refused.
    pub fn lock_request(&self) -> Option<IncomingRequest> {
        loop {
            let request = self.endpoint.as_ref()?.try_recv().ok().flatten()?;
            if request.decode::<Lock>().is_ok() {
                return Some(request);
            }
            let _ = request.fail(ultar_bus::ErrorCode::UnknownMethod);
        }
    }

    /// Every account that can sign in.
    pub fn users(&self) -> Option<Vec<UserInfo>> {
        self.client
            .call(&auth::Users {}, CALL)
            .ok()
            .map(|r| r.users)
    }

    /// Switches the torch (`Some`) or asks (`None`): `None` without a torch.
    pub fn torch(&self, on: Option<bool>) -> Option<bool> {
        let r = self.client.call(&power::Torch { on }, CALL).ok()?;
        r.present.then_some(r.on)
    }

    /// Who is in front, when a new state came (every one of them: a session may have ended and
    /// the next begun since the last look).
    pub fn poll_session(&self) -> Option<Option<String>> {
        let state = self.sessions.as_ref()?.try_recv().ok()??;
        Some(state.user)
    }

    /// Whose home screen the shell shows, when it said so anew.
    pub fn poll_shell(&self) -> Option<Option<String>> {
        let shown = self.shell.as_ref()?.try_recv().ok()??;
        Some(shown.user)
    }

    /// The person whose session ended leaves nothing here: no count of their notifications.
    pub fn forget_notes(&mut self) {
        self.notes.clear();
    }

    /// Asks the session service off the loop to let the person in: the answer comes once their
    /// files are in place; `None`: it did not answer.
    pub fn session_opener(&self) -> impl FnOnce(String) -> Option<SessionOutcome> + Send {
        let client = self.client.clone();
        move |user| {
            let wait = Duration::from_secs(session::SESSION_CALL_SECONDS);
            let reply = client.call(&session::SignedIn { user }, wait);
            reply.ok().map(|r| r.outcome)
        }
    }

    /// One check off the loop over the same connection (the hash takes its time).
    pub fn verifier(&self) -> impl FnOnce(String, Method, Secret) -> Option<Outcome> + Send {
        let client = self.client.clone();
        move |user, method, secret| {
            let request = auth::Verify {
                user,
                method,
                secret,
            };
            client.call(&request, VERIFY).ok().map(|r| r.outcome)
        }
    }
}

/// Whether the mobile network can carry an emergency call now (a SIM is not needed; a radio
/// that is off or missing cannot).
pub fn can_call_emergency(cellular: Cellular) -> bool {
    matches!(
        cellular,
        Cellular::Ready | Cellular::EmergencyOnly | Cellular::NoSim | Cellular::NoNetwork
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_emergency_call_is_offered_only_with_a_radio() {
        assert!(!can_call_emergency(Cellular::NoModem));
        assert!(!can_call_emergency(Cellular::Airplane));
        assert!(can_call_emergency(Cellular::NoSim));
        assert!(can_call_emergency(Cellular::EmergencyOnly));
    }
}
