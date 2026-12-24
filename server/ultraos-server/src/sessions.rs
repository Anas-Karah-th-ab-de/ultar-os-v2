//! Ending the sessions of an account (OFFEN-PLAN 7.9).
//!
//! Tokens are stateless; what ends them is the account's token epoch (`accounts.token_epoch`): once
//! it moves on, every account token and device token issued before is dead at the next request.
//! A password change does that – but an account of the company portal has no password here, and
//! nobody should need a new password to sign out a lost device.
//!
//! One account token alone is ended by its name in `account_tokens` (never the token itself):
//! * by its holder (`/v1/account/session/end`), which a device does when its person signs out;
//! * with the device that used it: a device keeps the token of its person for 30 days, so
//!   removing or replacing the device has to end that one too, not only the device's own tokens.
//!
//! Rows are dropped when their token would have expired anyway.

use crate::auth::{self, AccountClaims};
use crate::db::{self, Db};
use crate::entitlements::{bearer, device_of_token, require_account};
use crate::error::ApiError;
use crate::AppState;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::sync::Arc;

/// Schema version 7: account tokens that were ended by themselves or belong to a device.
pub(crate) const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS account_tokens (
    id     TEXT NOT NULL,               -- names the token (auth::AccountClaims::id), hex
    device INTEGER NOT NULL DEFAULT 0,  -- row of the device that uses it; 0: none
    until  INTEGER NOT NULL,            -- expiry of the token
    ended  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (id, device)
);
CREATE INDEX IF NOT EXISTS account_tokens_device ON account_tokens(device);
"#;

/// True when this one token was ended.
pub(crate) fn has_ended(conn: &Connection, token: &AccountClaims) -> bool {
    let ended = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM account_tokens WHERE id = ?1 AND ended = 1)",
        [hex::encode(token.id)],
        |r| r.get(0),
    );
    // a database that does not answer lets nobody in
    ended.unwrap_or(true)
}

/// Keeps that `device` uses `token` (0: no device), or that the token has ended.
fn keep(
    conn: &Connection,
    token: &AccountClaims,
    device: i64,
    ended: bool,
) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM account_tokens WHERE until < ?1", [db::now()])?;
    conn.execute(
        "INSERT INTO account_tokens(id, device, until, ended) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(id, device) DO UPDATE SET ended = MAX(ended, excluded.ended)",
        rusqlite::params![hex::encode(token.id), device, token.expires, ended],
    )?;
    Ok(())
}

fn account_token(st: &AppState, h: &HeaderMap) -> Option<AccountClaims> {
    auth::verify_token_claims(&st.secret, bearer(h)?)
}

/// The device in row `device` registered with the account token of this request (nothing to
/// keep when it came with a device token).
pub(crate) fn used_by(st: &AppState, h: &HeaderMap, device: i64) -> Result<(), ApiError> {
    if let Some(token) = account_token(st, h) {
        keep(&st.db.lock(), &token, device, false)?;
    }
    Ok(())
}

/// The device in row `device` leaves the account: the account tokens it used end with it.
pub(crate) fn end_of_device(conn: &Connection, device: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE account_tokens SET ended = 1 WHERE device = ?1",
        [device],
    )?;
    Ok(())
}

/// `POST /v1/account/session/end` — ends the session of the token that asks, no other. A device
/// token ends with every other token of its device; the device stays registered and gets a new
/// one with its key.
pub async fn end_this(
    State(st): State<Arc<AppState>>,
    h: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    require_account(&st, &h)?;
    match account_token(&st, &h) {
        Some(token) => keep(&st.db.lock(), &token, 0, true)?,
        None => {
            let device = bearer(&h).and_then(|t| device_of_token(&st, t));
            let device = device.ok_or(ApiError::AuthRequired)?;
            st.db.lock().execute(
                "UPDATE devices SET epoch = epoch + 1 WHERE id = ?1",
                [device.device_row],
            )?;
        }
    }
    tracing::info!(event = "session_ended");
    Ok(Json(json!({ "ended": true })))
}

/// Moves the token epoch of `account_id` on; `false`: there is no such account.
fn move_on(conn: &Connection, account_id: i64) -> rusqlite::Result<bool> {
    let changed = conn.execute(
        "UPDATE accounts SET token_epoch = token_epoch + 1 WHERE id = ?1",
        [account_id],
    )?;
    Ok(changed > 0)
}

/// `POST /v1/account/sessions/end` — ends every session of the account, the caller's too. No new
/// token is given: whoever holds a stolen token gains nothing by the call. Devices stay
/// registered and get a new token with their key (`/v1/device/session`); a pending recovery stays.
pub async fn end_all(
    State(st): State<Arc<AppState>>,
    h: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let acc = require_account(&st, &h)?;
    if !move_on(&st.db.lock(), acc)? {
        return Err(ApiError::AuthRequired);
    }
    tracing::info!(event = "sessions_ended");
    Ok(Json(json!({ "ended": true })))
}

/// The operator's way (`ultraos-server admin sessions-end <username>`), with an audit row.
/// `Ok(false)`: no account has this name.
pub fn end_by_name(db: &Db, username: &str) -> rusqlite::Result<bool> {
    let conn = db.lock();
    let id: Option<i64> = conn
        .query_row(
            "SELECT id FROM accounts WHERE username = ?1",
            [username],
            |r| r.get(0),
        )
        .optional()?;
    let Some(id) = id else {
        return Ok(false);
    };
    move_on(&conn, id)?;
    db::audit(&conn, "admin", "sessions.end", &id.to_string())?;
    Ok(true)
}
