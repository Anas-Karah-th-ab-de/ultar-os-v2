//! Steering a device from the company portal (`docs/archiv/PORTAL-KONTO.md` §Geräte steuern).
//!
//! The customer picks one of a **fixed, harmless set** of commands in "Meine Ultar-Geräte":
//! `ring` (the device alerts loudly, also when silenced), `lock` (the session locks; the person
//! unlocks with their own password) and `message` (a short text for whoever holds the device).
//! There is deliberately no wiping, no running of programs, no reading of files or of the
//! location: whoever takes over the portal account must not be able to destroy or read anything.
//! Taking the device out of the account (`devices.remove`) already exists.
//!
//! The server keeps the command until the device fetches it (`GET /v1/device/commands`,
//! with its own device token) and reports it done (`POST /v1/device/commands/done`). Every
//! command is told to the account's managing devices as a security notice (`device_command`),
//! so a command nobody of the account gave is seen at once.

use crate::accounts::ApiJson;
use crate::device_api::notice_prefix;
use crate::device_api::Shared;
use crate::device_events::{self, EventKind};
use crate::devices::{self, DeviceState};
use crate::error::ApiError;
use crate::{entitlements::require_device, portal};
use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};

/// The commands a device understands.
pub const COMMANDS: [&str; 3] = ["ring", "lock", "message"];
/// Longest text of a `message`, in characters.
pub const MAX_TEXT: usize = 200;
/// Open commands one device may have; the portal is refused beyond.
pub const MAX_OPEN: i64 = 5;
/// A command not fetched by then is dropped (seconds).
pub const LIFETIME: i64 = 24 * 3600;
/// Finished or expired commands are kept this long for the portal's list (seconds).
pub const KEEP: i64 = 7 * 24 * 3600;
/// Commands the portal lists per device.
pub const LISTED: i64 = 5;

/// Schema of the commands (schema version 6).
pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS device_commands (
    id         INTEGER PRIMARY KEY,
    account_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    device_row INTEGER NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL CHECK (kind IN ('ring','lock','message')),
    text       TEXT NOT NULL DEFAULT '',
    created    INTEGER NOT NULL,
    expires    INTEGER NOT NULL,
    fetched    INTEGER,
    done       INTEGER,
    ok         INTEGER
);
CREATE INDEX IF NOT EXISTS device_commands_open ON device_commands(device_row, done, expires);
";

/// A text for the person holding the device: trimmed, at most [`MAX_TEXT`] characters, no
/// control characters (a line break is allowed).
pub fn clean_text(text: &str) -> Result<String, ApiError> {
    let text = text.trim();
    if text.chars().count() > MAX_TEXT || text.chars().any(|c| c.is_control() && c != '\n') {
        return Err(ApiError::InvalidRequest);
    }
    Ok(text.to_owned())
}

/// State of a command as the portal shows it.
fn state_of(
    done: Option<i64>,
    ok: Option<i64>,
    fetched: Option<i64>,
    expires: i64,
    now: i64,
) -> &'static str {
    match (done, ok) {
        (Some(_), Some(1)) => "done",
        (Some(_), _) => "failed",
        _ if expires <= now => "expired",
        _ if fetched.is_some() => "delivered",
        _ => "waiting",
    }
}

/// Stores a command for the device `device_id` of the account. `NotFound` for a device that is
/// not the account's or not active, `TooManyCommands` beyond [`MAX_OPEN`] open ones.
pub fn give(
    conn: &Connection,
    account_id: i64,
    device_id: &str,
    kind: &str,
    text: &str,
    now: i64,
) -> Result<i64, ApiError> {
    if !COMMANDS.contains(&kind) {
        return Err(ApiError::InvalidRequest);
    }
    let text = clean_text(text)?;
    if kind == "message" && text.is_empty() {
        return Err(ApiError::InvalidRequest);
    }
    let device = devices::by_id(conn, device_id)?
        .filter(|d| d.account_id == account_id && d.state == DeviceState::Active)
        .ok_or(ApiError::NotFound)?;
    conn.execute(
        "DELETE FROM device_commands WHERE account_id=?1 AND created<?2",
        params![account_id, now - KEEP],
    )?;
    let open: i64 = conn.query_row(
        "SELECT COUNT(*) FROM device_commands WHERE device_row=?1 AND done IS NULL AND expires>?2",
        params![device.row, now],
        |r| r.get(0),
    )?;
    if open >= MAX_OPEN {
        return Err(ApiError::TooManyCommands);
    }
    conn.execute(
        "INSERT INTO device_commands(account_id, device_row, kind, text, created, expires)
         VALUES(?1,?2,?3,?4,?5,?6)",
        params![account_id, device.row, kind, text, now, now + LIFETIME],
    )?;
    let id = conn.last_insert_rowid();
    device_events::push(conn, account_id, EventKind::DeviceCommand, device_id, now)?;
    Ok(id)
}

