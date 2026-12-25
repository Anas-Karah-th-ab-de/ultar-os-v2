//! `volumes.disks` (OFFEN-PLAN 9.9a, 9.9c, 9.13): the disks of the computer as they are now – the
//! table, the partitions and the room between them, what lies in each, what the disk says about
//! itself. Looked at anew for every call and on a helper thread: a disk that sleeps takes seconds.

use std::fs::File;
use std::os::unix::fs::FileExt;
use ultar_bus::messages::volumes::DriveKind;
use ultar_bus::messages::volumes_disks::{
    Content, Disk, EraseWay, Health, PartRole, Slice, TableKind, MIN_PART,
};
use ultar_hal_linux::block::{Drives, FsKind};
use ultar_hal_linux::care::{self, Ask};
use ultar_hal_linux::disks::{KernelDisk, KernelDisks};
use ultar_hal_linux::label;

use crate::growth;
use crate::health::{self, Identity};
use crate::places::table_of;
use crate::present::kind;
use crate::table::{Part, Table};

/// Bytes at the start of a partition that say what lies in it.
const HEAD: usize = 4096;
/// How a volume of BitLocker begins, behind its jump.
const BITLOCKER: &[u8] = b"-FVE-FS-";

/// A disk as it was looked at: two looks are alike as long as nobody changed or swapped it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub(crate) disk: KernelDisk,
    pub(crate) table: Table,
    pub(crate) who: Identity,
}

/// What lies in a partition: its kind, its label, its first bytes.
struct Inside {
    content: Content,
    label: String,
    head: Vec<u8>,
}

fn inside(node: Option<&File>, start: u64) -> Inside {
    let mut head = vec![0; HEAD];
    let read = node.is_some_and(|n| n.read_exact_at(&mut head, start).is_ok());
    let found = |content, label, head| Inside {
        content,
        label,
        head,
    };
    let (Some(node), true) = (node, read) else {
        return found(Content::Unknown, String::new(), Vec::new());
    };
    if ultar_luks::version(&head).is_some() {
        return found(Content::Luks, String::new(), head);
    }
    if &head[3..11] == BITLOCKER {
        return found(Content::BitLocker, String::new(), head);
    }
    let known = label::of(&mut |at, buf| {
        let at = start.checked_add(at);
        at.is_some_and(|at| node.read_exact_at(buf, at).is_ok())
    });
    let (content, label) = match known {
        Some((FsKind::Vfat, label)) => (Content::Fat, label),
        Some((FsKind::Exfat, label)) => (Content::ExFat, label),
        Some((FsKind::Ext4, label)) => (Content::Ext4, label),
        Some((FsKind::Ntfs, label)) => (Content::Ntfs, label),
        None => (Content::Unknown, String::new()),
    };
    found(content, label, head)
}

impl Look {
    /// Looks at `disk`.
    pub(crate) fn at(drives: &Drives, disk: &KernelDisk) -> Look {
        let node = File::open(drives.disk_node(&disk.name)).ok();
        let said = node.and_then(|n| care::ask(&n, Ask::Identity).ok());
        Look {
            disk: disk.clone(),
            table: table_of(drives, disk),
            who: said.map(|raw| health::identity(&raw)).unwrap_or_default(),
        }
    }

    /// Bytes of a sector.
    pub(crate) fn sector(&self) -> u64 {
        u64::from(self.disk.sector.max(512))
    }

    /// Sectors of the disk.
    pub(crate) fn sectors(&self) -> u64 {
        self.disk.bytes / self.sector()
    }

    /// The ways it can be erased, the most thorough first; the system's own disk has none.
    pub(crate) fn ways(&self) -> Vec<EraseWay> {
        if self.disk.system {
            return Vec::new();
        }
        let own = self.who.erase.iter().map(|(way, _)| *way);
        own.chain([EraseWay::Overwrite]).collect()
    }

    /// How far `part` can grow together with the ext4 file system in it (`head`: its first bytes);
    /// 0: not at all.
    fn grow_to(&self, part: &Part, head: &[u8]) -> u64 {
        let (Table::Gpt(gpt), false) = (&self.table, self.disk.system) else {
            return 0;
        };
        let most = gpt.grows_to(part.first).unwrap_or(part.sectors) * self.sector();
        let now = growth::size_of(head).map(|size| size.saturating_add(growth::LEAST));
        match now {
            Some(least) if most >= least => most,
            _ => 0,
        }
    }

    /// The partitions and the room between them, in the order on the disk.
    pub(crate) fn slices(&self, drives: &Drives, all: &KernelDisks) -> Vec<Slice> {
        let node = File::open(drives.disk_node(&self.disk.name)).ok();
        let sector = self.sector();
        let places = all.places_on(&self.disk.name);
        let first = |place| all.of_place(place).and_then(|(_, first)| first);
        let places: Vec<Option<u64>> = places.map(first).collect();
        let slice = |p: Part| {
            let there = inside(node.as_ref(), p.first * sector);
            // (a logical volume is somewhere in the pool)
            let pool = p.role == PartRole::Pool && places.contains(&None);
            Slice {
                start: p.first * sector,
                size_bytes: p.sectors * sector,
                role: p.role,
                content: there.content,
                label: there.label,
                mounted: pool || places.contains(&Some(p.first)),
                grow_to: self.grow_to(&p, &there.head),
                name: p.name,
            }
        };
        let mut slices: Vec<Slice> = self.table.parts().into_iter().map(slice).collect();
        match &self.table {
            Table::Gpt(gpt) => {
                slices.extend(gpt.free().into_iter().map(|(first, sectors)| Slice {
                    start: first * sector,
                    size_bytes: sectors * sector,
                    role: PartRole::Free,
                    ..Slice::default()
                }))
            }
            // one file system on all of the disk
            Table::None => slices.push(slice(Part {
                first: 0,
                sectors: self.sectors(),
                role: PartRole::Files,
                name: String::new(),
            })),
            Table::Mbr(_) | Table::Damaged => {}
        }
        slices.retain(|s| match s.role {
            PartRole::Free => s.size_bytes >= MIN_PART,
            _ => s.start > 0 || s.content != Content::Unknown,
        });
        slices.sort_by_key(|s| s.start);
        slices
    }

    fn health(&self, drives: &Drives) -> Health {
        let node = File::open(drives.disk_node(&self.disk.name)).ok();
        let said = node.and_then(|n| care::ask(&n, Ask::Health).ok());
        let read = said.map(|raw| health::health(&self.who, &raw));
        read.unwrap_or_default()
    }

    fn shown(self, drives: &Drives, all: &KernelDisks) -> Disk {
        Disk {
            kind: kind(self.disk.medium()),
            size_bytes: self.disk.bytes,
            system: self.disk.system,
            table: match self.table {
                Table::None => TableKind::None,
                Table::Damaged => TableKind::Damaged,
                Table::Mbr(_) => TableKind::Mbr,
                Table::Gpt(_) => TableKind::Gpt,
            },
            slices: self.slices(drives, all),
            health: self.health(drives),
            erase: self.ways(),
            model: self.who.model,
            id: self.disk.name,
        }
    }
}

/// Every disk of the computer, the built-in ones first.
pub fn list(drives: &Drives) -> Vec<Disk> {
    let all = drives.kernel_disks();
    let looks = all.disks.iter().map(|d| Look::at(drives, d));
    let mut disks: Vec<Disk> = looks.map(|look| look.shown(drives, &all)).collect();
    disks.sort_by_key(|d| d.kind != DriveKind::Disk);
    disks
}
