//! Paid functions of an account, bought in the company portal (`docs/archiv/PORTAL-KONTO.md` §Käufe).
//!
//! * **Time-limited** (`features`): `vpn` (Ultar VPN), `calls` (calls over the Ultar number) and
//!   `helper` (the helper's key functions) – each valid until a point in time.
//! * **Once** (apps): a premium app, an entitlement of kind `app` ([`crate::entitlements`]).
//!
//! The portal is the source: it sends what a customer holds with the sign-in confirmation and
//! after every purchase ([`apply`]). With the portal configured, the VPN and calls need their
//! function ([`require`]); without a portal the server behaves as before.

use crate::error::ApiError;
use crate::AppState;
use rusqlite::Connection;
use serde::Deserialize;

/// The time-limited functions.
pub const FEATURES: [&str; 3] = ["vpn", "calls", "helper"];

/// Most apps one message may carry.
pub const MAX_APPS: usize = 500;

/// One time-limited function as the portal sends it.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Feature {
    /// `vpn`, `calls` or `helper`.
    pub feature: String,
    /// Valid until, Unix seconds.
    pub until: i64,
}

/// What a customer holds, as the portal sends it (the whole set every time).
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct Holdings {
    /// Time-limited functions.
    #[serde(default)]
    pub features: Vec<Feature>,
    /// Apps bought once (app ids).
    #[serde(default)]
    pub apps: Vec<String>,
}

fn valid_app_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

/// Takes over what the portal sent: the functions as given (the portal's time is the truth,
/// a function missing from the set ends), apps added (a bought app is never taken away).
pub fn apply(conn: &Connection, account_id: i64, h: &Holdings, now: i64) -> Result<(), ApiError> {
    if h.apps.len() > MAX_APPS || h.features.len() > FEATURES.len() {
        return Err(ApiError::InvalidRequest);
    }
    if h.features
        .iter()
        .any(|f| !FEATURES.contains(&f.feature.as_str()) || f.until < 0)
        || h.apps.iter().any(|a| !valid_app_id(a))
    {
        return Err(ApiError::InvalidRequest);
    }
    conn.execute(
        "DELETE FROM account_features WHERE account_id=?1",
        [account_id],
    )?;
    for f in &h.features {
        conn.execute(
            "INSERT OR REPLACE INTO account_features(account_id, feature, until) VALUES(?1,?2,?3)",
            rusqlite::params![account_id, f.feature, f.until],
        )?;
    }
    for app in &h.apps {
        conn.execute(
            "INSERT OR IGNORE INTO entitlements(account_id, kind, item, granted) VALUES(?1,'app',?2,?3)",
            rusqlite::params![account_id, app, now],
        )?;
    }
    Ok(())
}

/// The functions of an account with their end (expired ones included, the device shows them).
pub fn list(conn: &Connection, account_id: i64) -> rusqlite::Result<Vec<(String, i64)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT feature, until FROM account_features WHERE account_id=?1 ORDER BY feature",
    )?;
    let rows = stmt.query_map([account_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

/// True when the account holds `feature` now.
pub fn active(
    conn: &Connection,
    account_id: i64,
    feature: &str,
    now: i64,
) -> rusqlite::Result<bool> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM account_features WHERE account_id=?1 AND feature=?2 AND until>?3",
        rusqlite::params![account_id, feature, now],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// `not_entitled` when the portal is configured and the account does not hold `feature` now.
pub fn require(st: &AppState, account_id: i64, feature: &str) -> Result<(), ApiError> {
    if st.portal.key.is_none() {
        return Ok(());
    }
    if active(&st.db.lock(), account_id, feature, crate::db::now())? {
        Ok(())
    } else {
        Err(ApiError::NotEntitled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> crate::db::Db {
        let db = crate::db::Db::open(":memory:").unwrap();
        db.lock()
            .execute_batch(
                "INSERT INTO accounts(id, username, pw_hash, created) VALUES(1,'a','h',0);",
            )
            .unwrap();
        db
    }

    fn f(feature: &str, until: i64) -> Feature {
        Feature {
            feature: feature.into(),
            until,
        }
    }

    #[test]
    fn the_portals_set_replaces_functions_and_adds_apps() {
        let db = db();
        let conn = db.lock();
        let h = Holdings {
            features: vec![f("vpn", 200), f("calls", 50)],
            apps: vec!["km-code-craft.office".into()],
        };
        apply(&conn, 1, &h, 10).unwrap();
        assert!(active(&conn, 1, "vpn", 100).unwrap());
        assert!(!active(&conn, 1, "calls", 100).unwrap(), "ran out");
        assert!(!active(&conn, 1, "helper", 100).unwrap());
        assert_eq!(
            list(&conn, 1).unwrap(),
            vec![("calls".into(), 50), ("vpn".into(), 200)]
        );
        // the next set without calls: ended; the app stays
        apply(
            &conn,
            1,
            &Holdings {
                features: vec![f("vpn", 300)],
                apps: vec![],
            },
            20,
        )
        .unwrap();
        assert_eq!(list(&conn, 1).unwrap(), vec![("vpn".into(), 300)]);
        let apps: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM entitlements WHERE account_id=1 AND kind='app'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(apps, 1);
    }

    #[test]
    fn unknown_functions_and_bad_app_ids_are_refused() {
        let db = db();
        let conn = db.lock();
        for h in [
            Holdings {
                features: vec![f("mining", 9)],
                apps: vec![],
            },
            Holdings {
                features: vec![],
                apps: vec!["../x".into()],
            },
            Holdings {
                features: vec![f("vpn", -1)],
                apps: vec![],
            },
        ] {
            assert!(apply(&conn, 1, &h, 0).is_err());
        }
    }
}
