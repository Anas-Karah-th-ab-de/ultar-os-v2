//! Steering the account from the settings: server, services, password, removing a device (moved unchanged out of `link.rs`).

use super::*;

impl<S: Server> Link<S> {
    pub(super) fn set_server(&mut self, server: &str) -> Result<(), Refusal> {
        if self.signed_in() {
            return Err(refuse(Key::AlreadySignedIn));
        }
        let server = server.trim().to_ascii_lowercase();
        if !valid_host(&server) {
            return Err(refuse(Key::LinkRejected));
        }
        self.server
            .health(&server)
            .map_err(|e| refuse(reason(&e)))?;
        self.saved.server = if server == self.default_server {
            String::new()
        } else {
            server
        };
        self.store.save(&self.saved);
        self.error = None;
        Ok(())
    }

    pub(super) fn set_service(&mut self, service: AccountService, on: bool) -> Result<(), Refusal> {
        if !self.signed_in() {
            return Err(refuse(Key::NeedsAccount));
        }
        // VPN and calls are bought in the portal; switching on needs the running function (asked
        // again first: it may have been bought a moment ago)
        if let Some(f) = service
            .paid_feature()
            .filter(|f| on && !self.feature_runs(f))
        {
            if let Some(token) = self.token.clone() {
                let host = self.host();
                self.load_features(&host, &token);
            }
            if !self.feature_runs(f) {
                return Err(refuse(Key::NotPurchased));
            }
        }
        self.saved.services.retain(|s| *s != service);
        if on {
            self.saved.services.push(service);
        }
        self.store.save(&self.saved);
        Ok(())
    }

    pub(super) fn change_password(&mut self, old: &str, new: &str) -> Result<(), Refusal> {
        let token = self
            .token
            .clone()
            .ok_or_else(|| refuse(Key::NeedsAccount))?;
        if new.is_empty() || new.len() > MAX_PASSWORD {
            return Err(refuse(Key::LinkRejected));
        }
        match self.server.change_password(&self.host(), &token, old, new) {
            Ok(new_token) => {
                if !self.store.save_token(&new_token) {
                    return Err(refuse(Key::StoreFailed));
                }
                self.token = Some(new_token);
                // every earlier token ended, the relay's too
                self.refresh();
                Ok(())
            }
            Err(LinkError::SessionEnded) => {
                self.end_session(Some(Key::SessionEnded));
                Err(refuse(Key::SessionEnded))
            }
            Err(e) => Err(refuse(reason(&e))),
        }
    }

    pub(super) fn remove_device(&mut self, device: &str) -> Result<(), Refusal> {
        let token = self
            .token
            .clone()
            .ok_or_else(|| refuse(Key::NeedsAccount))?;
        if self.devices.iter().any(|d| d.current && d.id == device) {
            // this device leaves with "sign out"
            return Err(refuse(Key::NotOffered));
        }
        let host = self.host();
        match self.server.remove_device(&host, &token, device) {
            Ok(()) => {
                self.devices = self.server.devices(&host, &token).unwrap_or_default();
                Ok(())
            }
            Err(LinkError::SessionEnded) => {
                self.end_session(Some(Key::SessionEnded));
                Err(refuse(Key::SessionEnded))
            }
            Err(e) => Err(refuse(reason(&e))),
        }
    }
}
