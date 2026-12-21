//! A new, empty exFAT file system (board DisksFormat, OFFEN-PLAN 9.13), written as the
//! specification of Microsoft lays it out: main and backup boot region with their checksum, one
//! FAT, the allocation bitmap, an up-case table and the root folder with the volume label.
//! Nothing outside the drive's first bytes, the FAT and the first clusters is written: the
//! caller has erased the drive before (`format.rs`).

use std::io::{Seek, SeekFrom, Write};

use crate::format::FormatError;

/// Bytes of a sector (`BytesPerSectorShift` 9).
const SECTOR: u64 = 512;
/// Where the FAT starts (sectors): 1 MiB, aligned for flash drives.
const FAT_OFFSET: u64 = 2048;
/// Most characters of an exFAT volume label (11 UTF-16 units).
pub const MAX_LABEL: usize = 11;

/// The cluster size Windows chooses for `size` bytes (≤ 256 MiB 4 KiB, ≤ 32 GiB 32 KiB,
/// above 128 KiB), as a shift of sectors.
fn cluster_shift(size: u64) -> u8 {
    if size <= 256 << 20 {
        3
    } else if size <= 32 << 30 {
        6
    } else {
        8
    }
}

/// The boot region's checksum over sectors 0–10 (VolumeFlags and PercentInUse left out).
fn boot_checksum(region: &[u8]) -> u32 {
    let mut sum = 0u32;
    for (i, b) in region.iter().enumerate() {
        if matches!(i, 106 | 107 | 112) {
            continue;
        }
        sum = sum.rotate_right(1).wrapping_add(u32::from(*b));
    }
    sum
}

/// The up-case table, compressed (runs of unchanged characters as `0xFFFF, count`): a–z, the
/// Latin-1 letters à–þ (without ÷) and ÿ map to their capitals.
fn upcase() -> Vec<u8> {
    let mut units: Vec<u16> = vec![0xFFFF, 0x61];
    units.extend((0x61..=0x7Au16).map(|c| c - 0x20));
    units.extend([0xFFFF, 0xE0 - 0x7B]);
    units.extend((0xE0..=0xFEu16).map(|c| if c == 0xF7 { c } else { c - 0x20 }));
    units.push(0x178); // ÿ → Ÿ
    units.extend([0xFFFF, u16::MAX - 0xFF]);
    units.iter().flat_map(|u| u.to_le_bytes()).collect()
}

fn table_checksum(table: &[u8]) -> u32 {
    table.iter().fold(0u32, |sum, b| {
        sum.rotate_right(1).wrapping_add(u32::from(*b))
    })
}

fn put(b: &mut [u8], at: usize, v: &[u8]) {
    b[at..at + v.len()].copy_from_slice(v);
}

/// The 12 sectors of a boot region.
fn boot_region(geo: &Geometry, serial: u32) -> Vec<u8> {
    let mut r = vec![0u8; 12 * SECTOR as usize];
    let s = &mut r[..SECTOR as usize];
    put(s, 0, &[0xEB, 0x76, 0x90]);
    put(s, 3, b"EXFAT   ");
    put(s, 72, &geo.sectors.to_le_bytes());
    put(s, 80, &(FAT_OFFSET as u32).to_le_bytes());
    put(s, 84, &geo.fat_sectors.to_le_bytes());
    put(s, 88, &geo.heap.to_le_bytes());
    put(s, 92, &geo.clusters.to_le_bytes());
    put(s, 96, &geo.root.to_le_bytes());
    put(s, 100, &serial.to_le_bytes());
    put(s, 104, &0x0100u16.to_le_bytes());
    s[108] = 9;
    s[109] = geo.shift;
    s[110] = 1;
    s[111] = 0x80;
    put(s, 510, &[0x55, 0xAA]);
    // the eight extended boot sectors end with their signature too
    for n in 1..=8 {
        let end = (n + 1) * SECTOR as usize;
        put(&mut r, end - 4, &[0, 0, 0x55, 0xAA]);
    }
    let sum = boot_checksum(&r[..11 * SECTOR as usize]).to_le_bytes();
    for at in (11 * SECTOR as usize..12 * SECTOR as usize).step_by(4) {
        put(&mut r, at, &sum);
    }
    r
}

/// Where the parts of the new file system lie.
struct Geometry {
    sectors: u64,
    shift: u8,
    fat_sectors: u32,
    heap: u32,
    clusters: u32,
    /// First cluster of the root folder (after the bitmap and the up-case table).
    root: u32,
}

impl Geometry {
    fn of(size: u64) -> Result<Geometry, FormatError> {
        let sectors = size / SECTOR;
        let shift = cluster_shift(size);
        let per = 1u64 << shift;
        // the FAT holds 4 bytes per cluster plus the two first entries
        let fat_sectors = (sectors / per * 4 + 8).div_ceil(SECTOR);
        let heap = (FAT_OFFSET + fat_sectors).div_ceil(per) * per;
        let clusters = sectors.saturating_sub(heap) / per;
        if clusters < 16 || clusters > u64::from(u32::MAX - 11) {
            return Err(FormatError::TooSmall);
        }
        Ok(Geometry {
            sectors,
            shift,
            fat_sectors: u32::try_from(fat_sectors).map_err(|_| FormatError::Format)?,
            heap: u32::try_from(heap).map_err(|_| FormatError::Format)?,
            clusters: clusters as u32,
            root: 0,
        })
    }

