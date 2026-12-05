//! Signing in through the company portal: starting, asking it while the person confirms, finishing (moved unchanged out of `link.rs`).

use super::*;

impl<S: Server> Link<S> {
    pub(super) fn portal_start(
        &mut self,
        user: &str,
        password: &str,
        now: Instant,
    ) -> Result<(), Refusal> {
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

    pub(super) fn finish_portal(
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
}
