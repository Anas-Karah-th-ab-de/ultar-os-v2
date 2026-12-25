//! The lock screen without a picture: the state machine of both lock programs
//! (`ultar-lock-core`), which asks the credential and the session service as they do.

use crate::device::WAIT;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::auth::{Secret, Users, Verify};
use ultar_bus::messages::lock::{Lock as LockCall, LockReply};
use ultar_bus::messages::session::{SessionState, SignedIn};
use ultar_bus::{Client, TypedSubscription};
use ultar_lock_core::{LockEffect, LockState, SignInError, Stage};

/// Noon: no parental window matters.
const NOON: u16 = 720;

pub struct Lock {
    client: Client,
    state: Arc<Mutex<LockState>>,
    session: TypedSubscription<SessionState>,
}

impl Lock {
    pub fn new(client: Client) -> Self {
        let state = Arc::new(Mutex::new(LockState::default()));
        let (endpoint, locks) = (client.register("lock").unwrap(), Arc::clone(&state));
        std::thread::spawn(move || {
            while let Ok(request) = endpoint.recv_timeout(Duration::from_secs(600)) {
                let _ = request.respond::<LockCall>(|_| {
                    locks.lock().unwrap().locked();
                    Ok(LockReply { locked: true })
                });
            }
        });
        let session = client.subscribe::<SessionState>().unwrap();
        // a start of the system: locked before anybody is there
        state.lock().unwrap().locked();
        Self {
            client,
            state,
            session,
        }
    }

    /// Reads who has an account.
    pub fn know_people(&self) {
        let mut users = Vec::new();
        crate::device::until("the accounts are known", || {
            users = self
                .client
                .call(&Users {}, WAIT)
                .map_or(Vec::new(), |r| r.users);
            !users.is_empty()
        });
        self.state.lock().unwrap().users = users;
    }

    /// Follows `session.state`; who is in front.
    pub fn in_front(&self) -> Option<String> {
        let mut state = self.state.lock().unwrap();
        while let Ok(Some(said)) = self.session.try_recv() {
            if let Some(left) = state.in_front(said.user.as_deref()) {
                state.next_person(&left);
            }
        }
        state.owner.clone()
    }

    pub fn is_locked(&self) -> bool {
        self.state.lock().unwrap().stage != Stage::Hidden
    }

    /// The person locks the screen.
    pub fn lock(&self) {
        self.state.lock().unwrap().locked();
    }

    /// `name` chooses their card and types `password`; what the screen says when they are not
    /// let in. (`None`: the lock is lifted.) `right` runs when the password was right, before
    /// the session service is asked.
    pub fn sign_in(&self, name: &str, password: &str, right: impl FnOnce()) -> Option<SignInError> {
        self.in_front();
        let verify = {
            let mut state = self.state.lock().unwrap();
            let user = state.users.iter().find(|u| u.name == name).cloned();
            assert!(
                state.stage != Stage::Hidden,
                "nobody signs in on an open screen"
            );
            state.user = user;
            state.show_sign_in();
            state.retry_until_ms = 0;
            state.submit(Secret::new(password.into()), 0, NOON)
        };
        let Some(LockEffect::Verify {
            user,
            method,
            secret,
        }) = verify
        else {
            panic!("the password is not checked: {verify:?}");
        };
        let ask = Verify {
            user,
            method,
            secret,
        };
        let outcome = self.client.call(&ask, WAIT).ok().map(|r| r.outcome);
        let next = self.state.lock().unwrap().verified(outcome, 0);
        if let Some(LockEffect::SignIn { user }) = next {
            right();
            // (the lock programs ask on a thread of their own and wait as long as it takes)
            let outcome = self
                .client
                .call(&SignedIn { user }, WAIT)
                .ok()
                .map(|r| r.outcome);
            self.in_front();
            let mut state = self.state.lock().unwrap();
            if state.came(outcome) == Some(LockEffect::Unlock) {
                state.unlocked();
                return None;
            }
        }
        let state = self.state.lock().unwrap();
        assert_eq!(state.stage, Stage::SignIn, "still locked");
        Some(state.error.expect("the screen says why"))
    }
}
