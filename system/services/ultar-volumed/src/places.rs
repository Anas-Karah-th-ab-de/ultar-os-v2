//! What the kernel's places below `/media` are (befunde G1, 24.12.2026): on which disk each lies,
//! whether it holds the person's files or a computer starts from it, and its label. The kind of
//! drive comes from the disk ([`KernelDisks`]), what the partition is for from the disk's partition
//! table, the label from the file system's own bytes; each is read once, when the place appears.

use std::collections::BTreeMap;
use std::fs::File;
use ultar_bus::messages::volumes::{DriveKind, Mounted};
use ultar_bus::messages::volumes_disks::PartRole;
use ultar_hal_linux::block::Drives;
use ultar_hal_linux::disks::{KernelDisk, KernelDisks};
use ultar_hal_linux::label;
use ultar_hal_linux::medium::Medium;

use crate::present::kind;
use crate::service::{space_of, VolumeService};
use crate::state::kern_id;
use crate::table::{self, Part, Table};

/// Sectors of the system's own disk its node shows (`kernel/ultar-kern/src/rawpart/platte.rs`).
pub(crate) const SHOWN: u64 = 64;

/// What is known of a place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Fact {
    /// The label of its file system; empty: none, or it cannot be read.
    label: String,
    role: PartRole,
}

/// The places that are mounted, and those that were just now.
#[derive(Clone, Debug, Default)]
pub(crate) struct Places(BTreeMap<String, Fact>);

/// The partition table of `disk`, as far as this service sees it.
pub(crate) fn table_of(drives: &Drives, disk: &KernelDisk) -> Table {
    let sector = u64::from(disk.sector.max(512));
    match File::open(drives.disk_node(&disk.name)) {
        Ok(node) => {
            let shown = disk.system.then_some(SHOWN);
            table::read(&node, sector, disk.bytes / sector, shown)
        }
        Err(_) => Table::None,
    }
}

impl Places {
    /// Learns of the places in `names` that are new and forgets those that are gone.
    pub(crate) fn look(&mut self, drives: &Drives, names: &[String]) {
        self.0.retain(|name, _| names.contains(name));
        let new: Vec<&String> = names.iter().filter(|n| !self.0.contains_key(*n)).collect();
        if new.is_empty() {
            return;
        }
        let disks = drives.kernel_disks();
        let mut tables: BTreeMap<&str, Vec<Part>> = BTreeMap::new();
        for name in new {
            let mut fact = Fact::default();
            if let Some((disk, first)) = disks.of_place(name) {
                let read = || table_of(drives, disk).parts();
                let parts = tables.entry(&disk.name).or_insert_with(read);
                let part = parts.iter().find(|p| Some(p.first) == first);
                fact.role = part.map_or(PartRole::Files, |p| p.role);
            }
            let node = File::open(drives.place_node(name)).ok();
            let found = node.and_then(|n| label::of_node(&n));
            fact.label = found.map(|(_, label)| label).unwrap_or_default();
            self.0.insert(name.clone(), fact);
        }
    }

    fn of(&self, name: &str) -> Fact {
        self.0.get(name).cloned().unwrap_or_default()
    }
}

/// The kind of drive the place `name` lies on, and whether it stays in the computer: a built-in
/// disk, or the drive the system runs from. An older kernel says no more than the place's name.
pub(crate) fn drive_of(disks: &KernelDisks, name: &str) -> (DriveKind, bool) {
    match disks.of_place(name) {
        Some((disk, _)) => (kind(disk.medium()), !disk.removable || disk.system),
        None => {
            let medium = Medium::of_kernel_mount(name);
            (kind(medium), !medium.removable())
        }
    }
}

impl VolumeService {
    /// This service changed what lies on a drive: what was learned of the places is read anew, also
    /// where none was ever seen to be gone (a quick format is back before the next look, and the
    /// drive kept its old name; QEMU, 25.12.2026).
    pub(crate) fn learn_places_anew(&mut self) {
        self.memory.places = Places::default();
    }

    /// The drives the Ultar kernel mounted itself: the person's, and the partitions a computer
    /// starts from.
    pub(crate) fn kernel_state(&self) -> (Vec<Mounted>, Vec<Mounted>) {
        let disks = self.drives.kernel_disks();
        let modes = self.drives.kernel_mount_modes().into_iter();
        let all = modes.map(|(name, writable)| {
            let mut fact = self.memory.places.of(&name);
            if fact.label.is_empty() {
                let labels = &self.memory.labels;
                fact.label = labels.get(&name).cloned().unwrap_or_default();
            }
            let (kind, internal) = drive_of(&disks, &name);
            let id = kern_id(&name);
            let at = self.root.join("media").join(&name);
            let mounted = Mounted {
                uri: format!("file:///media/{name}"),
                internal,
                kind,
                label: fact.label,
                size_bytes: space_of(&at).map_or(0, |(total, _)| total),
                plugged: self.memory.present.plugged(&id),
                read_only: !writable,
                id,
                name,
            };
            (fact.role.personal(), mounted)
        });
        let (mine, boot): (Vec<_>, Vec<_>) = all.partition(|(personal, _)| *personal);
        let only = |v: Vec<(bool, Mounted)>| v.into_iter().map(|(_, m)| m).collect();
        (only(mine), only(boot))
    }
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
