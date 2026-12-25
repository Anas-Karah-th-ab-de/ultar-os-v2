//! Ending the sessions of an account (OFFEN-PLAN 7.9).
//!
//! Tokens are stateless; what ends them is the account's token epoch (`accounts.token_epoch`): once
//! it moves on, every account token and device token issued before is dead at the next request.
//! A password change does that – but an account of the company portal has no password here, and
//! nobody should need a new password to sign out a lost device.

use crate::db::{self, Db};
use crate::entitlements::require_account;
use crate::error::ApiError;
use crate::AppState;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::sync::Arc;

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
