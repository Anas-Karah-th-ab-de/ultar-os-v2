//! Ultar accounts through the company portal `code-craft.tech/portal` (`docs/archiv/PORTAL-KONTO.md`).
//!
//! The portal is the sign-in service: an Ultar account belongs to one **customer** account of the
//! portal, its e-mail is mandatory. Staff accounts of the portal are never Ultar accounts.
//!
//! * The device shows a code, the customer confirms it in the portal, the device receives a signed
//!   confirmation (*assertion*, Ed25519) and trades it here for an account token
//!   (`POST /v1/account/portal`). The password is never typed on the device.
//! * An account from before the portal (user name and password) is attached once: by the token of
//!   a device already signed in, or by user name and password in the same request.
//! * With [`PortalConfig::enforce`] an account without portal link is switched off: every
//!   account-bound request answers `portal_required` until it is linked.
//! * The portal lists, renames and removes the devices of a customer (`/v1/portal/devices*`) with
//!   a short-lived assertion signed for exactly that action — no shared secret between the servers.

use crate::accounts::{self, ApiJson, Asker};
use crate::error::ApiError;
use crate::guard::ClientAddr;
use crate::{db, devices, AppState};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::{Extension, Json};
use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use rusqlite::{Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

type Shared = Arc<AppState>;

/// Prefix of the signed message (the portal signs `LABEL || base64url(json)`).
pub const LABEL: &[u8] = b"ultar-portal-assertion-v1\n";
/// Longest accepted assertion text.
pub const MAX_ASSERTION: usize = 2048;
/// Longest lifetime an assertion may claim (the portal issues 300 s for sign-in, 60 s for actions).
pub const MAX_LIFETIME_SECS: i64 = 600;
/// Clock difference between portal and this server that is tolerated.
pub const CLOCK_SKEW_SECS: i64 = 60;
/// Prefix of the user name of an account the portal created (no password sign-in exists for it).
pub const PORTAL_USER_PREFIX: &str = "portal:";
/// Stored instead of a password hash for portal accounts: no PHC string, matches no password.
pub const NO_PASSWORD: &str = "!portal";

/// Settings of the portal link.
#[derive(Debug, Clone, Default)]
pub struct PortalConfig {
    /// Public key of the portal (`GET code-craft.tech/api/v1/public/ultar/account-key`); `None` =
    /// accounts work as before (user name and password).
    pub key: Option<[u8; 32]>,
    /// Accounts without portal link are switched off (`portal_required`).
    pub enforce: bool,
}

impl PortalConfig {
    /// Parses the base64 public key; `None` for anything that is not 32 bytes.
    pub fn parse_key(text: &str) -> Option<[u8; 32]> {
        base64::engine::general_purpose::STANDARD
            .decode(text.trim())
            .ok()?
            .try_into()
            .ok()
    }
}

/// What a valid assertion says.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Assertion {
    /// Always `ultar`.
    pub aud: String,
    /// `login` (device) or `service` (portal action).
    #[serde(rename = "use")]
    pub use_: String,
    /// Action of a `service` assertion.
    #[serde(default)]
    pub act: String,
    /// The customer account in the portal.
    pub sub: String,
    /// Its e-mail (lower case).
    pub email: String,
    /// Always `customer`.
    pub kind: String,
    /// Issued, Unix seconds.
    pub iat: i64,
    /// Expires, Unix seconds.
    pub exp: i64,
    /// Unique id (a sign-in is accepted once).
    pub jti: String,
    /// What the customer holds (paid functions, apps); sent with the sign-in.
    #[serde(default)]
    pub ent: Option<crate::features::Holdings>,
}

fn valid_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| {
            matches!(i, 8 | 13 | 18 | 23) == (b == b'-') && (b == b'-' || b.is_ascii_hexdigit())
        })
}