/// The newest commands of a device for the portal (at most [`LISTED`]).
pub fn listed(conn: &Connection, device_row: i64, now: i64) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, kind, created, fetched, done, ok, expires FROM device_commands
         WHERE device_row=?1 ORDER BY id DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![device_row, LISTED], |r| {
        let (done, ok, fetched, expires) = (r.get(4)?, r.get(5)?, r.get(3)?, r.get(6)?);
        Ok(json!({
            "id": r.get::<_, i64>(0)?,
            "command": r.get::<_, String>(1)?,
            "created": r.get::<_, i64>(2)?,
            "state": state_of(done, ok, fetched, expires, now),
        }))
    })?;
    rows.collect()
}

/// The open commands of a device, oldest first; marks them fetched.
pub fn open_for(conn: &Connection, device_row: i64, now: i64) -> rusqlite::Result<Vec<Value>> {
    let list: Vec<Value> = {
        let mut stmt = conn.prepare_cached(
            "SELECT id, kind, text, created FROM device_commands
             WHERE device_row=?1 AND done IS NULL AND expires>?2 ORDER BY id LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![device_row, now, MAX_OPEN], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "command": r.get::<_, String>(1)?,
                "text": r.get::<_, String>(2)?,
                "created": r.get::<_, i64>(3)?,
            }))
        })?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    conn.execute(
        "UPDATE device_commands SET fetched=?2
         WHERE device_row=?1 AND done IS NULL AND expires>?2 AND fetched IS NULL",
        params![device_row, now],
    )?;
    Ok(list)
}

/// The device reports a command of its own done. `NotFound` for another device's command or one
/// reported before.
pub fn finish(
    conn: &Connection,
    device_row: i64,
    id: i64,
    ok: bool,
    now: i64,
) -> Result<(), ApiError> {
    let n = conn.execute(
        "UPDATE device_commands SET done=?3, ok=?4 WHERE id=?1 AND device_row=?2 AND done IS NULL",
        params![id, device_row, now, i64::from(ok)],
    )?;
    if n == 1 {
        Ok(())
    } else {
        Err(ApiError::NotFound)
    }
}

/// Body of the portal's command.
#[derive(Deserialize)]
pub struct Give {
    device_id: String,
    command: String,
    #[serde(default)]
    text: String,
}

/// `POST /v1/portal/devices/command` — the customer steers one of their devices (assertion for
/// `devices.command`). The device fetches it with its next contact (it asks every minute).
pub async fn portal_command(
    State(st): State<Shared>,
    h: HeaderMap,
    ApiJson(g): ApiJson<Give>,
) -> Result<Json<Value>, ApiError> {
    let acc = portal::caller(&st, &h, "devices.command")?.ok_or(ApiError::NotFound)?;
    let now = st.devices.now_secs();
    let id = give(&st.db.lock(), acc, &g.device_id, &g.command, &g.text, now)?;
    st.hub
        .notify_account(now, acc, "device_command", &notice_prefix(&g.device_id));
    tracing::info!(event = "portal_device_command", command = %g.command);
    Ok(Json(json!({ "id": id, "expires": now + LIFETIME })))
}

/// `GET /v1/device/commands` — the open commands of this device (its device token).
pub async fn device_commands(
    State(st): State<Shared>,
    h: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let me = require_device(&st, &h)?;
    let list = open_for(&st.db.lock(), me.device_row, st.devices.now_secs())?;
    Ok(Json(json!({ "commands": list })))
}

/// Body of the device's report.
#[derive(Deserialize)]
pub struct Done {
    id: i64,
    ok: bool,
}

/// `POST /v1/device/commands/done` — this device ran (or could not run) one of its commands.
pub async fn device_done(
    State(st): State<Shared>,
    h: HeaderMap,
    ApiJson(d): ApiJson<Done>,
) -> Result<Json<Value>, ApiError> {
    let me = require_device(&st, &h)?;
    finish(
        &st.db.lock(),
        me.device_row,
        d.id,
        d.ok,
        st.devices.now_secs(),
    )?;
    Ok(Json(json!({ "ok": true })))
}

