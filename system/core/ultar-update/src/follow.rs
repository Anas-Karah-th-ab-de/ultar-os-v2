//! Following the person's settings, the network and the mounted drives at runtime.
//!
//! [`follow_settings`] reads the `updates.*` settings at start (until `settingsd` answers) and
//! then follows `settings.changed`, mapping them onto the policy under the administrator's
//! ceiling. [`follow_network`] takes from `net.state` whether the connection is metered (the
//! automatic run waits on a metered or unknown one). [`follow_volumes`] watches `volumes.state` and, while `updates.offline_usb` is on,
//! offers an update found on a newly plugged-in drive (through `notifyd`, when notifying is on).
//! The threads end when the bus connection ends.

use crate::bootctl::BootControl;
use crate::error::UpdateError;
use crate::notify::{usb_offer, PostNote};
use crate::policy::Policy;
use crate::runstate::RunState;
use crate::service::{lock, Core};
use crate::settings::{policy_relevant, Ceiling, UpdateSettings, KEYS};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::net::{Internet, NetState};
use ultar_bus::messages::settings::{Changed, Get};
use ultar_bus::messages::volumes::VolumesState;
use ultar_bus::{BusError, Client, TypedSubscription};

/// How long a `settings.get` call may take.
const GET_TIMEOUT: Duration = Duration::from_secs(3);
/// Pause before reading the settings again when `settingsd` has not answered yet.
const READ_PAUSE: Duration = Duration::from_secs(1);

impl<B: BootControl> Core<B> {
    /// Stores a settings-derived policy (no caller: the service itself follows the settings).
    /// Waits for a running operation to finish, then stores through the engine – a staged
    /// bundle of another channel goes, as for [`Core::set_policy`]. `derive` gets the stored
    /// policy under the engine's lock: an administrator's change in between (the rate limit,
    /// which is not on the page) is kept instead of being written over with an older copy.
    pub fn apply_policy(&self, derive: impl FnOnce(&Policy) -> Policy) -> Result<(), UpdateError> {
        let engine = lock(&self.engine);
        let stored = engine.policy();
        let policy = derive(&stored);
        let changed_channel = stored.channel != policy.channel;
        engine.set_policy(&policy)?;
        if changed_channel {
            lock(&self.snapshot).available = None;
        }
        self.refresh(&engine, None);
        Ok(())
    }
}

/// Reads every followed setting once. True when `settingsd` answered them all (a missing value
/// keeps the default); false when a call failed, so the caller tries again.
pub fn read_initial(client: &Client, settings: &mut UpdateSettings) -> bool {
    for key in KEYS {
        let call = Get {
            key: key.to_string(),
        };
        match client.call(&call, GET_TIMEOUT) {
            Ok(reply) => {
                if let Some(value) = reply.value {
                    settings.take(key, &value);
                }
            }
            Err(_) => return false,
        }
    }
    true
}

/// Follows the settings and applies them.
struct Follower<B: BootControl> {
    core: Arc<Core<B>>,
    client: Client,
    ceiling: Ceiling,
    shared: Arc<Mutex<UpdateSettings>>,
}

impl<B: BootControl> Follower<B> {
    /// Reads and applies them all; false when `settingsd` did not answer.
    fn read(&self) -> bool {
        let mut settings = UpdateSettings::default();
        let known = read_initial(&self.client, &mut settings);
        if known {
            *lock(&self.shared) = settings;
            self.apply();
            self.core.alarm.settle();
        }
        known
    }

    /// Maps the settings onto the stored policy (keeping its rate limit) under the ceiling.
    fn apply(&self) {
        let settings = lock(&self.shared).clone();
        let policy = |stored: &Policy| settings.policy(stored, &self.ceiling);
        let _ = self.core.apply_policy(policy);
    }

    fn follow(&self, changes: &TypedSubscription<Changed>, mut known: bool) {
        while !known {
            std::thread::sleep(READ_PAUSE);
            if !self.client.is_connected() {
                return;
            }
            known = self.read();
        }
        loop {
            match changes.recv() {
                Ok(change) => {
                    let taken = lock(&self.shared).take(&change.key, &change.value);
                    if taken && policy_relevant(&change.key) {
                        self.apply();
                    }
                }
                // more changes at once than the connection holds: read them all again
                Err(BusError::Lagged(_)) => {
                    self.read();
                }
                Err(_) => return,
            }
        }
    }
}

