//! The `ultraos-server admin …` command line: parses arguments and calls [`crate::admin`].
//!
//! It works directly on the database file and the file store, so it runs on the server host
//! only; there is no administrative HTTP interface. Results and errors are message keys that
//! [`crate::msg`] renders in Arabic, English or German.

use crate::admin::{self, AdminError, AppPublication, ReleasePublication};
use crate::backup::{self, BackupError};
use crate::db::Db;
use crate::entitlements::EntitlementKind;
use crate::files::FileStore;
use crate::status::{self, Report};
use serde::de::DeserializeOwned;
use std::fmt;
use std::net::SocketAddr;
use std::path::Path;

/// A successful command: message key, its arguments and extra plain lines (lists).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Message key (see [`crate::msg::MESSAGES`]).
    pub key: &'static str,
    /// Arguments of the message.
    pub args: Vec<String>,
    /// Additional untranslated lines (identifiers), printed after the message.
    pub lines: Vec<String>,
    /// What needs attention: further message keys; the command then ends with 1.
    pub attention: Vec<&'static str>,
}

impl Outcome {
    fn new(key: &'static str, args: &[&str]) -> Self {
        Self {
            key,
            args: args.iter().map(|a| (*a).to_string()).collect(),
            lines: Vec::new(),
            attention: Vec::new(),
        }
    }
}

/// A failed command.
#[derive(Debug)]
pub enum CliError {
    /// Wrong command or arguments.
    Usage,
    /// The administrative operation failed.
    Admin(AdminError),
    /// A backup was not made, not accepted or not put back.
    Backup(BackupError),
    /// The backup was made, but files the database names are missing in the store.
    Incomplete(Vec<String>),
    /// The running server does not answer.
    Silent(std::io::Error),
    /// The description file could not be read.
    ReadMeta(std::io::Error),
    /// The description file is not valid JSON of the expected shape.
    ParseMeta(serde_json::Error),
}

impl CliError {
    /// Message key for the output.
    pub fn message_key(&self) -> &'static str {
        match self {
            CliError::Usage => "admin.usage",
            CliError::Admin(e) => e.message_key(),
            CliError::Backup(e) => e.message_key(),
            CliError::Incomplete(_) => "backup.error.incomplete",
            CliError::Silent(_) => "status.error.silent",
            CliError::ReadMeta(_) => "cli.error.read_meta",
            CliError::ParseMeta(_) => "cli.error.parse_meta",
        }
    }

    /// Untranslated technical detail (argument `{0}` of the message).
    pub fn detail(&self) -> String {
        match self {
            CliError::Usage => String::new(),
            CliError::Admin(e) => e.detail(),
            CliError::Backup(e) => e.detail(),
            CliError::Incomplete(missing) => missing.join(" "),
            CliError::Silent(e) => e.to_string(),
            CliError::ReadMeta(e) => e.to_string(),
            CliError::ParseMeta(e) => e.to_string(),
        }
    }

    /// Process exit code: 2 for usage errors, 1 otherwise.
    pub fn exit_code(&self) -> i32 {
        match self {
            CliError::Usage => 2,
            _ => 1,
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.message_key(), self.detail())
    }
}

impl std::error::Error for CliError {}

impl From<AdminError> for CliError {
    fn from(e: AdminError) -> Self {
        CliError::Admin(e)
    }
}

impl From<BackupError> for CliError {
    fn from(e: BackupError) -> Self {
        CliError::Backup(e)
    }
}

fn read_meta<T: DeserializeOwned>(path: &str) -> Result<T, CliError> {
    let text = std::fs::read_to_string(path).map_err(CliError::ReadMeta)?;
    serde_json::from_str(&text).map_err(CliError::ParseMeta)
}

fn switch(word: &str, on: &str, off: &str) -> Result<bool, CliError> {
    if word == on {
        Ok(true)
    } else if word == off {
        Ok(false)
    } else {
        Err(CliError::Usage)
    }
}

fn entitlement(
    db: &Db,
    grant: bool,
    user: &str,
    kind: &str,
    item: &str,
) -> Result<Outcome, CliError> {
    let kind = EntitlementKind::parse(kind).ok_or(CliError::Usage)?;
    let changed = if grant {
        admin::grant(db, user, kind, item)?
    } else {
        admin::revoke(db, user, kind, item)?
    };
    let key = match (grant, changed) {
        (true, true) => "admin.granted",
        (true, false) => "admin.already_granted",
        (false, true) => "admin.revoked",
        (false, false) => "admin.not_granted",
    };
    Ok(Outcome::new(key, &[user, kind.as_str(), item]))
}

fn list(db: &Db, user: &str) -> Result<Outcome, CliError> {
    let all = admin::entitlements_of(db, user)?;
    if all.is_empty() {
        return Ok(Outcome::new("admin.entitlements.none", &[user]));
    }
    let mut out = Outcome::new("admin.entitlements.header", &[user]);
    out.lines = all
        .iter()
        .map(|(kind, item)| format!("{} {item}", kind.as_str()))
        .collect();
    Ok(out)
}

fn publish_app(db: &Db, files: &FileStore, meta: &str, file: &str) -> Result<Outcome, CliError> {
    let p: AppPublication = read_meta(meta)?;
    let stored = admin::publish_app(db, files, &p, Path::new(file))?;
    let size = stored.size.to_string();
    Ok(Outcome::new(
        "admin.published.app",
        &[&p.id, &p.version, &size, &stored.sha256],
    ))
}

