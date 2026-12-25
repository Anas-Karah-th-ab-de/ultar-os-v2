//! The partition table of a disk (OFFEN-PLAN 9.9c, 9.13): what it names ([`read`]) and changing it
//! ([`Gpt`]). GPT is read by the strict reader of the boot chain (`ultar_slots::gpt`); an entry
//! that is not changed keeps every byte, also what this system does not know.
//!
//! A change is a list of writes ([`Gpt::steps`]) with the places where everything before must be on
//! the medium. The backup table comes first, then the primary one, each with its entries before its
//! header: whenever the power goes, one of the two is whole – the old or the new state, never a
//! mixture (`tests/disk_power.rs`).

use std::io::Result as IoResult;
use ultar_bus::messages::volumes_disks::{PartRole, ALIGN, MAX_PART_NAME};
use ultar_slots::crc::crc32;
use ultar_slots::gpt::{build_entry, build_header, Entry, Header};
use ultar_slots::layout;

/// Entries of a table made here, as every tool makes them.
const ENTRIES: u32 = 128;
const ENTRY: usize = 128;
/// Mark in the attributes of a partition this system made: bit 50, one of those whose meaning is up
/// to the type, and no type gives it one. On a built-in disk the kernel writes the file system of
/// such a partition (`kernel/ultar-kern/src/fs_late.rs`, `own`); what others made there it only
/// reads.
const OWN: u64 = 1 << 50;
/// Name of the partition that marks an Ultar installation medium.
const MEDIUM: &str = "ULTAR-INSTALL";

/// Bytes of a disk or of an image of one.
pub trait Disk {
    /// Reads `buf.len()` bytes at `at`.
    fn read(&self, at: u64, buf: &mut [u8]) -> IoResult<()>;
    /// Writes `data` at `at`.
    fn write(&mut self, at: u64, data: &[u8]) -> IoResult<()>;
    /// Everything written is on the medium.
    fn flush(&mut self) -> IoResult<()>;
}

impl Disk for std::fs::File {
    fn read(&self, at: u64, buf: &mut [u8]) -> IoResult<()> {
        std::os::unix::fs::FileExt::read_exact_at(self, buf, at)
    }
    fn write(&mut self, at: u64, data: &[u8]) -> IoResult<()> {
        std::os::unix::fs::FileExt::write_all_at(self, data, at)
    }
    fn flush(&mut self) -> IoResult<()> {
        self.sync_all()
    }
}

/// One piece of a change of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Bytes for a place.
    Write(u64, Vec<u8>),
    /// Everything before is on the medium before anything after it is written.
    Flush,
}

/// Does the steps on `disk`.
pub fn apply(disk: &mut dyn Disk, steps: &[Step]) -> IoResult<()> {
    for step in steps {
        match step {
            Step::Write(at, data) => disk.write(*at, data)?,
            Step::Flush => disk.flush()?,
        }
    }
    Ok(())
}

/// Why a change does not fit the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableError {
    /// No partition begins there.
    Unknown,
    /// Outside the free room, not aligned, or too small.
    Place,
    /// No entry is free, or the name does not fit.
    Entry,
}

/// A partition as the table names it, in sectors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// First sector.
    pub first: u64,
    /// Number of sectors.
    pub sectors: u64,
    /// What it is for.
    pub role: PartRole,
    /// Its name (MBR: none).
    pub name: String,
}

/// What is at the start of a disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Table {
    /// No partition table.
    None,
    /// Neither copy of its GPT is whole.
    Damaged,
    /// An MBR table with these partitions.
    Mbr(Vec<Part>),
    /// A GPT.
    Gpt(Gpt),
}

impl Table {
    /// Its partitions, in the order on the disk.
    pub fn parts(&self) -> Vec<Part> {
        match self {
            Table::None | Table::Damaged => Vec::new(),
            Table::Mbr(parts) => parts.clone(),
            Table::Gpt(gpt) => gpt.parts(),
        }
    }
}