/// Reads the settings, applies them, and spawns the thread that applies every later change of a
/// policy-relevant key. The first try is over when this returns: the service may have slept
/// while the person changed a setting, and neither the first call nor the first automatic run
/// may go by the policy stored before. `settingsd` not answering yet, the thread tries again.
/// The shared settings are kept current for the notification and drive-offer paths.
pub fn follow_settings<B: BootControl + 'static>(
    core: Arc<Core<B>>,
    client: Client,
    ceiling: Ceiling,
    shared: Arc<Mutex<UpdateSettings>>,
) {
    // Subscribe before reading, so no change between the two is lost.
    let Ok(changes) = client.subscribe::<Changed>() else {
        return;
    };
    let follower = Follower {
        core,
        client,
        ceiling,
        shared,
    };
    let known = follower.read();
    let _ = std::thread::Builder::new()
        .name("update-settings".into())
        .spawn(move || follower.follow(&changes, known));
}

/// What `state` says about downloading: metered or not, or nothing (no way to the internet).
fn metered(state: &NetState) -> Option<bool> {
    matches!(state.internet, Internet::Connected | Internet::Checking).then_some(state.metered)
}

/// Spawns the thread that takes from `net.state` whether the connection is metered. What the
/// (retained) topic said before is taken over when this returns, so that the first automatic
/// run does not go by the network of the last one.
pub fn follow_network<B: BootControl + 'static>(
    core: Arc<Core<B>>,
    states: TypedSubscription<NetState>,
) {
    while let Ok(Some(state)) = states.try_recv() {
        core.connection(metered(&state));
    }
    let _ = std::thread::Builder::new()
        .name("update-network".into())
        .spawn(move || loop {
            match states.recv() {
                Ok(state) => core.connection(metered(&state)),
                Err(BusError::Lagged(_)) => {}
                Err(_) => return,
            }
        });
}

/// True when the drive at `uri` lies inside one of the allowed `roots` and holds a bundle.
/// The path is resolved (links and `..` included) before it is checked, as for offline calls.
pub fn has_bundle(uri: &str, roots: &[PathBuf]) -> bool {
    let Some(path) = uri.strip_prefix("file://") else {
        return false;
    };
    let Ok(real) = std::fs::canonicalize(path) else {
        return false;
    };
    let allowed = roots
        .iter()
        .any(|root| std::fs::canonicalize(root).is_ok_and(|root| real.starts_with(root)));
    allowed && crate::source::bundles_in(&real).is_ok_and(|found| !found.is_empty())
}

/// Spawns the thread that watches the mounted drives and offers an update found on a new one
/// while `updates.offline_usb` is on (the offer is a notification, so it also needs
/// `updates.notify`). A drive is offered once, until it is unplugged (`run_state` tells the service's
/// next run which ones that were).
pub fn follow_volumes(
    client: Client,
    roots: Vec<PathBuf>,
    settings: Arc<Mutex<UpdateSettings>>,
    poster: Arc<dyn PostNote>,
    run_state: Arc<RunState>,
) {
    let _ = std::thread::Builder::new()
        .name("update-volumes".into())
        .spawn(move || {
            let Ok(state) = client.subscribe::<VolumesState>() else {
                return;
            };
            let mut seen = run_state.get().drives;
            loop {
                let volumes = match state.recv() {
                    Ok(volumes) => volumes,
                    Err(BusError::Lagged(_)) => continue,
                    Err(_) => return,
                };
                // (an update may lie on an Ultar medium, whose partitions no shell shows)
                let all = || volumes.mounted.iter().chain(&volumes.boot);
                seen.retain(|id| all().any(|m| &m.id == id));
                let (offline, notify) = {
                    let s = lock(&settings);
                    (s.offline_usb, s.notify)
                };
                if !offline {
                    run_state.change(|k| k.drives.clone_from(&seen));
                    continue;
                }
                for drive in all() {
                    if seen.contains(&drive.id) {
                        continue;
                    }
                    seen.push(drive.id.clone());
                    if notify && has_bundle(&drive.uri, &roots) {
                        poster.post(&usb_offer(&drive.label));
                    }
                }
                run_state.change(|k| k.drives.clone_from(&seen));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_drive_offers_only_inside_the_roots_and_with_a_bundle() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("media");
        let stick = root.join("STICK");
        std::fs::create_dir_all(&stick).unwrap();
        let outside = dir.path().join("elsewhere");
        std::fs::create_dir_all(&outside).unwrap();
        let uri = |p: &Path| format!("file://{}", p.display());
        let roots = std::slice::from_ref(&root);
        // No bundle yet.
        assert!(!has_bundle(&uri(&stick), roots));
        std::fs::write(stick.join("update.uup"), b"UUP1").unwrap();
        assert!(has_bundle(&uri(&stick), roots));
        // Outside the allowed root: refused even with a bundle.
        std::fs::write(outside.join("update.uup"), b"UUP1").unwrap();
        assert!(!has_bundle(&uri(&outside), roots));
        // A non-file URI and a missing path are refused.
        assert!(!has_bundle("https://example/x.uup", roots));
        assert!(!has_bundle(&uri(&root.join("gone")), roots));
    }
}
