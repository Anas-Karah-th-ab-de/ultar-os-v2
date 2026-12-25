//! Whether a change fits a disk as it is, what its table says afterwards, and what the
//! administrator is asked about it (`volumes.disk_change`, OFFEN-PLAN 9.9a, 9.9c, 9.13). Nothing
//! here writes.

use ultar_bus::messages::sysdialog::ActionSubject;
use ultar_bus::messages::volumes::FileSystem;
use ultar_bus::messages::volumes_disks::{
    ChangeOutcome, DiskChange, EraseWay, PartRole, Slice, ALIGN, CONFIRM_CREATE, CONFIRM_DELETE,
    CONFIRM_ERASE, CONFIRM_GROW, CONFIRM_OVERWRITE, CONFIRM_RENAME, CONFIRM_TABLE, MIN_PART,
};
use ultar_hal_linux::medium::Medium;

use crate::disks::Look;
use crate::format::{fresh_id, DEFAULT_LABEL};
use crate::growth::LEAST;
use crate::table::{Gpt, Table, TableError, BASIC_DATA, LINUX_FILES};

/// The largest FAT32 file system: its number of sectors has 32 bits.
const FAT32_MOST: u64 = 2 << 40;

fn of_table(e: TableError) -> ChangeOutcome {
    match e {
        TableError::Unknown => ChangeOutcome::Unknown,
        TableError::Place | TableError::Entry => ChangeOutcome::Invalid,
    }
}

/// The name a new partition gets.
pub(crate) fn part_name(wanted: &str) -> &str {
    match wanted.trim() {
        "" => DEFAULT_LABEL,
        name => name,
    }
}

/// The partition that begins at `start`. The one a computer starts from and the parts of a system
/// go only with the whole disk: without one of them that system is lost.
fn part(slices: &[Slice], start: u64) -> Result<&Slice, ChangeOutcome> {
    let mut all = slices.iter();
    let found = all.find(|s| s.start == start && s.role != PartRole::Free);
    match found {
        None => Err(ChangeOutcome::Unknown),
        Some(s) => match s.role {
            PartRole::Boot | PartRole::Ultar | PartRole::Windows => Err(ChangeOutcome::Unsupported),
            _ => Ok(s),
        },
    }
}

/// The type of a new partition with the file system `fs` at `place` (its start and size in bytes).
fn kind_of(fs: FileSystem, (start, size): (u64, u64)) -> Result<[u8; 16], ChangeOutcome> {
    let (kind, most) = match fs {
        FileSystem::Fat32 => (BASIC_DATA, FAT32_MOST),
        FileSystem::ExFat => (BASIC_DATA, u64::MAX),
        FileSystem::Ext4 => (LINUX_FILES, u64::MAX),
    };
    let whole = start % ALIGN == 0 && size % ALIGN == 0;
    match whole && (MIN_PART..=most).contains(&size) {
        true => Ok(kind),
        false => Err(ChangeOutcome::Invalid),
    }
}

/// The table after the change; `Err`: the change does not fit the disk.
pub(crate) fn planned(
    look: &Look,
    slices: &[Slice],
    what: &DiskChange,
) -> Result<Gpt, ChangeOutcome> {
    let sector = look.sector();
    let anew = match what {
        DiskChange::NewTable => Some(true),
        DiskChange::Erase { way } => Some(look.ways().contains(way)),
        _ => None,
    };
    if let Some(can) = anew {
        let can = can && look.disk.bytes >= MIN_PART;
        let table = can.then(|| Gpt::new(sector, look.sectors(), fresh_id()));
        return table.ok_or(ChangeOutcome::Unsupported);
    }
    let Table::Gpt(table) = &look.table else {
        return Err(ChangeOutcome::Unsupported);
    };
    let mut table = table.clone();
    let done = match what {
        DiskChange::Create {
            start,
            size_bytes,
            name,
            fs,
            ..
        } => {
            let kind = kind_of(*fs, (*start, *size_bytes))?;
            let place = (start / sector, size_bytes / sector);
            table.create(place, kind, fresh_id(), part_name(name))
        }
        DiskChange::Delete { start } => {
            part(slices, *start)?;
            table.delete(start / sector)
        }
        DiskChange::Rename { start, name } => {
            part(slices, *start)?;
            table.rename(start / sector, name.trim())
        }
        DiskChange::Grow { start, size_bytes } => {
            let now = part(slices, *start)?;
            if now.grow_to == 0 {
                return Err(ChangeOutcome::Unsupported);
            }
            let enough = size_bytes % ALIGN == 0 && *size_bytes >= now.size_bytes + LEAST;
            if *size_bytes != now.grow_to && !(enough && *size_bytes < now.grow_to) {
                return Err(ChangeOutcome::Invalid);
            }
            // (only the file system is smaller than its partition: the table stays)
            match *size_bytes == now.size_bytes {
                true => Ok(()),
                false => table.grow(start / sector, size_bytes / sector),
            }
        }
        DiskChange::NewTable | DiskChange::Erase { .. } => Ok(()),
    };
    done.map_err(of_table)?;
    Ok(table)
}