/// A partition type as its GUID is written on paper, in the order of the bytes on the disk.
const fn guid(text: &str) -> [u8; 16] {
    const fn nibble(c: u8) -> u8 {
        match c {
            b'0'..=b'9' => c - b'0',
            _ => (c | 0x20) - b'a' + 10,
        }
    }
    // (the first three groups are little-endian numbers)
    const PLACE: [usize; 16] = [6, 4, 2, 0, 11, 9, 16, 14, 19, 21, 24, 26, 28, 30, 32, 34];
    let (t, mut out, mut i) = (text.as_bytes(), [0u8; 16], 0);
    while i < 16 {
        out[i] = nibble(t[PLACE[i]]) << 4 | nibble(t[PLACE[i] + 1]);
        i += 1;
    }
    out
}

const EFI: [u8; 16] = guid("C12A7328-F81F-11D2-BA4B-00A0C93EC93B");
const BIOS_BOOT: [u8; 16] = guid("21686148-6449-6E6F-744E-656564454649");
const LINUX_BOOT: [u8; 16] = guid("BC13C2FF-59E6-4262-A352-B275FD6F7172");
const WINDOWS_RESERVED: [u8; 16] = guid("E3C9E316-0B5C-4DB8-817D-F92DF00215AE");
const WINDOWS_RECOVERY: [u8; 16] = guid("DE94BBA4-06D1-4D40-A16A-BFD50179D6AC");
const LINUX_SWAP: [u8; 16] = guid("0657FD6D-A4AB-43C4-84E5-0933C84B4F4F");
const LINUX_LVM: [u8; 16] = guid("E6D6D379-F507-44C2-A23C-238F2A3DF928");
const LINUX_RAID: [u8; 16] = guid("A19D880F-05FC-4D3B-A006-743F0F84911E");
/// "Basic data": what Windows, macOS and cameras look for on a stick.
pub const BASIC_DATA: [u8; 16] = guid("EBD0A0A2-B9E5-4433-87C0-68B6B72699C7");
/// A Linux file system.
pub const LINUX_FILES: [u8; 16] = guid("0FC63DAF-8483-4772-8E79-3D69D8477DE4");

/// What a GPT partition is for: by its type; Ultar's own parts by their names. `medium`: the disk
/// is an Ultar medium, so that its `ultar-data` is a part of it and nobody's files.
fn role(kind: &[u8; 16], name: &str, medium: bool) -> PartRole {
    let ultar = name == MEDIUM
        || name == layout::EFI_PART
        || name == layout::LEGACY_ROOT_PART
        || name == "ultar-kernel"
        || layout::RAW_PARTS.contains(&name)
        || (medium && name == layout::DATA_PART);
    match kind {
        _ if ultar => PartRole::Ultar,
        k if *k == EFI || *k == BIOS_BOOT || *k == LINUX_BOOT => PartRole::Boot,
        k if *k == WINDOWS_RESERVED || *k == WINDOWS_RECOVERY => PartRole::Windows,
        k if *k == LINUX_SWAP => PartRole::Swap,
        k if *k == LINUX_LVM || *k == LINUX_RAID => PartRole::Pool,
        _ => PartRole::Files,
    }
}

/// What a partition of an MBR table is for, by its type byte.
fn mbr_role(kind: u8) -> PartRole {
    match kind {
        0xEF => PartRole::Boot,
        0x27 => PartRole::Windows,
        0x82 => PartRole::Swap,
        0x8E | 0xFD => PartRole::Pool,
        _ => PartRole::Files,
    }
}

fn name_of(e: &Entry) -> String {
    let units = e.name.iter().copied().take_while(|u| *u != 0);
    let chars = char::decode_utf16(units).map(|c| c.unwrap_or('\u{FFFD}'));
    chars.filter(|c| !c.is_control()).collect()
}