fn valid_email(text: &str) -> bool {
    let parts: Vec<&str> = text.split('@').collect();
    text.len() <= 254
        && parts.len() == 2
        && !parts[0].is_empty()
        && parts[1].contains('.')
        && !text.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Checks signature, audience, kind, time and form; `use_`/`act` must match. Replay of a `login`
/// assertion is checked separately ([`remember`]).
pub fn verify(key: &[u8; 32], text: &str, use_: &str, act: &str, now: i64) -> Option<Assertion> {
    if text.len() > MAX_ASSERTION {
        return None;
    }
    let (payload, sig) = text.split_once('.')?;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let sig = Signature::from_slice(&b64.decode(sig).ok()?).ok()?;
    let mut msg = LABEL.to_vec();
    msg.extend_from_slice(payload.as_bytes());
    VerifyingKey::from_bytes(key)
        .ok()?
        .verify_strict(&msg, &sig)
        .ok()?;
    let a: Assertion = serde_json::from_slice(&b64.decode(payload).ok()?).ok()?;
    let fresh = a.iat <= now + CLOCK_SKEW_SECS
        && now < a.exp
        && a.exp > a.iat
        && a.exp - a.iat <= MAX_LIFETIME_SECS;
    let shape = a.aud == "ultar"
        && a.kind == "customer"
        && a.use_ == use_
        && a.act == act
        && valid_uuid(&a.sub)
        && valid_email(&a.email)
        && !a.jti.is_empty()
        && a.jti.len() <= 64;
    (fresh && shape).then_some(a)
}

/// Remembers the id of a sign-in assertion until it expires; false if it was used before.
pub fn remember(conn: &Connection, a: &Assertion, now: i64) -> rusqlite::Result<bool> {
    conn.execute(
        "DELETE FROM portal_used WHERE exp < ?1",
        [now - CLOCK_SKEW_SECS],
    )?;
    let n = conn.execute(
        "INSERT OR IGNORE INTO portal_used(jti, exp) VALUES(?1, ?2)",
        rusqlite::params![a.jti, a.exp],
    )?;
    Ok(n == 1)
}

/// The account linked to portal customer `sub`.
pub fn account_of(conn: &Connection, sub: &str) -> rusqlite::Result<Option<i64>> {
    conn.query_row("SELECT id FROM accounts WHERE portal_user=?1", [sub], |r| {
        r.get(0)
    })
    .optional()
}

/// The portal customer an account is linked to (`None` = not linked).
pub fn link_of(conn: &Connection, account_id: i64) -> rusqlite::Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT portal_user FROM accounts WHERE id=?1",
            [account_id],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()?
        .flatten())
}

/// `portal_required` when the portal is enforced and the account is not linked.
pub fn check_linked(st: &AppState, account_id: i64) -> Result<(), ApiError> {
    if st.portal.key.is_some() && st.portal.enforce && link_of(&st.db.lock(), account_id)?.is_none()
    {
        return Err(ApiError::PortalRequired);
    }
    Ok(())
}

/// True when `text` is a fresh, unused sign-in assertion of the portal customer this account is
/// linked to. Used where the server asks for the password again (lost-device recovery): a portal
/// account confirms with the portal instead.
pub fn confirms(st: &AppState, account_id: i64, text: &str) -> Result<bool, ApiError> {
    let Some(key) = st.portal.key else {
        return Ok(false);
    };
    let now = db::now();
    let Some(a) = verify(&key, text, "login", "", now) else {
        return Ok(false);
    };
    let conn = st.db.lock();
    Ok(link_of(&conn, account_id)?.as_deref() == Some(a.sub.as_str()) && remember(&conn, &a, now)?)
}

/// Body of `POST /v1/account/portal`.
#[derive(Deserialize)]
pub struct PortalSignIn {
    assertion: String,
    /// User name of an account from before the portal (to attach it), with its password.
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
}

