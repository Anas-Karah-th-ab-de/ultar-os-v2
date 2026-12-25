//! Triggers: what wakes a service that is not running, and when it may sleep again.
//!
//! ```toml
//! manual = true
//! wake = ["call:ocr"]     # a call of the bus service `ocr` starts this service
//! idle_stop = 120         # after 120 s in which nobody needed it, it stops by itself
//! ```
//!
//! Four kinds of trigger:
//!
//! * `call:<bus service>` – the broker keeps a permitted call to a service nobody offers and
//!   asks the service manager (`init.wake`); the service manager starts the one service whose
//!   file names that call.
//! * `topic:<bus topic>` – something was published on that topic (the broker asks the same
//!   way, at most once in 30 s per topic). The woken service gets the value when the topic is
//!   a retained one; an event of a topic that is not retained is gone before it listens.
//! * `path:<absolute path>` – the path appears (a device is plugged in; looked at every 2 s).
//!   A path that is there when the system starts counts as appearing. With `*` at its end
//!   (`path:/media/*`, `path:/dev/ultar/hci*`) every entry of the folder that begins so counts,
//!   each one by itself: a second drive wakes the service again.
//! * `timer:<n>s|m|h` – every so often, counted from the start of the system and then from
//!   each time the timer fired (10 s to 7 days).
//!
//! An entry of any other kind is refused – a file must not claim a trigger that would
//! silently never fire.
//!
//! A service that sleeps is not kept alive (`restart` is not `always`): only then can "quiet
//! ends it" and "a call starts it" both be true. With `manual = true` it sleeps from the
//! start; without, it starts with the system (to publish its state once) and sleeps after
//! its first quiet.

use crate::spec::{Restart, SpecError};

/// Most triggers of one service.
pub const MAX_TRIGGERS: usize = 8;
/// Shortest and longest `idle_stop` (seconds).
pub const IDLE_RANGE: std::ops::RangeInclusive<u32> = 5..=86_400;

/// One trigger of a service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trigger {
    /// A call of this bus service.
    Call(String),
    /// Something is published on this bus topic.
    Topic(String),
    /// This path appears.
    Path(std::path::PathBuf),
    /// Every so often.
    Timer(std::time::Duration),
}

/// Most entries of a folder that a `path:` trigger with `*` looks at.
const MAX_ENTRIES: usize = 256;

/// The paths a `path:` trigger names that are there now: itself, or with `*` at its end the
/// entries of its folder that begin so.
pub fn there(path: &std::path::Path) -> Vec<std::path::PathBuf> {
    let name = path.file_name().and_then(|name| name.to_str());
    let Some(begin) = name.and_then(|name| name.strip_suffix('*')) else {
        return path
            .exists()
            .then(|| path.to_path_buf())
            .into_iter()
            .collect();
    };
    let folder = path
        .parent()
        .and_then(|folder| std::fs::read_dir(folder).ok());
    let begins = |entry: &std::fs::DirEntry| {
        let name = entry.file_name();
        name.to_str().is_some_and(|name| name.starts_with(begin))
    };
    let entries = folder.into_iter().flatten().take(MAX_ENTRIES);
    (entries.flatten().filter(begins).map(|entry| entry.path())).collect()
}

/// Shortest and longest `timer:` (seconds).
pub const TIMER_RANGE: std::ops::RangeInclusive<u64> = 10..=7 * 86_400;

/// `30s`, `15m`, `6h` as a duration inside [`TIMER_RANGE`].
fn interval(text: &str) -> Option<std::time::Duration> {
    let (number, unit) = text.split_at(text.len().checked_sub(1)?);
    let factor = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        _ => return None,
    };
    let seconds = number.parse::<u64>().ok()?.checked_mul(factor)?;
    (number.bytes().all(|b| b.is_ascii_digit()) && TIMER_RANGE.contains(&seconds))
        .then(|| std::time::Duration::from_secs(seconds))
}

/// An absolute path without `.`/`..` parts, at most 255 bytes; `*` only as its last character.
fn plain_path(text: &str) -> Option<std::path::PathBuf> {
    use std::path::Component;
    let path = std::path::Path::new(text);
    let plain = text.len() <= 255
        && text.len() > 1
        && path.is_absolute()
        && !text.strip_suffix('*').unwrap_or(text).contains('*')
        && (path.components().skip(1)).all(|c| matches!(c, Component::Normal(_)));
    plain.then(|| path.to_path_buf())
}

fn bus_name(name: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    };
    name.len() <= 64 && name.split('.').all(part) && name != ultar_bus::messages::init::SERVICE
}

/// Checks `wake` and `idle_stop` of a service file.
pub fn check(
    wake: &[String],
    idle_stop: Option<u32>,
    manual: bool,
    restart: Restart,
) -> Result<Vec<Trigger>, SpecError> {
    if wake.is_empty() && idle_stop.is_none() {
        return Ok(Vec::new());
    }
    // `manual` or not: a service that publishes its state at start may start with the system
    // and then sleep; one that is kept alive can never sleep
    let _ = manual;
    let sleeps = !matches!(restart, Restart::Always | Restart::Essential);
    if !sleeps || wake.len() > MAX_TRIGGERS {
        return Err(SpecError::Bound("wake"));
    }
    if idle_stop.is_some_and(|s| !IDLE_RANGE.contains(&s)) {
        return Err(SpecError::Bound("idle_stop"));
    }
    wake.iter()
        .map(|entry| match entry.split_once(':') {
            Some(("call", name)) if bus_name(name) => Ok(Trigger::Call(name.to_owned())),
            Some(("topic", name)) if bus_name(name) => Ok(Trigger::Topic(name.to_owned())),
            Some(("path", path)) => {
                (plain_path(path).map(Trigger::Path)).ok_or(SpecError::Bound("wake"))
            }
            Some(("timer", every)) => {
                (interval(every).map(Trigger::Timer)).ok_or(SpecError::Bound("wake"))
            }
            _ => Err(SpecError::Bound("wake")),
        })
        .collect()
}
