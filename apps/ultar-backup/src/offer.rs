//! Which drives the window offers for a new backup, and what the backup needs. The folders of the
//! app's cell alone do not say what a drive is: the start partitions of the built-in disk stood
//! there under the kernel's names, and one of them was chosen already (G1, 25.12.2026). So a
//! drive is offered only when the drive service says that it is the person's and can be written.

use crate::outside::Known;
use crate::places::{Places, Stick};
use crate::vault::ROOM;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// A drive for a new backup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// Its folder.
    pub root: PathBuf,
    /// Free bytes.
    pub free: u64,
    /// It can be pulled out.
    pub loose: bool,
}

/// The drives for a new backup: the ones that can be pulled out, then the ones built in, each with
/// the most room first. One with too little room for any backup is not there at all.
pub fn offers(sticks: &[Stick], known: &Known) -> Vec<Offer> {
    let offer = |stick: &Stick| {
        let is = known.drive(&stick.root)?;
        (is.writable && stick.free >= ROOM).then(|| Offer {
            root: stick.root.clone(),
            free: stick.free,
            loose: is.loose,
        })
    };
    let mut offers: Vec<Offer> = sticks.iter().filter_map(offer).collect();
    offers.sort_by(|a, b| (b.loose, b.free, &a.root).cmp(&(a.loose, a.free, &b.root)));
    offers
}

/// The one that is chosen until the person chooses: one that can be pulled out, with the most room.
/// A disk that stays in the computer is lost together with it.
pub fn first(offers: &[Offer]) -> Option<&Offer> {
    offers.first().filter(|offer| offer.loose)
}

/// How many bytes the areas hold. They are counted on a thread: many pictures take a while.
#[derive(Default)]
pub struct Weights {
    found: BTreeMap<&'static str, u64>,
    coming: Option<Receiver<(&'static str, u64)>>,
    stop: Arc<AtomicBool>,
}

impl Weights {
    /// Counts the areas of `places`.
    pub fn count(places: &Places) -> Weights {
        let weights = Weights::default();
        let (tell, coming) = channel();
        let (areas, root, stop) = (places.areas(), places.areas.clone(), weights.stop.clone());
        let work = move || count_all(areas, &root, &stop, &tell);
        let started = std::thread::Builder::new()
            .name("backup-count".into())
            .spawn(work);
        Weights {
            coming: started.ok().map(|_| coming),
            ..weights
        }
    }

    /// Takes what was counted meanwhile; `true`: more is known now.
    pub fn poll(&mut self) -> bool {
        let before = self.found.len();
        self.found
            .extend(self.coming.iter().flat_map(Receiver::try_iter));
        self.found.len() > before
    }

    /// What `areas` hold together; `None`: not known yet.
    pub fn of(&self, mut areas: impl Iterator<Item = &'static str>) -> Option<u64> {
        areas.try_fold(0, |sum: u64, area| {
            self.found.get(area).map(|bytes| sum.saturating_add(*bytes))
        })
    }

    /// Ends the counting: nobody asks any more.
    pub fn end(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        *self = Weights::default();
    }
}

fn count_all(
    areas: Vec<&'static str>,
    root: &Path,
    stop: &AtomicBool,
    tell: &Sender<(&'static str, u64)>,
) {
    for area in areas {
        let bytes = weight(root.join(area), stop);
        if stop.load(Ordering::Relaxed) || tell.send((area, bytes)).is_err() {
            return;
        }
    }
}

/// The bytes of the files below `folder`; links are not followed.
fn weight(folder: PathBuf, stop: &AtomicBool) -> u64 {
    let (mut open, mut sum) = (vec![folder], 0u64);
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if stop.load(Ordering::Relaxed) {
                return sum;
            }
            match entry.metadata() {
                Ok(is) if is.is_dir() => open.push(entry.path()),
                Ok(is) if is.is_file() => sum = sum.saturating_add(is.len()),
                _ => {}
            }
        }
    }
    sum
}

#[cfg(test)]
#[path = "offer_tests.rs"]
mod tests;
