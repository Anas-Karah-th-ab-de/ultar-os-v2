//! Signing in through the company portal `code-craft.tech/portal` (`docs/archiv/PORTAL-KONTO.md`).
//!
//! The device never sees the customer's password: it asks the portal for a code
//! ([`Client::portal_start`], the client's base is the portal), shows it with a QR code, asks
//! again until the customer confirmed it ([`Client::portal_poll`]) and trades the signed
//! confirmation at the Ultar server for an account token ([`Client::portal_sign_in`], the
//! client's base is the Ultar server).

use crate::client::Client;
use crate::error::CloudError;
use serde::Deserialize;
use serde_json::{json, Value};

/// The company portal unless the person or the image chose another.
pub const DEFAULT_PORTAL: &str = ultar_brand::WEBSITE;

/// A started sign-in: the code to show and where to confirm it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PortalLink {
    /// Secret of this device (only sent back to the portal).
    pub device_code: String,
    /// The code to show and type: `XXXX-XXXX`.
    pub user_code: String,
    /// Where to type the code.
    pub verification_uri: String,
    /// The same with the code in it (for the QR code).
    pub verification_uri_complete: String,
    /// Seconds the code stays valid.
    pub expires_in: u64,
    /// Seconds between two questions.
    pub interval: u64,
}

/// What the portal says about a started sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortalPoll {
    /// Not confirmed yet.
    Pending,
    /// Asked too early: wait a little longer.
    SlowDown,
    /// The customer declined.
    Denied,
    /// Unknown, expired or already used.
    Expired,
    /// Confirmed: the signed confirmation (valid a few minutes, once) and the e-mail.
    Approved {
        /// The confirmation for the Ultar server.
        assertion: String,
        /// E-mail of the customer account.
        email: String,
    },
}

/// The account token the Ultar server gave for a confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PortalSession {
    /// Account token.
    pub token: String,
    /// E-mail of the customer account.
    pub email: String,
    /// `existing`, `attached` (an older account was taken over) or `created`.
    pub linked: String,
}

/// An older account (from before the portal) to attach once, by name and password.
#[derive(Debug, Clone, Copy, Default)]
pub struct OlderAccount<'a> {
    /// User name.
    pub user: &'a str,
    /// Password.
    pub password: &'a str,
}

fn poll_answer(v: &Value) -> Result<PortalPoll, CloudError> {
    let text = |f: &str| v.get(f).and_then(Value::as_str).map(str::to_string);
    Ok(match text("status").as_deref() {
        Some("pending") => PortalPoll::Pending,
        Some("slow_down") => PortalPoll::SlowDown,
        Some("denied") => PortalPoll::Denied,
        Some("expired") => PortalPoll::Expired,
        Some("approved") => PortalPoll::Approved {
            assertion: text("assertion").ok_or(CloudError::InvalidResponse)?,
            email: text("email").unwrap_or_default(),
        },
        _ => return Err(CloudError::InvalidResponse),
    })
}

impl Client {
    /// Starts a sign-in at the portal (this client's base is the portal).
    pub fn portal_start(&self, device_name: &str) -> Result<PortalLink, CloudError> {
        let v = self.post(
            "/api/v1/public/ultar/link/start",
            &json!({ "device_name": device_name }),
        )?;
        serde_json::from_value(v).map_err(|_| CloudError::InvalidResponse)
    }

    /// Asks the portal whether the customer confirmed (this client's base is the portal).
    pub fn portal_poll(&self, device_code: &str) -> Result<PortalPoll, CloudError> {
        poll_answer(&self.post(
            "/api/v1/public/ultar/link/poll",
            &json!({ "device_code": device_code }),
        )?)
    }

    /// Trades the confirmation for an account token at the Ultar server (this client's base).
    /// A token of this client (an older account signed in here) is attached to the customer;
    /// so is `older` (name and password).
    pub fn portal_sign_in(
        &self,
        assertion: &str,
        older: OlderAccount<'_>,
    ) -> Result<PortalSession, CloudError> {
        let v = self.post(
            "/v1/account/portal",
            &json!({ "assertion": assertion, "username": older.user, "password": older.password }),
        )?;
        serde_json::from_value(v).map_err(|_| CloudError::InvalidResponse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_answers() {
        assert_eq!(
            poll_answer(&json!({"status":"pending"})).unwrap(),
            PortalPoll::Pending
        );
        assert_eq!(
            poll_answer(&json!({"status":"slow_down"})).unwrap(),
            PortalPoll::SlowDown
        );
        assert_eq!(
            poll_answer(&json!({"status":"denied"})).unwrap(),
            PortalPoll::Denied
        );
        assert_eq!(
            poll_answer(&json!({"status":"expired"})).unwrap(),
            PortalPoll::Expired
        );
        assert_eq!(
            poll_answer(&json!({"status":"approved","assertion":"a.b","email":"k@x.de"})).unwrap(),
            PortalPoll::Approved {
                assertion: "a.b".into(),
                email: "k@x.de".into()
            }
        );
        assert!(poll_answer(&json!({"status":"approved"})).is_err());
        assert!(poll_answer(&json!({})).is_err());
    }
}