/// A size for the question: whole gigabytes, below ten of them megabytes (factor 1024, as every
/// other size on the screen).
fn size_text(bytes: u64) -> String {
    match bytes >> 30 {
        0..10 => format!("{} MB", bytes >> 20),
        gib => format!("{gib} GB"),
    }
}

/// What the disk is called in the question: as its maker calls it, else what it is.
fn title(look: &Look) -> &str {
    match (look.who.model.as_str(), look.disk.medium()) {
        ("", Medium::Usb) => "USB",
        ("", Medium::Card) => "SD",
        ("", Medium::Fixed) => "SSD/HDD",
        (model, _) => model,
    }
}

/// What the administrator confirms: the disk, the partition and what happens to it – every value
/// is shown, and the confirmation is good for exactly these.
pub(crate) fn subject(look: &Look, slices: &[Slice], what: &DiskChange) -> ActionSubject {
    let (disk, size) = (title(look), size_text(look.disk.bytes));
    // a partition without a name or a label has its number on the disk
    let part = |start: &u64| {
        let mut parts = slices.iter().filter(|s| s.role != PartRole::Free);
        let found = parts.clone().find(|s| s.start == *start);
        let number = parts.position(|s| s.start == *start).unwrap_or_default() + 1;
        let (name, label, bytes) = match found {
            Some(s) => (s.name.trim(), s.label.trim(), s.size_bytes),
            None => ("", "", 0),
        };
        let name = match (name, label) {
            ("", "") => format!("#{number}"),
            ("", label) => label.to_owned(),
            (name, _) => name.to_owned(),
        };
        (name, size_text(bytes))
    };
    let whole = |key| ActionSubject::new(key, &[("disk", disk), ("size", &size)]);
    let of_part = |key, name: &str, what, value: &str| {
        let args = [
            ("disk", disk),
            ("size", &size),
            ("part", name),
            (what, value),
        ];
        ActionSubject::new(key, &args)
    };
    match what {
        DiskChange::NewTable => whole(CONFIRM_TABLE),
        DiskChange::Erase {
            way: EraseWay::Overwrite,
        } => whole(CONFIRM_OVERWRITE),
        DiskChange::Erase { .. } => whole(CONFIRM_ERASE),
        DiskChange::Create {
            size_bytes, name, ..
        } => {
            let size = size_text(*size_bytes);
            of_part(CONFIRM_CREATE, part_name(name), "part_size", &size)
        }
        DiskChange::Delete { start } => {
            let (name, size) = part(start);
            of_part(CONFIRM_DELETE, &name, "part_size", &size)
        }
        DiskChange::Rename { start, name } => {
            of_part(CONFIRM_RENAME, &part(start).0, "name", name.trim())
        }
        DiskChange::Grow { start, size_bytes } => {
            let size = size_text(*size_bytes);
            of_part(CONFIRM_GROW, &part(start).0, "part_size", &size)
        }
    }
}

#[cfg(test)]
#[path = "disk_plan_tests.rs"]
mod tests;