/// The portal's list entry of a device gets its newest commands.
pub fn with_commands(
    conn: &Connection,
    entry: &mut Value,
    device_id: &str,
    now: i64,
) -> rusqlite::Result<()> {
    let row = devices::by_id(conn, device_id)?.map(|d| d.row);
    let list = match row {
        Some(row) => listed(conn, row, now)?,
        None => Vec::new(),
    };
    entry["commands"] = Value::Array(list);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> crate::db::Db {
        let db = crate::db::Db::open(":memory:").unwrap();
        db.lock()
            .execute_batch(
                "INSERT INTO accounts(id, username, pw_hash, created) VALUES(1,'a','h',0),(2,'b','h',0);",
            )
            .unwrap();
        db
    }

    fn device(conn: &Connection, account: i64, id: &str, state: &str) -> i64 {
        let state = if state == "active" {
            DeviceState::Active
        } else {
            DeviceState::Removed
        };
        conn.execute(
            "INSERT INTO devices(account_id, device_id, state, name, created) VALUES(?1, ?2, ?3, 'x', 0)",
            params![account, id, state.code()],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn only_the_fixed_harmless_commands_are_taken() {
        let db = db();
        let conn = db.lock();
        device(&conn, 1, "dev-a", "active");
        for bad in ["wipe", "exec", "", "RING", "ring "] {
            assert_eq!(
                give(&conn, 1, "dev-a", bad, "", 10),
                Err(ApiError::InvalidRequest),
                "{bad}"
            );
        }
        assert_eq!(
            give(&conn, 1, "dev-a", "message", "  ", 10),
            Err(ApiError::InvalidRequest)
        );
        let long = "x".repeat(MAX_TEXT + 1);
        assert_eq!(
            give(&conn, 1, "dev-a", "message", &long, 10),
            Err(ApiError::InvalidRequest)
        );
        assert_eq!(
            give(&conn, 1, "dev-a", "message", "a\u{1b}[2J", 10),
            Err(ApiError::InvalidRequest)
        );
        assert!(give(
            &conn,
            1,
            "dev-a",
            "message",
            "Bitte 0171 anrufen\nDanke",
            10
        )
        .is_ok());
        assert!(give(&conn, 1, "dev-a", "ring", "", 10).is_ok());
        assert!(give(&conn, 1, "dev-a", "lock", "", 10).is_ok());
    }

    #[test]
    fn another_account_or_a_retired_device_is_not_found() {
        let db = db();
        let conn = db.lock();
        device(&conn, 2, "dev-b", "active");
        device(&conn, 1, "dev-old", "removed");
        assert_eq!(
            give(&conn, 1, "dev-b", "ring", "", 10),
            Err(ApiError::NotFound)
        );
        assert_eq!(
            give(&conn, 1, "dev-old", "ring", "", 10),
            Err(ApiError::NotFound)
        );
        assert_eq!(
            give(&conn, 1, "nobody", "ring", "", 10),
            Err(ApiError::NotFound)
        );
    }

    #[test]
    fn a_device_fetches_its_own_open_commands_and_reports_them_once() {
        let db = db();
        let conn = db.lock();
        let a = device(&conn, 1, "dev-a", "active");
        let b = device(&conn, 1, "dev-b", "active");
        let id = give(&conn, 1, "dev-a", "lock", "", 10).unwrap();
        assert!(open_for(&conn, b, 11).unwrap().is_empty());
        let got = open_for(&conn, a, 11).unwrap();
        assert_eq!((got.len(), got[0]["command"].as_str()), (1, Some("lock")));
        assert_eq!(listed(&conn, a, 12).unwrap()[0]["state"], "delivered");
        // another device cannot finish it
        assert_eq!(finish(&conn, b, id, true, 12), Err(ApiError::NotFound));
        finish(&conn, a, id, true, 12).unwrap();
        assert_eq!(finish(&conn, a, id, true, 13), Err(ApiError::NotFound));
        assert!(open_for(&conn, a, 13).unwrap().is_empty());
        assert_eq!(listed(&conn, a, 13).unwrap()[0]["state"], "done");
    }

    #[test]
    fn open_commands_are_bounded_and_expire() {
        let db = db();
        let conn = db.lock();
        let a = device(&conn, 1, "dev-a", "active");
        for _ in 0..MAX_OPEN {
            give(&conn, 1, "dev-a", "ring", "", 10).unwrap();
        }
        assert_eq!(
            give(&conn, 1, "dev-a", "ring", "", 10),
            Err(ApiError::TooManyCommands)
        );
        // a day later they expired: the device gets none, the portal may give again
        let later = 10 + LIFETIME;
        assert!(open_for(&conn, a, later).unwrap().is_empty());
        assert_eq!(listed(&conn, a, later).unwrap()[0]["state"], "expired");
        assert!(give(&conn, 1, "dev-a", "ring", "", later).is_ok());
    }

    #[test]
    fn every_command_is_a_security_notice_of_the_account() {
        let db = db();
        let conn = db.lock();
        device(&conn, 1, "dev-abcdefgh-1", "active");
        give(&conn, 1, "dev-abcdefgh-1", "lock", "", 10).unwrap();
        let events = device_events::after(&conn, 1, 0).unwrap();
        assert_eq!(
            events.last().map(|e| e.kind.as_str()),
            Some("device_command")
        );
    }
}