/// A GUID partition table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gpt {
    /// Bytes of a sector, sectors of the disk.
    sector: u64,
    sectors: u64,
    guid: [u8; 16],
    /// Where the primary entries begin (sector 2; behind a boot loader's room on some boards).
    front: u64,
    first_usable: u64,
    entry_size: usize,
    /// Every entry, byte for byte.
    entries: Vec<u8>,
}

/// One copy of the table whose header is at sector `lba`, when it is whole.
fn copy_at(disk: &dyn Disk, sector: u64, lba: u64) -> Option<(Header, Vec<u8>)> {
    let mut head = vec![0; sector as usize];
    disk.read(lba * sector, &mut head).ok()?;
    let h = Header::parse(&head, lba).ok()?;
    let mut entries = vec![0; h.entries_len()];
    let at = h.entries_lba.checked_mul(sector)?;
    disk.read(at, &mut entries).ok()?;
    h.check_entries(&entries).ok()?;
    let sane = (0..h.entry_count as usize).all(|i| h.entry(&entries, i).is_ok());
    sane.then_some((h, entries))
}

/// The four entries of an MBR with a boot signature that say something (not the protective one).
fn mbr(head: &[u8]) -> Vec<Part> {
    if head[510..512] != [0x55, 0xAA] {
        return Vec::new();
    }
    let le = |b: &[u8]| u64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let entry = |e: &[u8]| {
        let (first, sectors) = (le(&e[8..12]), le(&e[12..16]));
        // (0x05, 0x0f, 0x85: an extended partition, only a frame for others; 0x80/0x00: the flag of
        // a real table – a FAT boot sector has code there)
        let real = matches!(e[0], 0 | 0x80) && !matches!(e[4], 0 | 0x05 | 0x0F | 0x85 | 0xEE);
        (real && first > 0 && sectors > 0).then(|| Part {
            first,
            sectors,
            role: mbr_role(e[4]),
            name: String::new(),
        })
    };
    let mut parts: Vec<Part> = head[446..510].chunks_exact(16).filter_map(entry).collect();
    parts.sort_by_key(|p| p.first);
    parts
}

/// The partition table of a disk of `sectors` sectors of `sector` bytes. `shown`: only this many
/// sectors at its start can be read (the system's own disk): the backup is not looked at.
pub fn read(disk: &dyn Disk, sector: u64, sectors: u64, shown: Option<u64>) -> Table {
    let mut head = vec![0; 512];
    if disk.read(0, &mut head).is_err() || sectors < 128 {
        return Table::None;
    }
    let protective =
        head[510..512] == [0x55, 0xAA] && head[446..510].chunks_exact(16).any(|e| e[4] == 0xEE);
    let backup = || match shown {
        None => copy_at(disk, sector, sectors - 1),
        Some(_) => None,
    };
    let whole = copy_at(disk, sector, 1).or_else(|| protective.then(backup).flatten());
    if let Some((h, entries)) = whole {
        return Table::Gpt(Gpt {
            sector,
            sectors,
            guid: h.disk_guid,
            front: if h.my_lba == 1 { h.entries_lba } else { 2 },
            first_usable: h.first_usable,
            entry_size: h.entry_size as usize,
            entries,
        });
    }
    let mut mark = [0; 8];
    let marked = disk.read(sector, &mut mark).is_ok() && &mark == b"EFI PART";
    if protective || marked {
        return Table::Damaged;
    }
    match mbr(&head) {
        parts if parts.is_empty() => Table::None,
        parts => Table::Mbr(parts),
    }
}

impl Gpt {
    /// An empty table for a disk of `sectors` sectors of `sector` bytes.
    pub fn new(sector: u64, sectors: u64, guid: [u8; 16]) -> Gpt {
        let entries = ENTRIES as usize * ENTRY;
        Gpt {
            sector,
            sectors,
            guid,
            front: 2,
            first_usable: 2 + (entries as u64).div_ceil(sector),
            entry_size: ENTRY,
            entries: vec![0; entries],
        }
    }

