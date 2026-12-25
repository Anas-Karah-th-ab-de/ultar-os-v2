//! The launcher's part of "not enough space" and of an installation's progress
//! (`launcher.free_items`, `launcher.free`, topic `launcher.progress`).
//!
//! The launcher lists what it can free itself – leftovers of installations, never data –
//! as a kind and an app id each. The person decides per kind, so the surface shows one
//! line per kind with the sum of its items; "free" asks the launcher again and names
//! exactly the items of the chosen kinds.

use crate::state::FreeEntry;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{
    CacheItem, FreeItem, FreeKind, FreeRef, Install, InstallCancel, InstallReply, Progress,
};
use ultar_bus::{BusError, Client};

/// How often the wait for the launcher's answer looks whether it came.
const LOOK: Duration = Duration::from_millis(100);

/// The id of a kind's line (`store.free.item.<id>` names it).
pub const fn entry_id(kind: FreeKind) -> &'static str {
    match kind {
        FreeKind::Staging => "staging",
        FreeKind::OldVersion => "old-updates",
    }
}

/// One line per kind the launcher listed, with the bytes of its items – `None` when the
/// launcher measured none of them (the surface then shows the dash, never a guess).
pub fn entries(items: &[FreeItem]) -> Vec<FreeEntry> {
    FreeKind::ALL
        .into_iter()
        .filter(|kind| items.iter().any(|item| item.kind == *kind))
        .map(|kind| {
            let known = items.iter().filter(|item| item.kind == kind);
            let sizes: Vec<u64> = known.filter_map(|item| item.bytes).collect();
            let size =
                (!sizes.is_empty()).then(|| sizes.iter().fold(0u64, |a, b| a.saturating_add(*b)));
            FreeEntry {
                id: entry_id(kind).to_string(),
                size,
                selected: true,
            }
        })
        .collect()
}

/// The id of the line of the apps' cache folders (`store.free.item.temp`: "Temporary files").
pub const CACHES_ID: &str = "temp";

/// The line of the apps' cache folders, with the sum of the measured ones; none without one.
pub fn caches(items: &[CacheItem]) -> Option<FreeEntry> {
    let sizes: Vec<u64> = items.iter().filter_map(|item| item.bytes).collect();
    let sum = || sizes.iter().fold(0u64, |a, b| a.saturating_add(*b));
    (!items.is_empty()).then(|| FreeEntry {
        id: CACHES_ID.to_string(),
        size: (!sizes.is_empty()).then(sum),
        selected: true,
    })
}

/// The launcher's items of the kinds whose lines (`ids`) the person chose.
pub fn chosen(items: Vec<FreeItem>, ids: &[String]) -> Vec<FreeRef> {
    items
        .into_iter()
        .filter(|item| ids.iter().any(|id| id == entry_id(item.kind)))
        .map(|item| FreeRef {
            kind: item.kind,
            app: item.app,
        })
        .collect()
}

/// What the blocked installation needs: the app's size by the signed catalogue and what
/// the launcher keeps free beyond it. Without the catalogue's figure there is no number.
pub fn required(needs: Option<u64>, reserve: u64) -> Option<u64> {
    needs.map(|bytes| bytes.saturating_add(reserve))
}

/// How long the Store waits for `launcher.install`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallLimits {
    /// Longest time without the answer and without a step of this package: a launcher
    /// that gives no sign of life for this long counts as unreachable.
    pub quiet: Duration,
    /// Longest time altogether, however many steps come.
    pub total: Duration,
}

impl Default for InstallLimits {
    fn default() -> Self {
        Self {
            // the launcher may first ask an administrator (a new app, an update with new
            // rights): the system dialog answers within `sysdialog::CALL_TIMEOUT_MS`
            quiet: Duration::from_millis(ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS)
                + Duration::from_secs(10),
            total: Duration::from_secs(30 * 60),
        }
    }
}

/// Longest wait for the launcher to take a cancel.
const CANCEL_TIME: Duration = Duration::from_secs(5);

/// Tells the launcher that the person cancelled the installation of `package`.
fn tell_cancel(bus: &Client, package: &str) {
    let call = InstallCancel {
        package: package.to_owned(),
    };
    let _ = bus.call(&call, CANCEL_TIME);
}

