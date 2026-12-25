//! The label of a file system, read from its bytes: ext4 and FAT keep it in the first 2 KiB
//! ([`identify`]), exFAT in its root folder, NTFS in the file `$Volume`. Everything read is
//! somebody else's data: every number is checked and every read is bounded; what does not fit gives
//! no label.

use crate::block::{identify, FsKind};
use std::fs::File;
use std::os::unix::fs::FileExt;

/// Most characters of a label.
const MAX: usize = 64;
/// Most bytes of the exFAT root folder that are looked through (the label is one of its first
/// entries).
const ROOT: usize = 32 << 10;

/// Reads bytes at a place of the partition; `false`: not there.
type Read<'a> = dyn FnMut(u64, &mut [u8]) -> bool + 'a;

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from(u32_at(b, at)) | u64::from(u32_at(b, at + 4)) << 32
}

/// UTF-16 as a label: without control characters, at most [`MAX`] characters.
fn text(units: impl Iterator<Item = u16>) -> String {
    let chars = char::decode_utf16(units).map(|c| c.unwrap_or('\u{FFFD}'));
    let kept: String = chars.filter(|c| !c.is_control()).take(MAX).collect();
    kept.trim().to_owned()
}

fn units(b: &[u8]) -> impl Iterator<Item = u16> + '_ {
    b.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]]))
}

/// exFAT: entry 0x83 of the root folder – the number of characters, then the characters.
fn exfat(read: &mut Read<'_>, boot: &[u8]) -> Option<String> {
    let (sector, cluster) = (u32::from(boot[108]), u32::from(boot[109]));
    if !(9..=12).contains(&sector) || cluster > 25 - sector {
        return None;
    }
    let heap = u64::from(u32_at(boot, 88)) << sector;
    let first = u64::from(u32_at(boot, 96)).checked_sub(2)?;
    let size = ROOT.min(1 << (sector + cluster));
    let mut folder = vec![0u8; size];
    if !read(heap.checked_add(first << (sector + cluster))?, &mut folder) {
        return None;
    }
    let used = folder.chunks_exact(32).take_while(|e| e[0] != 0);
    let entry = used.into_iter().find(|e| e[0] == 0x83)?;
    let len = usize::from(entry[1]).min(11);
    Some(text(units(&entry[2..2 + len * 2])))
}

/// NTFS: record 3 of the master file table (`$Volume`), its attribute 0x60 (`$VOLUME_NAME`, always
/// in the record).
fn ntfs(read: &mut Read<'_>, boot: &[u8]) -> Option<String> {
    let sector = usize::from(u16_at(boot, 11));
    if !matches!(sector, 512 | 1024 | 2048 | 4096) {
        return None;
    }
    // more than 128 sectors in a cluster are written as a negative power of two
    let cluster = match boot[13] {
        n @ 1..=128 => u64::from(n) * sector as u64,
        n @ 244..=255 => (1u64 << (256 - u32::from(n))) * sector as u64,
        _ => return None,
    };
    let record = match boot[64] as i8 {
        n @ 1..=16 => n as u64 * cluster,
        n @ -16..=-9 => 1 << -n,
        _ => return None,
    };
    if !(1024..=65_536).contains(&record) {
        return None;
    }
    let table = u64_at(boot, 48).checked_mul(cluster)?;
    let mut r = vec![0u8; record as usize];
    if !read(table.checked_add(3 * record)?, &mut r) || &r[..4] != b"FILE" {
        return None;
    }
    // the last two bytes of every 512 were replaced by a check number; the real ones stand in the
    // record's head
    let (fix, count) = (usize::from(u16_at(&r, 4)), usize::from(u16_at(&r, 6)));
    if fix + count * 2 > 512 || count < 1 || (count - 1) * 512 > r.len() {
        return None;
    }
    for i in 1..count {
        let end = i * 512 - 2;
        if r[end..end + 2] != r[fix..fix + 2] {
            return None;
        }
        r.copy_within(fix + i * 2..fix + i * 2 + 2, end);
    }
    let mut at = usize::from(u16_at(&r, 20));
    while at + 24 <= r.len() && u32_at(&r, at) != u32::MAX {
        let len = u32_at(&r, at + 4) as usize;
        if u32_at(&r, at) == 0x60 && r[at + 8] == 0 {
            let start = at + usize::from(u16_at(&r, at + 20));
            let bytes = u32_at(&r, at + 16) as usize;
            return Some(text(units(r.get(start..start.checked_add(bytes)?)?)));
        }
        if len < 24 {
            return None;
        }
        at += len;
    }
    None
}

/// The file system on what `read` reads, and its label (empty: it has none).
pub fn of(read: &mut Read<'_>) -> Option<(FsKind, String)> {
    let mut head = [0u8; 2048];
    if !read(0, &mut head) {
        return None;
    }
    let (kind, label) = identify(&head)?;
    let label = match kind {
        FsKind::Exfat => exfat(read, &head).unwrap_or_default(),
        FsKind::Ntfs => ntfs(read, &head).unwrap_or_default(),
        // (what `mkfs.fat` writes when nobody names the drive)
        FsKind::Vfat if label == "NO NAME" => String::new(),
        FsKind::Vfat | FsKind::Ext4 => text(label.encode_utf16()),
    };
    Some((kind, label))
}