    /// Sectors of the entries.
    fn room(&self) -> u64 {
        (self.entries.len() as u64).div_ceil(self.sector)
    }

    /// The last sector a partition may use: the backup lies at the very end of the disk, also when
    /// the table came from a smaller one.
    fn last_usable(&self) -> u64 {
        self.sectors - self.room() - 2
    }

    /// The header at `lba` with the entries at `entries_lba`.
    fn header(&self, lba: u64, entries_lba: u64) -> Header {
        Header {
            my_lba: lba,
            alternate_lba: self.sectors - lba,
            first_usable: self.first_usable,
            last_usable: self.last_usable(),
            entries_lba,
            entry_count: (self.entries.len() / self.entry_size) as u32,
            entry_size: self.entry_size as u32,
            entries_crc: crc32(&self.entries),
            disk_guid: self.guid,
        }
    }

    /// The used entries with their index, in the order on the disk.
    fn used(&self) -> Vec<(usize, Entry)> {
        let h = self.header(1, self.front);
        let all = 0..self.entries.len() / self.entry_size;
        let mut used: Vec<_> = all
            .filter_map(|i| Some((i, h.entry(&self.entries, i).ok()??)))
            .collect();
        used.sort_by_key(|(_, e)| e.first_lba);
        used
    }

    /// The partitions, in the order on the disk.
    pub fn parts(&self) -> Vec<Part> {
        let used = self.used();
        let medium = used.iter().any(|(_, e)| e.name_is(MEDIUM));
        let part = |(_, e): &(usize, Entry)| {
            let name = name_of(e);
            Part {
                first: e.first_lba,
                sectors: e.blocks(),
                role: role(&e.type_guid, &name, medium),
                name,
            }
        };
        used.iter().map(part).collect()
    }

    /// The free room between and behind the partitions, in whole [`ALIGN`] units: first sector and
    /// sectors.
    pub fn free(&self) -> Vec<(u64, u64)> {
        let unit = ALIGN / self.sector;
        let mut out = Vec::new();
        let mut at = self.first_usable;
        let end = self.last_usable() + 1;
        let used = self.used().into_iter();
        for (first, next) in used
            .map(|(_, e)| (e.first_lba, e.last_lba + 1))
            .chain([(end, end)])
        {
            let (from, to) = (at.next_multiple_of(unit), first / unit * unit);
            if to > from {
                out.push((from, to - from));
            }
            at = at.max(next);
        }
        out
    }

    /// Up to where the partition that begins at `first` can grow: sectors from its beginning.
    pub fn grows_to(&self, first: u64) -> Option<u64> {
        let part = self.parts().into_iter().find(|p| p.first == first)?;
        let end = part.first + part.sectors;
        let unit = ALIGN / self.sector;
        let behind = |f: &&(u64, u64)| f.0 == end.next_multiple_of(unit);
        let free = self.free();
        // (nothing else lies between its end and the free room)
        let next = free.iter().find(behind)?;
        Some(next.0 + next.1 - first)
    }

    fn index(&self, first: u64) -> Result<usize, TableError> {
        let found = self.used().into_iter().find(|(_, e)| e.first_lba == first);
        found.map(|(i, _)| i).ok_or(TableError::Unknown)
    }

    fn entry(&mut self, index: usize) -> &mut [u8] {
        let at = index * self.entry_size;
        &mut self.entries[at..at + self.entry_size]
    }