/// `launcher.install` for `package`, telling `on` the launcher's share of the work (0–1)
/// while it checks and unpacks. Answers the launcher's [`InstallReply`] (the app id and the
/// permissions the package declares).
///
/// The wait follows the work instead of a fixed time: every step of this package on
/// `launcher.progress` is a sign of life and starts [`InstallLimits::quiet`] again, so a
/// large package may take as long as it reports – up to [`InstallLimits::total`]. Without
/// the answer and without a step for `quiet` the Store gives up (`BusError::Timeout`).
/// Steps of other packages do not count. A Store that may not follow the topic waits
/// `quiet` for the answer, as it did before the topic existed.
///
/// The call itself waits on a thread of its own (the bus client knows one fixed time per
/// call), which ends with the answer or after `total` at the latest; the caller – the
/// Store's worker, never its window – is free as soon as the wait ends.
///
/// When `cancel` is set while the launcher works, the launcher is told once
/// (`launcher.install_cancel`); its answer – cancelled, or installed because it was too
/// late – is waited for as before.
pub fn install_followed(
    bus: &Client,
    package: &str,
    limits: InstallLimits,
    cancel: &std::sync::atomic::AtomicBool,
    on: &mut dyn FnMut(f32),
) -> Result<InstallReply, BusError> {
    let call = Install {
        package: package.to_owned(),
    };
    // follow before asking, so no step is missed
    let Ok(steps) = bus.subscribe::<Progress>() else {
        return bus.call(&call, limits.quiet);
    };
    let (answer_tx, answer) = mpsc::channel();
    let caller = bus.clone();
    std::thread::Builder::new()
        .name("store-install".into())
        .spawn(move || {
            let _ = answer_tx.send(caller.call(&call, limits.total));
        })
        .map_err(BusError::Io)?;
    let started = Instant::now();
    let mut last_sign = started;
    // the steps that arrived, as percent for `on`; true when one was of this package
    let take_steps = |on: &mut dyn FnMut(f32)| {
        let mut alive = false;
        while let Ok(Some(step)) = steps.try_recv() {
            if step.package == package {
                alive = true;
                on(f32::from(step.percent.min(100)) / 100.0);
            }
        }
        alive
    };
    let mut told = false;
    loop {
        if !told && cancel.load(std::sync::atomic::Ordering::Relaxed) {
            told = true;
            tell_cancel(bus, package);
        }
        match answer.recv_timeout(LOOK) {
            Ok(result) => {
                // steps published before the answer arrived before it
                take_steps(on);
                return result;
            }
            Err(RecvTimeoutError::Disconnected) => return Err(BusError::Closed),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if take_steps(on) {
            last_sign = Instant::now();
        }
        if last_sign.elapsed() >= limits.quiet || started.elapsed() >= limits.total {
            return Err(BusError::Timeout);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: FreeKind, app: &str, bytes: Option<u64>) -> FreeItem {
        FreeItem {
            kind,
            app: app.into(),
            bytes,
        }
    }

    #[test]
    fn the_launchers_items_become_one_line_per_kind() {
        let items = [
            item(FreeKind::OldVersion, "camera", Some(300)),
            item(FreeKind::Staging, "acme.game", None),
            item(FreeKind::OldVersion, "acme.game", Some(200)),
            item(FreeKind::OldVersion, "files", None),
        ];
        let lines = entries(&items);
        let shown: Vec<(&str, Option<u64>, bool)> = lines
            .iter()
            .map(|l| (l.id.as_str(), l.size, l.selected))
            .collect();
        // what was measured is summed; a kind without any number shows none
        assert_eq!(
            shown,
            [("staging", None, true), ("old-updates", Some(500), true)]
        );
        assert!(entries(&[]).is_empty());
    }

    #[test]
    fn only_the_items_of_the_chosen_kinds_are_named() {
        let items = vec![
            item(FreeKind::OldVersion, "camera", Some(300)),
            item(FreeKind::Staging, "acme.game", None),
        ];
        let named = chosen(items.clone(), &["old-updates".to_string()]);
        assert_eq!(named.len(), 1);
        assert_eq!(
            (named[0].kind, named[0].app.as_str()),
            (FreeKind::OldVersion, "camera")
        );
        assert!(chosen(items.clone(), &[]).is_empty());
        // a line the launcher does not know (the board's placeholders) names nothing
        assert!(chosen(items, &["trash".to_string(), "temp".to_string()]).is_empty());
    }

    #[test]
    fn the_need_is_the_catalogues_size_and_the_launchers_reserve() {
        assert_eq!(required(Some(100), 64), Some(164));
        assert_eq!(required(None, 64), None);
        assert_eq!(required(Some(u64::MAX), 1), Some(u64::MAX));
    }
}
