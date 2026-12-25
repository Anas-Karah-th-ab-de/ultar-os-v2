//! What the app learns from the others: the person's settings (`settings.get`,
//! `settings.changed`) and what the drives are (`volumes.state`).

use crate::plan::{Plan, KEYS};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use ultar_bus::messages::launcher::{Role, Start};
use ultar_bus::messages::settings::{Changed, Get};
use ultar_bus::messages::volumes::{Mounted, VolumesState};
use ultar_bus::Client;
use ultar_i18n::units::drive_name;
use ultar_i18n::Translator;

/// How long the settings service may take for an answer.
const PATIENCE: Duration = Duration::from_secs(3);
/// Pause before it is asked again.
const PAUSE: Duration = Duration::from_secs(1);
/// The page of the settings that says when files are backed up.
const SETTINGS: &str = "settings://backup";

/// What a drive is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named {
    kind: &'static str,
    label: String,
    bytes: u64,
    /// It can be pulled out: no disk of the computer, nor the drive the system runs from.
    pub loose: bool,
    /// Files can be written to it.
    pub writable: bool,
}

/// What is known: kept current by the threads of [`Outside::follow`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// The settings.
    pub plan: Plan,
    /// Whether the settings service answered; before that nothing is backed up by itself.
    pub settled: bool,
    /// The person's drives by their folder. The partitions a computer starts from are not
    /// among them.
    pub drives: BTreeMap<String, Named>,
}

/// The ways out; clones know the same.
#[derive(Clone, Default)]
pub struct Outside {
    known: Arc<Mutex<Known>>,
    bus: Option<Client>,
}

/// The folder a drive's address (`file:///…/<folder>`) names, percent signs undone.
fn folder(uri: &str) -> String {
    let last = uri.trim_end_matches('/').rsplit('/').next().unwrap_or(uri);
    let mut out = Vec::with_capacity(last.len());
    let mut rest = last.as_bytes();
    while let [first, more @ ..] = rest {
        let hex = more.get(..2).filter(|_| *first == b'%');
        let hex = hex.and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(hex.unwrap_or(*first));
        rest = &more[if hex.is_some() { 2 } else { 0 }..];
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn named(drive: Mounted) -> (String, Named) {
    let is = Named {
        kind: drive.kind.word(),
        label: drive.label,
        bytes: drive.size_bytes,
        loose: drive.kind.removable() && !drive.internal,
        writable: !drive.read_only,
    };
    (folder(&drive.uri), is)
}

impl Outside {
    /// What is known without a bus, for tests and a program started by hand.
    pub fn with(known: Known) -> Outside {
        Outside {
            known: Arc::new(Mutex::new(known)),
            bus: None,
        }
    }

    /// Follows the settings and the drives on `bus`; `tick` hears of every change.
    pub fn follow(bus: Client, tick: Option<Sender<()>>) -> Outside {
        let known = Outside {
            known: Arc::default(),
            bus: Some(bus.clone()),
        };
        let (a, b) = (known.clone(), known.clone());
        let (client, tell) = (bus.clone(), tick.clone());
        spawn("backup-settings", move || a.settings(&client, tell));
        spawn("backup-drives", move || b.drives(&bus, tick));
        known
    }

    fn lock(&self) -> MutexGuard<'_, Known> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is known now.
    pub fn known(&self) -> Known {
        self.lock().clone()
    }

    fn settings(&self, bus: &Client, tick: Option<Sender<()>>) {
        // Subscribe before reading, so no change between the two is lost.
        let Ok(changes) = bus.subscribe::<Changed>() else {
            return;
        };
        while bus.is_connected() && !self.read(bus) {
            std::thread::sleep(PAUSE);
        }
        tell(&tick);
        while let Ok(change) = changes.recv() {
            if self.lock().plan.take(&change.key, &change.value) {
                tell(&tick);
            }
        }
    }

    fn read(&self, bus: &Client) -> bool {
        let mut plan = Plan::default();
        for key in KEYS {
            let get = Get {
                key: key.to_owned(),
            };
            match bus.call(&get, PATIENCE) {
                Ok(reply) => {
                    if let Some(value) = &reply.value {
                        plan.take(key, value);
                    }
                }
                Err(_) => return false,
            }
        }
        let mut known = self.lock();
        (known.plan, known.settled) = (plan, true);
        true
    }

    fn drives(&self, bus: &Client, tick: Option<Sender<()>>) {
        let Ok(states) = bus.subscribe::<VolumesState>() else {
            return;
        };
        while let Ok(state) = states.recv() {
            self.drives_are(state);
            tell(&tick);
        }
    }

    /// Takes what the drive service tells.
    pub fn drives_are(&self, state: VolumesState) {
        self.lock().drives_are(state);
    }

    /// Opens the settings at the page of the backup; with the `token` of the person's press the
    /// window comes to the front.
    pub fn open_settings(&self, token: Option<u64>) {
        let Some(bus) = &self.bus else { return };
        let start = Start {
            app: "settings".to_owned(),
            role: Role::Ui,
            activation_token: token,
            uri: Some(SETTINGS.to_owned()),
            new_window: false,
        };
        let _ = bus.call(&start, PATIENCE);
    }
}

impl Known {
    /// Takes what the drive service tells.
    pub fn drives_are(&mut self, state: VolumesState) {
        self.drives = state.mounted.into_iter().map(named).collect();
    }

    /// What is known of the drive in the folder `root`.
    pub fn drive(&self, root: &Path) -> Option<&Named> {
        self.drives.get(root.file_name()?.to_str()?)
    }

    /// What the drive in the folder `root` is called. Its folder has the kernel's name, which says
    /// nothing: a drive nobody told of is just a drive.
    pub fn called(&self, root: &Path, tr: &Translator) -> String {
        match self.drive(root) {
            Some(d) => drive_name(d.kind, &d.label, d.bytes, tr),
            None => drive_name("", "", 0, tr),
        }
    }
}

fn tell(tick: &Option<Sender<()>>) {
    if let Some(tick) = tick {
        let _ = tick.send(());
    }
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).spawn(work);
}

/// Waits up to `wait` for a change; the ones that came with it are taken too. `false`: nobody
/// tells of changes any more.
pub fn changed(ticks: &Receiver<()>, wait: Duration) -> bool {
    use std::sync::mpsc::RecvTimeoutError;
    let there = !matches!(
        ticks.recv_timeout(wait),
        Err(RecvTimeoutError::Disconnected)
    );
    while ticks.try_recv().is_ok() {}
    there
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::volumes::DriveKind;
    use ultar_i18n::Lang;

    #[test]
    fn a_drive_is_called_as_everywhere() {
        assert_eq!(folder("file:///run/m/Meine%20Platte/"), "Meine Platte");
        assert_eq!(folder("file:///run/m/100%"), "100%");
        let drive = |uri: &str, label: &str| Mounted {
            uri: uri.into(),
            label: label.into(),
            kind: DriveKind::Usb,
            size_bytes: 32 << 30,
            ..Mounted::default()
        };
        let mut known = Known::default();
        known.drives_are(VolumesState {
            mounted: vec![
                drive("file:///m/sdb1", ""),
                drive("file:///m/FOTOS", "FOTOS"),
            ],
            ..VolumesState::default()
        });
        let tr = crate::i18n::translator(Lang::En);
        let called = |folder: &str| known.called(Path::new(folder), &tr);
        assert_eq!(called("/areas/removable/sdb1"), "USB drive 32.0 GB");
        assert_eq!(called("/areas/removable/FOTOS"), "FOTOS");
        assert_eq!(called("/areas/removable/nvme0n1-2048"), "Disk");
    }
}