/// Finds or makes the account of the portal customer `a` in one transaction: their account
/// (`existing`), the `older` one attached (`attached`) or a new one (`created`); takes over the
/// customer's mail and paid functions and writes the audit line.
fn link_account(
    st: &Shared,
    a: &Assertion,
    older: Option<i64>,
    now: i64,
) -> Result<(i64, &'static str), ApiError> {
    let mut conn = st.db.lock();
    let tx = conn.transaction()?;
    let found = account_of(&tx, &a.sub)?;
    let outcome = match (found, older) {
        (Some(id), None) => (id, "existing"),
        (Some(id), Some(old)) if id == old => (id, "existing"),
        // the customer has an Ultar account already: two accounts are never merged
        (Some(_), Some(_)) => return Err(ApiError::PortalAlreadyLinked),
        (None, Some(old)) => {
            if link_of(&tx, old)?.is_some() {
                return Err(ApiError::PortalAlreadyLinked);
            }
            (old, "attached")
        }
        (None, None) => {
            tx.execute(
                "INSERT INTO accounts(username, pw_hash, created) VALUES(?1,?2,?3)",
                rusqlite::params![format!("{PORTAL_USER_PREFIX}{}", a.sub), NO_PASSWORD, now],
            )?;
            (tx.last_insert_rowid(), "created")
        }
    };
    tx.execute(
        "UPDATE accounts SET portal_user=?1, email=?2 WHERE id=?3",
        rusqlite::params![a.sub, a.email, outcome.0],
    )?;
    if let Some(h) = &a.ent {
        crate::features::apply(&tx, outcome.0, h, now)?;
    }
    db::audit(
        &tx,
        &format!("account:{}", outcome.0),
        "portal_sign_in",
        outcome.1,
    )?;
    tx.commit()?;
    Ok(outcome)
}

/// `POST /v1/account/portal` — trades the portal's confirmation for an account token. Finds the
/// account of the customer, or attaches an older account (token of one of its devices, or user
/// name and password), or creates one. Answers `{account_id, token, email, linked}` with
/// `linked` = `existing` | `attached` | `created`.
pub async fn sign_in(
    State(st): State<Shared>,
    h: HeaderMap,
    client: Option<Extension<ClientAddr>>,
    ApiJson(b): ApiJson<PortalSignIn>,
) -> Result<Json<Value>, ApiError> {
    let key = st.portal.key.ok_or(ApiError::PortalNotConfigured)?;
    let now = db::now();
    let a = verify(&key, &b.assertion, "login", "", now).ok_or(ApiError::PortalAssertionInvalid)?;
    if !remember(&st.db.lock(), &a, now)? {
        return Err(ApiError::PortalAssertionInvalid);
    }
    // an older account to attach: by user name and password, else by the token of the request
    let older = if b.username.is_empty() {
        crate::entitlements::bearer(&h)
            .and_then(|t| crate::entitlements::account_of_token_any(&st, t))
    } else {
        let asker = Asker {
            client: client.map_or(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED), |c| {
                c.0 .0
            }),
            managing: false,
        };
        Some(accounts::password_account(&st, &b.username, b.password, asker).await?)
    };
    let (account_id, linked) = link_account(&st, &a, older, now)?;
    let epoch: i64 = st.db.lock().query_row(
        "SELECT token_epoch FROM accounts WHERE id=?1",
        [account_id],
        |r| r.get(0),
    )?;
    tracing::info!(event = "portal_sign_in", linked);
    let token =
        crate::auth::issue_token_epoch(&st.secret, account_id, accounts::TOKEN_TTL_SECS, epoch)
            .ok_or(ApiError::Internal)?;
    Ok(Json(json!({
        "account_id": account_id,
        "token": token,
        "email": a.email,
        "linked": linked,
    })))
}

/// The account of a portal action (`x-ultar-portal` header, assertion for `act`). A customer
/// without Ultar account yet has none (`Ok(None)`).
pub(crate) fn caller(st: &AppState, h: &HeaderMap, act: &str) -> Result<Option<i64>, ApiError> {
    let key = st.portal.key.ok_or(ApiError::PortalNotConfigured)?;
    let text = h
        .get("x-ultar-portal")
        .and_then(|v| v.to_str().ok())
        .ok_or(ApiError::PortalAssertionInvalid)?;
    let a =
        verify(&key, text, "service", act, db::now()).ok_or(ApiError::PortalAssertionInvalid)?;
    let conn = st.db.lock();
    let id = account_of(&conn, &a.sub)?;
    if let Some(id) = id {
        // the e-mail follows the portal
        conn.execute(
            "UPDATE accounts SET email=?1 WHERE id=?2 AND email IS NOT ?1",
            rusqlite::params![a.email, id],
        )?;
    }
    Ok(id)
}