    fn cluster_bytes(&self) -> u64 {
        SECTOR << self.shift
    }

    fn at(&self, cluster: u32) -> u64 {
        (u64::from(self.heap) + (u64::from(cluster) - 2) * (1 << self.shift)) * SECTOR
    }
}

/// Clusters `n` bytes take.
fn clusters_for(n: u64, cluster: u64) -> u32 {
    n.div_ceil(cluster).max(1) as u32
}

/// The label as UTF-16 units, at most [`MAX_LABEL`].
pub fn label_units(wanted: &str) -> Vec<u16> {
    wanted.trim().encode_utf16().take(MAX_LABEL).collect()
}

/// The FAT: the two first entries, then one chain per part (`(first cluster, clusters)`).
fn fat_of(last: u32, parts: &[(u32, u32)]) -> Vec<u8> {
    let mut fat = vec![0u8; (last as usize + 1) * 4];
    put(&mut fat, 0, &0xFFFF_FFF8u32.to_le_bytes());
    put(&mut fat, 4, &u32::MAX.to_le_bytes());
    for &(first, n) in parts {
        for c in first..first + n {
            let next = if c + 1 == first + n { u32::MAX } else { c + 1 };
            put(&mut fat, c as usize * 4, &next.to_le_bytes());
        }
    }
    fat
}

/// The root folder's entries: the volume label, the allocation bitmap (first cluster, bytes)
/// and the up-case table (first cluster, the table).
fn root_entries(root: &mut [u8], label: &str, bitmap: (u32, u64), table: (u32, &[u8])) {
    let units = label_units(label);
    root[0] = 0x83;
    root[1] = units.len() as u8;
    for (i, u) in units.iter().enumerate() {
        put(root, 2 + i * 2, &u.to_le_bytes());
    }
    root[32] = 0x81;
    put(root, 52, &bitmap.0.to_le_bytes());
    put(root, 56, &bitmap.1.to_le_bytes());
    root[64] = 0x82;
    put(root, 68, &table_checksum(table.1).to_le_bytes());
    put(root, 84, &table.0.to_le_bytes());
    put(root, 88, &(table.1.len() as u64).to_le_bytes());
}

/// Writes an empty exFAT file system named `label` on `drive` (`size` bytes).
pub fn format<D: Write + Seek>(
    drive: &mut D,
    size: u64,
    label: &str,
    serial: u32,
) -> Result<(), FormatError> {
    let mut geo = Geometry::of(size)?;
    let cluster = geo.cluster_bytes();
    let bitmap_len = u64::from(geo.clusters).div_ceil(8);
    let table = upcase();
    let bitmap_clusters = clusters_for(bitmap_len, cluster);
    let table_clusters = clusters_for(table.len() as u64, cluster);
    let (bitmap_at, table_at) = (2u32, 2 + bitmap_clusters);
    geo.root = table_at + table_clusters;
    let used = geo.root - 2 + 1;
    let fat = fat_of(
        geo.root,
        &[
            (bitmap_at, bitmap_clusters),
            (table_at, table_clusters),
            (geo.root, 1),
        ],
    );
    let mut bitmap = vec![0u8; (bitmap_clusters as u64 * cluster) as usize];
    for c in 0..used {
        bitmap[(c / 8) as usize] |= 1 << (c % 8);
    }
    let mut root = vec![0u8; cluster as usize];
    root_entries(
        &mut root,
        label,
        (bitmap_at, bitmap_len),
        (table_at, &table),
    );
    let boot = boot_region(&geo, serial);
    let mut write = |at: u64, bytes: &[u8]| -> Result<(), FormatError> {
        drive
            .seek(SeekFrom::Start(at))
            .map_err(|_| FormatError::Io)?;
        drive.write_all(bytes).map_err(|_| FormatError::Io)
    };
    write(FAT_OFFSET * SECTOR, &fat)?;
    write(geo.at(bitmap_at), &bitmap)?;
    let mut table_bytes = table;
    table_bytes.resize((table_clusters as u64 * cluster) as usize, 0);
    write(geo.at(table_at), &table_bytes)?;
    write(geo.at(geo.root), &root)?;
    // the boot regions last: a drive pulled out half-way is not taken for a good exFAT
    write(12 * SECTOR, &boot)?;
    write(0, &boot)?;
    drive.flush().map_err(|_| FormatError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksums_follow_the_specification() {
        // the up-case table maps a–z to A–Z and leaves the rest
        let t = upcase();
        assert_eq!(&t[..4], &[0xFF, 0xFF, 0x61, 0]);
        assert_eq!(u16::from_le_bytes([t[4], t[5]]), u16::from(b'A'));
        // a region of zeros sums to zero, one byte at 0 gives that byte
        assert_eq!(boot_checksum(&[0u8; 512]), 0);
        let mut one = [0u8; 512];
        one[0] = 7;
        // 511 bytes follow, three of them left out: 508 turns
        assert_eq!(boot_checksum(&one), 7u32.rotate_right(508));
        // the left-out bytes do not count
        one = [0u8; 512];
        one[112] = 99;
        assert_eq!(boot_checksum(&one), 0);
    }

    #[test]
    fn cluster_sizes_and_labels() {
        assert_eq!(cluster_shift(64 << 20), 3);
        assert_eq!(cluster_shift(16 << 30), 6);
        assert_eq!(cluster_shift(128 << 30), 8);
        assert_eq!(label_units(" صور الرحلة إلى حلب ").len(), MAX_LABEL);
    }
}
