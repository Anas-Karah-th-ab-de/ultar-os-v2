//! Triggers: what wakes a service that is not running, and when it may sleep again.
//!
//! ```toml
//! manual = true
//! wake = ["call:ocr"]     # a call of the bus service `ocr` starts this service
//! idle_stop = 120         # after 120 s in which nobody needed it, it stops by itself
//! ```
//!
//! One kind of trigger exists today: `call:<bus service>`. The broker keeps a permitted
//! call to a service nobody offers and asks the service manager (`init.wake`); the service
//! manager starts the one service whose file names that call. The kinds `topic:`, `path:`
//! and `timer:` are reserved for the same mechanism and refused until they exist – a file
//! must not claim a trigger that would silently never fire.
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
            _ => Err(SpecError::Bound("wake")),
        })
        .collect()
}