/// `GET /v1/portal/devices` — the devices of the customer for the portal.
pub async fn devices(State(st): State<Shared>, h: HeaderMap) -> Result<Json<Value>, ApiError> {
    let Some(acc) = caller(&st, &h, "devices.list")? else {
        return Ok(Json(json!({ "linked": false, "devices": [] })));
    };
    let (now, cooldown) = (
        st.devices.now_secs(),
        st.devices.config.recovery_cooldown_secs,
    );
    let conn = st.db.lock();
    let mut entries: Vec<Value> = devices::list(&conn, acc, now, cooldown)?
        .into_iter()
        .map(|d| {
            json!({
                "device_id": d.device_id,
                "name": d.name,
                "number": d.number,
                "state": d.state.as_str(),
                "added": d.added,
                "last_seen": d.last_seen,
                "manage": d.manage_in == Some(0),
            })
        })
        .collect();
    for entry in &mut entries {
        let id = entry["device_id"].as_str().unwrap_or_default().to_owned();
        crate::remote::with_commands(&conn, entry, &id, now)?;
    }
    let email: Option<String> =
        conn.query_row("SELECT email FROM accounts WHERE id=?1", [acc], |r| {
            r.get(0)
        })?;
    Ok(Json(json!({
        "linked": true,
        "email": email,
        "devices": entries,
        "limit": st.devices.config.max_devices,
    })))
}

/// Body of the portal's rename.
#[derive(Deserialize)]
pub struct Rename {
    device_id: String,
    name: String,
}

/// `POST /v1/portal/devices/rename`
pub async fn rename(
    State(st): State<Shared>,
    h: HeaderMap,
    ApiJson(r): ApiJson<Rename>,
) -> Result<Json<Value>, ApiError> {
    let acc = caller(&st, &h, "devices.rename")?.ok_or(ApiError::NotFound)?;
    devices::rename(&st.db.lock(), acc, &r.device_id, &r.name)?;
    Ok(Json(json!({ "ok": true })))
}

/// Body that names one device.
#[derive(Deserialize)]
pub struct DeviceRef {
    device_id: String,
}

/// `POST /v1/portal/devices/remove` — the device loses the account at once (tokens, number,
/// signalling socket), the other devices are told.
pub async fn remove(
    State(st): State<Shared>,
    h: HeaderMap,
    ApiJson(r): ApiJson<DeviceRef>,
) -> Result<Json<Value>, ApiError> {
    let acc = caller(&st, &h, "devices.remove")?.ok_or(ApiError::NotFound)?;
    let now = st.devices.now_secs();
    let number = devices::remove(&mut st.db.lock(), acc, &r.device_id, now)?;
    if let Some(number) = &number {
        st.hub.kick(number);
    }
    st.hub.notify_account(
        now,
        acc,
        "device_removed",
        &crate::device_api::notice_prefix(&r.device_id),
    );
    tracing::info!(event = "portal_device_removed");
    Ok(Json(json!({ "removed": true })))
}

/// `POST /v1/portal/entitlements` — what the customer holds after a purchase or a renewal (the
/// whole set). A customer without Ultar account yet gets it with the next sign-in.
pub async fn entitlements(
    State(st): State<Shared>,
    h: HeaderMap,
    ApiJson(holdings): ApiJson<crate::features::Holdings>,
) -> Result<Json<Value>, ApiError> {
    let Some(acc) = caller(&st, &h, "entitlements.set")? else {
        return Ok(Json(json!({ "linked": false })));
    };
    crate::features::apply(&st.db.lock(), acc, &holdings, db::now())?;
    tracing::info!(event = "portal_entitlements");
    Ok(Json(json!({ "linked": true })))
}

#[cfg(test)]
#[path = "portal_tests.rs"]
mod tests;