    /// Adds a partition of type `kind` in free room; `unique`: its own GUID.
    pub fn create(
        &mut self,
        (first, sectors): (u64, u64),
        kind: [u8; 16],
        unique: [u8; 16],
        name: &str,
    ) -> Result<(), TableError> {
        let unit = ALIGN / self.sector;
        let whole = sectors > 0 && first % unit == 0 && sectors % unit == 0;
        let fits = |f: &(u64, u64)| first >= f.0 && first + sectors <= f.0 + f.1;
        let sane = first.checked_add(sectors).is_some();
        if !whole || !sane || !self.free().iter().any(fits) {
            return Err(TableError::Place);
        }
        if !name_fits(name) {
            return Err(TableError::Entry);
        }
        let mut entries = self.entries.chunks(self.entry_size);
        let index = entries.position(|e| e[..16].iter().all(|b| *b == 0));
        let entry = self.entry(index.ok_or(TableError::Entry)?);
        entry.fill(0);
        build_entry(entry, kind, unique, first, first + sectors - 1, name);
        entry[48..56].copy_from_slice(&OWN.to_le_bytes());
        Ok(())
    }

    /// Takes the partition that begins at `first` out of the table.
    pub fn delete(&mut self, first: u64) -> Result<(), TableError> {
        let index = self.index(first)?;
        self.entry(index).fill(0);
        Ok(())
    }

    /// Gives the partition that begins at `first` another name.
    pub fn rename(&mut self, first: u64, name: &str) -> Result<(), TableError> {
        let index = self.index(first)?;
        if !name_fits(name) {
            return Err(TableError::Entry);
        }
        let field = &mut self.entry(index)[56..56 + 2 * MAX_PART_NAME];
        field.fill(0);
        for (place, unit) in field.chunks_exact_mut(2).zip(name.encode_utf16()) {
            place.copy_from_slice(&unit.to_le_bytes());
        }
        Ok(())
    }

    /// Lets the partition that begins at `first` have `sectors` sectors, more than now.
    pub fn grow(&mut self, first: u64, sectors: u64) -> Result<(), TableError> {
        let index = self.index(first)?;
        let now = self.parts().into_iter().find(|p| p.first == first);
        let now = now.map_or(0, |p| p.sectors);
        let most = self.grows_to(first).ok_or(TableError::Place)?;
        if sectors <= now || sectors > most {
            return Err(TableError::Place);
        }
        let last = (first + sectors - 1).to_le_bytes();
        self.entry(index)[40..48].copy_from_slice(&last);
        Ok(())
    }

    /// The writes that put this table on the disk (see the module's head). `anew`: there was no
    /// whole GPT before – the protective MBR is written too, and with it goes whatever began the
    /// disk.
    pub fn steps(&self, anew: bool) -> Vec<Step> {
        let s = self.sector;
        let whole = |bytes: &[u8]| {
            let mut b = bytes.to_vec();
            b.resize(bytes.len().next_multiple_of(s as usize), 0);
            b
        };
        let last = self.sectors - 1;
        let back = last - self.room();
        let entries = whole(&self.entries);
        let header = |lba, at| whole(&build_header(&self.header(lba, at), &self.entries));
        let mut steps = vec![
            Step::Write(back * s, entries.clone()),
            Step::Flush,
            Step::Write(last * s, header(last, back)),
            Step::Flush,
        ];
        if anew {
            steps.extend([Step::Write(0, whole(&self.protective())), Step::Flush]);
        }
        steps.extend([
            Step::Write(self.front * s, entries),
            Step::Flush,
            Step::Write(s, header(1, self.front)),
            Step::Flush,
        ]);
        steps
    }

    /// The MBR that tells old tools that the disk is in use.
    fn protective(&self) -> [u8; 512] {
        let mut b = [0u8; 512];
        let sectors = u32::try_from(self.sectors - 1).unwrap_or(u32::MAX);
        b[446..458].copy_from_slice(&[0, 0, 2, 0, 0xEE, 0xFF, 0xFF, 0xFF, 1, 0, 0, 0]);
        b[458..462].copy_from_slice(&sectors.to_le_bytes());
        b[510..].copy_from_slice(&[0x55, 0xAA]);
        b
    }
}

/// Whether `name` can stand in the table.
pub fn name_fits(name: &str) -> bool {
    name.encode_utf16().count() <= MAX_PART_NAME && !name.chars().any(char::is_control)
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod tests;
