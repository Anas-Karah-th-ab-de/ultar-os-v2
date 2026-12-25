//! What takes a while, on a thread of its own: making, opening, filling, checking a backup and
//! bringing files back. The window asks for the end ([`Job::take`]) and may ask it to stop; the
//! background program runs [`back_up`] itself.

use crate::drive::Meter;
use crate::others::{others, Other};
use crate::places::Places;
use crate::plan::Plan;
use crate::secret::Secret;
use crate::store::{Kept, Last, Store};
use crate::vault::{whose, Done, Fault, Vault, Version, FOLDER};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

/// What is to be done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// Make a backup on this drive, called so, and fill it.
    Create {
        /// The drive's folder.
        drive: PathBuf,
        /// What the drive is called.
        called: String,
        /// The passphrase.
        passphrase: Secret,
    },
    /// Open the backup in this folder with its passphrase and keep it as this device's.
    Unlock {
        /// The backup's folder.
        dir: PathBuf,
        /// What the drive is called.
        called: String,
        /// The passphrase.
        passphrase: Secret,
    },
    /// Add a version.
    Run,
    /// List the versions.
    List,
    /// Bring a folder of a version back.
    Restore {
        /// The version.
        version: String,
        /// Its folder.
        folder: PathBuf,
        /// What its new folder in the documents is called.
        to: String,
    },
    /// Read everything and compare.
    Check,
    /// Remove these versions of another device ([`Other::ids`]).
    Forget(Vec<String>),
}

/// What came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A version was added.
    Backed(Done),
    /// The backup is open; its versions.
    Versions(Vec<Version>),
    /// The files are in this folder.
    Back(PathBuf),
    /// Nothing is damaged.
    Whole,
    /// So many versions were removed.
    Gone(usize),
}