fn publish_release(
    db: &Db,
    files: &FileStore,
    meta: &str,
    file: &str,
) -> Result<Outcome, CliError> {
    let p: ReleasePublication = read_meta(meta)?;
    let (id, stored) = admin::publish_release(db, files, &p, Path::new(file))?;
    let (id, size) = (id.to_string(), stored.size.to_string());
    Ok(Outcome::new(
        "admin.published.release",
        &[&id, &size, &stored.sha256],
    ))
}

fn portal_status(db: &Db) -> Result<Outcome, CliError> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    let s = admin::portal_status(db, now)?;
    let n = [
        s.accounts,
        s.linked,
        s.unlinked,
        s.unlinked_in_use,
        s.helper,
        s.open_commands,
    ]
    .map(|v| v.to_string());
    let args: Vec<&str> = n.iter().map(String::as_str).collect();
    let mut out = Outcome::new("admin.portal_status", &args);
    // the same numbers for scripts (tools/release/vps/konto-portal.sh)
    let names = [
        "accounts",
        "linked",
        "unlinked",
        "unlinked_in_use",
        "helper",
        "open_commands",
    ];
    out.lines = names
        .iter()
        .zip(&n)
        .map(|(name, v)| format!("{name}={v}"))
        .collect();
    Ok(out)
}

/// The numbers of a running server, for a person and for scripts (`name=value`).
fn describe(report: &Report) -> Outcome {
    let key = match report.problems.as_slice() {
        [] => "status.fine",
        _ => "status.attention",
    };
    let (total, lately) = (&report.total, &report.lately);
    let mut numbers = vec![
        ("uptime", report.uptime),
        ("answers", total.answers),
        ("failed", total.failed),
        ("limited", total.limited),
        ("timeouts", total.timeouts),
        ("bytes", total.bytes),
        ("answers_5min", lately.answers),
        ("failed_5min", lately.failed),
        ("limited_5min", lately.limited),
        ("connections", report.connections.0 as u64),
        ("connections_most", report.connections.1 as u64),
        ("transfers", report.transfers as u64),
        ("sockets", report.sockets as u64),
    ];
    if let Some(disk) = report.disk {
        numbers.extend([("disk_free", disk.free), ("disk_total", disk.total)]);
    }
    let mut out = Outcome::new(key, &[]);
    out.lines = vec![format!("version={}", report.version)];
    let line = |(name, value): (&str, u64)| format!("{name}={value}");
    out.lines.extend(numbers.into_iter().map(line));
    out.attention = report.problems.iter().map(|p| p.message_key()).collect();
    out
}

/// `status`: asks the server that runs on this machine (its listener is at `addr`). `None`:
/// another command.
pub fn run_status(args: &[String], addr: SocketAddr) -> Option<Result<Outcome, CliError>> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if words != ["status"] {
        return None;
    }
    let report = status::ask(addr).map_err(CliError::Silent);
    Some(report.map(|r| describe(&r)))
}

/// The commands that work on the database **file**, before it is opened (opening migrates it, or
/// makes an empty one): `backup`, `backup-check`, `restore`. `None`: another command.
pub fn run_offline(
    args: &[String],
    database: &Path,
    files: &FileStore,
) -> Option<Result<Outcome, CliError>> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let (key, done) = match words.as_slice() {
        ["backup", dir, before @ ..] if before.len() <= 1 => {
            let before = before.first().map(Path::new);
            let made = backup::create(database, files, Path::new(dir), before);
            ("backup.made", made)
        }
        ["backup-check", dir] => ("backup.whole", backup::check(Path::new(dir))),
        ["restore", dir] => (
            "backup.restored",
            backup::restore(Path::new(dir), database, files),
        ),
        _ => return None,
    };
    Some(match done {
        Ok(s) if key == "backup.made" && !s.missing.is_empty() => {
            Err(CliError::Incomplete(s.missing))
        }
        Ok(s) => Ok(Outcome::new(
            key,
            &[&s.accounts.to_string(), &s.files.to_string()],
        )),
        Err(e) => Err(e.into()),
    })
}

/// Runs one admin command. `args` are the words after `admin`.
pub fn run(args: &[String], db: &Db, files: &FileStore) -> Result<Outcome, CliError> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["grant", user, kind, item] => entitlement(db, true, user, kind, item),
        ["revoke", user, kind, item] => entitlement(db, false, user, kind, item),
        ["entitlements", user] => list(db, user),
        ["channel", name, mode] => {
            let gated = switch(mode, "gated", "open")?;
            admin::set_channel(db, name, gated)?;
            Ok(Outcome::new(
                if gated {
                    "admin.channel.gated"
                } else {
                    "admin.channel.open"
                },
                &[name],
            ))
        }
        ["publisher", name, mode] => {
            let verified = switch(mode, "verified", "unverified")?;
            admin::set_publisher(db, name, verified)?;
            let key = if verified {
                "admin.publisher.verified"
            } else {
                "admin.publisher.unverified"
            };
            Ok(Outcome::new(key, &[name]))
        }
        ["premium", app, mode] => {
            let premium = switch(mode, "on", "off")?;
            admin::set_premium(db, app, premium)?;
            Ok(Outcome::new(
                if premium {
                    "admin.premium.on"
                } else {
                    "admin.premium.off"
                },
                &[app],
            ))
        }
        ["publish-app", meta, file] => publish_app(db, files, meta, file),
        ["publish-release", meta, file] => publish_release(db, files, meta, file),
        ["portal-status"] => portal_status(db),
        ["sessions-end", user] => match crate::sessions::end_by_name(db, user) {
            Ok(true) => Ok(Outcome::new("admin.sessions_ended", &[user])),
            Ok(false) => Err(AdminError::UnknownAccount.into()),
            Err(e) => Err(AdminError::Db(e).into()),
        },
        _ => Err(CliError::Usage),
    }
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