/// The file system of the partition behind `node`, and its label.
pub fn of_node(node: &File) -> Option<(FsKind, String)> {
    of(&mut |at, buf| node.read_exact_at(buf, at).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(image: &[u8]) -> Option<(FsKind, String)> {
        of(&mut |at, buf| {
            let from = image.get(at as usize..).unwrap_or(&[]);
            let there = from.len() >= buf.len();
            if there {
                buf.copy_from_slice(&from[..buf.len()]);
            }
            there
        })
    }

    fn put16(b: &mut [u8], at: usize, s: &str) {
        for (i, u) in s.encode_utf16().enumerate() {
            b[at + i * 2..at + i * 2 + 2].copy_from_slice(&u.to_le_bytes());
        }
    }

    /// An exFAT volume: 512-byte sectors, clusters of 4 KiB, the heap at sector 64, the root folder
    /// in cluster 5.
    fn exfat_image(name: &str) -> Vec<u8> {
        let mut b = vec![0u8; 1 << 17];
        b[3..11].copy_from_slice(b"EXFAT   ");
        (b[108], b[109]) = (9, 3);
        b[88..92].copy_from_slice(&64u32.to_le_bytes());
        b[96..100].copy_from_slice(&5u32.to_le_bytes());
        let root = 64 * 512 + 3 * 4096;
        b[root] = 0x81; // the allocation bitmap comes first
        b[root + 32] = 0x83;
        b[root + 33] = name.encode_utf16().count() as u8;
        put16(&mut b, root + 34, name);
        b
    }

    /// An NTFS volume: 512-byte sectors, clusters of 4 KiB, records of 1 KiB, the file table in
    /// cluster 4.
    fn ntfs_image(name: &str) -> Vec<u8> {
        let mut b = vec![0u8; 1 << 17];
        b[3..11].copy_from_slice(b"NTFS    ");
        b[11..13].copy_from_slice(&512u16.to_le_bytes());
        b[13] = 8;
        b[48..56].copy_from_slice(&4u64.to_le_bytes());
        b[64] = 0xF6; // 2^10
        let r = 4 * 4096 + 3 * 1024;
        b[r..r + 4].copy_from_slice(b"FILE");
        b[r + 4..r + 6].copy_from_slice(&48u16.to_le_bytes());
        b[r + 6..r + 8].copy_from_slice(&3u16.to_le_bytes());
        b[r + 20..r + 22].copy_from_slice(&56u16.to_le_bytes());
        // an attribute before it (standard information), then the name
        let mut at = r + 56;
        b[at] = 0x10;
        b[at + 4..at + 8].copy_from_slice(&96u32.to_le_bytes());
        at += 96;
        let bytes = name.encode_utf16().count() * 2;
        b[at] = 0x60;
        b[at + 4..at + 8].copy_from_slice(&((24 + bytes) as u32).to_le_bytes());
        b[at + 16..at + 20].copy_from_slice(&(bytes as u32).to_le_bytes());
        b[at + 20..at + 22].copy_from_slice(&24u16.to_le_bytes());
        put16(&mut b, at + 24, name);
        // the check numbers at the ends of the two sectors
        b[r + 48..r + 50].copy_from_slice(&[7, 0]);
        for i in 1..3 {
            let end = r + i * 512 - 2;
            let real = [b[end], b[end + 1]];
            b[r + 48 + i * 2..r + 50 + i * 2].copy_from_slice(&real);
            b[end..end + 2].copy_from_slice(&[7, 0]);
        }
        b
    }

    #[test]
    fn labels_of_exfat_and_ntfs_are_read() {
        let name = "صور الرحلة";
        assert_eq!(
            label(&exfat_image(name)),
            Some((FsKind::Exfat, name.into()))
        );
        let long = "Daten ".repeat(40);
        let kept = label(&ntfs_image(&long)).unwrap();
        assert_eq!((kept.0, kept.1.chars().count()), (FsKind::Ntfs, MAX));
        assert_eq!(label(&ntfs_image("Windows")).unwrap().1, "Windows");
        // without a name there is none
        assert_eq!(
            label(&exfat_image("")),
            Some((FsKind::Exfat, String::new()))
        );
        assert_eq!(label(&ntfs_image("")), Some((FsKind::Ntfs, String::new())));
    }

    #[test]
    fn foreign_bytes_give_no_label_and_never_a_panic() {
        // a torn record (the check number does not fit) names nothing
        let mut torn = ntfs_image("Windows");
        torn[4 * 4096 + 3 * 1024 + 510] ^= 1;
        assert_eq!(label(&torn), Some((FsKind::Ntfs, String::new())));
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        for image in [exfat_image("ABC"), ntfs_image("ABC")] {
            for _ in 0..20_000 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let mut b = image.clone();
                let at =
                    [seed as usize % 128, 19_456 + seed as usize % 1100][(seed >> 40) as usize % 2];
                b[at] = (seed >> 32) as u8;
                let _ = label(&b);
            }
        }
        assert_eq!(label(&[0; 100]), None);
    }

    #[test]
    fn the_name_mkfs_gives_a_nameless_drive_is_none() {
        let mut b = vec![0u8; 4096];
        b[510..512].copy_from_slice(&[0x55, 0xAA]);
        b[82..87].copy_from_slice(b"FAT32");
        b[71..82].copy_from_slice(b"NO NAME    ");
        assert_eq!(label(&b), Some((FsKind::Vfat, String::new())));
        b[71..82].copy_from_slice(b"STICK      ");
        assert_eq!(label(&b).unwrap().1, "STICK");
    }
}