/// Seconds since 1970.
pub fn now() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// A name for a new backup or for this device: random, it tells nothing.
fn new_name() -> Result<String, Fault> {
    let mut bytes = [0u8; 4];
    getrandom::getrandom(&mut bytes).map_err(|_| Fault::Files)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Adds a version to the device's backup and remembers how it went.
pub fn back_up(
    store: &Store,
    places: &Places,
    plan: &Plan,
    meter: Arc<Meter>,
) -> Result<Done, Fault> {
    let _turn = store.turn()?;
    let kept = store.read();
    let run = || -> Result<_, Fault> {
        let (dir, _) = places.backup(&kept.name).ok_or(Fault::Drive)?;
        let folders = places.folders(&kept.skipped);
        let vault = || Vault::open(&dir, kept.key.show(), meter.clone());
        let done = vault()?.of(&kept.device, &plan.called);
        let done = done.run(&folders, plan.keep)?;
        // the new version is there: what fails from here on waits for the next run
        let tidied = vault().and_then(|vault| tidy(&vault, &kept));
        Ok((done, tidied.ok()))
    };
    let done = run();
    let noted = store.change(|k| match &done {
        Ok((done, tidied)) => {
            k.last = Some(Last {
                time: now(),
                files: done.version.files,
                added: done.added,
                unread: done.unread,
            });
            k.failed = None;
            if let Some(others) = tidied {
                (k.others, k.uncleared) = (others.clone(), false);
            }
        }
        // (ended by the person, or no drive: nothing went wrong with the backup)
        Err(Fault::Stopped | Fault::Drive) => {}
        Err(fault) => k.failed = Some(fault.key().to_owned()),
    });
    noted.map_err(|_| Fault::Files)?;
    done.map(|(done, _)| done)
}

/// Clears away what a removal left behind, and looks what other devices have in the backup.
fn tidy(vault: &Vault, kept: &Kept) -> Result<Vec<Other>, Fault> {
    if kept.uncleared {
        vault.clear()?;
    }
    Ok(others(&vault.versions()?, whose(&kept.device)))
}

/// Keeps what other devices have in the backup, for the first page.
fn remember(store: &Store, versions: &[Version]) {
    let kept = store.read();
    let others = others(versions, whose(&kept.device));
    if others != kept.others {
        // (when it cannot be written now, the next run looks again)
        let _ = store.change(|k| k.others = others);
    }
}

fn listed(store: &Store, versions: Vec<Version>) -> Outcome {
    remember(store, &versions);
    Outcome::Versions(versions)
}

/// Removes the versions `ids` of other devices, and what only they needed.
fn forget(store: &Store, vault: Vault, ids: &[String]) -> Result<usize, Fault> {
    let uncleared = |is| {
        let noted = store.change(|k| k.uncleared = is);
        noted.map(|_| ()).map_err(|_| Fault::Files)
    };
    let vault = vault.of(&store.read().device, "");
    vault.alone()?;
    // what breaks off from here on is made up for by the next run
    uncleared(true)?;
    let gone = vault.forget(ids)?;
    remember(store, &vault.versions()?);
    vault.clear()?;
    uncleared(false)?;
    Ok(gone)
}

impl Order {
    /// Does it.
    pub fn run(
        self,
        store: &Store,
        places: &Places,
        plan: &Plan,
        meter: Arc<Meter>,
    ) -> Result<Outcome, Fault> {
        let open = |meter| {
            let kept = store.read();
            let (dir, _) = places.backup(&kept.name).ok_or(Fault::Drive)?;
            Vault::open(&dir, kept.key.show(), meter)
        };
        match self {
            Order::Create {
                drive,
                called,
                passphrase,
            } => {
                let name = new_name()?;
                let dir = drive.join(FOLDER).join(&name);
                let key = Vault::create(&dir, passphrase.show(), meter.clone())?.key();
                keep(store, name, key, called)?;
                back_up(store, places, plan, meter).map(Outcome::Backed)
            }
            Order::Unlock {
                dir,
                called,
                passphrase,
            } => {
                let vault = Vault::unlock(&dir, passphrase.show(), meter)?;
                let versions = vault.versions()?;
                let name = dir.file_name().unwrap_or_default().to_string_lossy();
                keep(store, name.into_owned(), vault.key(), called)?;
                Ok(listed(store, versions))
            }
            Order::Run => back_up(store, places, plan, meter).map(Outcome::Backed),
            Order::List => Ok(listed(store, open(meter)?.versions()?)),
            Order::Restore {
                version,
                folder,
                to,
            } => {
                let _turn = store.turn()?;
                let part = places.part();
                open(meter)?.restore(&version, &folder, &part)?;
                let to = places.back(&to);
                std::fs::rename(part, &to).map_err(|_| Fault::Files)?;
                Ok(Outcome::Back(to))
            }
            Order::Check => {
                let _turn = store.turn()?;
                open(meter)?.check().map(|()| Outcome::Whole)
            }
            Order::Forget(ids) => {
                let _turn = store.turn()?;
                forget(store, open(meter)?, &ids).map(Outcome::Gone)
            }
        }
    }
}

fn keep(store: &Store, name: String, key: Secret, drive: String) -> Result<(), Fault> {
    let device = new_name()?;
    let kept = store.change(|k| {
        (k.name, k.key, k.drive) = (name, key, drive);
        (k.last, k.failed) = (None, None);
        (k.others, k.uncleared) = (Vec::new(), false);
        if k.device.is_empty() {
            k.device = device;
        }
    });
    kept.map(|_| ()).map_err(|_| Fault::Files)
}

/// An [`Order`] on its thread.
pub struct Job {
    /// What it does.
    pub order: Order,
    /// How far it is.
    pub meter: Arc<Meter>,
    ended: Receiver<Result<Outcome, Fault>>,
}

impl Job {
    /// Starts `order`.
    pub fn start(order: Order, store: &Store, places: &Places, plan: &Plan) -> Job {
        let (tell, ended) = channel();
        let meter = Arc::new(Meter::default());
        let (store, places, plan) = (store.clone(), places.clone(), plan.clone());
        let (what, how_far) = (order.clone(), meter.clone());
        let work = move || {
            let _ = tell.send(what.run(&store, &places, &plan, how_far));
        };
        let _ = std::thread::Builder::new()
            .name("backup".into())
            .spawn(work);
        Job {
            order,
            meter,
            ended,
        }
    }

    /// Asks it to stop; it ends at the next file.
    pub fn stop(&self) {
        self.meter.stop.store(true, Ordering::Relaxed);
    }

    /// Whether it was asked to.
    pub fn stopping(&self) -> bool {
        self.meter.stop.load(Ordering::Relaxed)
    }

    /// How it ended, once.
    pub fn take(&self) -> Option<Result<Outcome, Fault>> {
        use std::sync::mpsc::TryRecvError;
        match self.ended.try_recv() {
            Ok(end) => Some(end),
            Err(TryRecvError::Empty) => None,
            // the thread could not be started, or broke
            Err(TryRecvError::Disconnected) => Some(Err(Fault::Files)),
        }
    }
}
