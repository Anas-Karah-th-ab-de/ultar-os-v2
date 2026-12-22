//! A small exFAT volume built by hand, and what a hostile one must not do.

use super::*;
use alloc::vec;

const SECTOR: usize = 512;
const CLUSTER: usize = 1024; // two sectors
const FAT_AT: usize = 4 * SECTOR;
const HEAP_AT: usize = 8 * SECTOR;
const CLUSTERS: u32 = 64;

struct Image(Vec<u8>);

impl Disk for Image {
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> bool {
        let Some(end) = (offset as usize).checked_add(buf.len()) else {
            return false;
        };
        match self.0.get(offset as usize..end) {
            Some(bytes) => {
                buf.copy_from_slice(bytes);
                true
            }
            None => false,
        }
    }
}

fn at(cluster: u32) -> usize {
    HEAP_AT + (cluster as usize - 2) * CLUSTER
}

fn fat(image: &mut [u8], cluster: u32, next: u32) {
    let p = FAT_AT + cluster as usize * 4;
    image[p..p + 4].copy_from_slice(&next.to_le_bytes());
}

/// The three kinds of entries of one file.
fn set(name: &str, dir: bool, first: u32, size: u64, contiguous: bool) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let parts = units.len().div_ceil(15);
    let mut out = vec![0u8; 64];
    out[0] = 0x85;
    out[1] = 1 + parts as u8;
    out[4] = if dir { 0x10 } else { 0x20 };
    // 2026-12-03 14:30:10
    let stamp: u32 = (46 << 25) | (12 << 21) | (3 << 16) | (14 << 11) | (30 << 5) | 5;
    out[12..16].copy_from_slice(&stamp.to_le_bytes());
    out[32] = 0xC0;
    out[33] = if contiguous { 3 } else { 1 };
    out[35] = units.len() as u8;
    out[40..48].copy_from_slice(&size.to_le_bytes());
    out[52..56].copy_from_slice(&first.to_le_bytes());
    out[56..64].copy_from_slice(&size.to_le_bytes());
    for chunk in units.chunks(15) {
        let mut part = vec![0u8; 32];
        part[0] = 0xC1;
        for (i, unit) in chunk.iter().enumerate() {
            part[2 + i * 2..4 + i * 2].copy_from_slice(&unit.to_le_bytes());
        }
        out.extend(part);
    }
    out
}

/// Root (cluster 2): label "DATEN", `hello.txt` (cluster 3, 5 bytes), the folder `صور`
/// (cluster 4) with `long name ….bin` (clusters 5 → 9 → 6 through the table, 2500 bytes) and
/// `run.dat` (clusters 10, 11 without the table, 1500 bytes), and a deleted file.
fn volume() -> Image {
    let mut image = vec![0u8; HEAP_AT + CLUSTERS as usize * CLUSTER];
    image[3..11].copy_from_slice(b"EXFAT   ");
    let sectors = (image.len() / SECTOR) as u64;
    image[72..80].copy_from_slice(&sectors.to_le_bytes());
    image[80..84].copy_from_slice(&4u32.to_le_bytes());
    image[84..88].copy_from_slice(&4u32.to_le_bytes());
    image[88..92].copy_from_slice(&8u32.to_le_bytes());
    image[92..96].copy_from_slice(&CLUSTERS.to_le_bytes());
    image[96..100].copy_from_slice(&2u32.to_le_bytes());
    image[108] = 9;
    image[109] = 1;
    image[510] = 0x55;
    image[511] = 0xAA;
    for (cluster, next) in [
        (2, u32::MAX),
        (3, u32::MAX),
        (4, u32::MAX),
        (5, 9),
        (9, 6),
        (6, u32::MAX),
    ] {
        fat(&mut image, cluster, next);
    }
    let mut root = vec![0u8; 32];
    root[0] = 0x83;
    root[1] = 5;
    for (i, unit) in "DATEN".encode_utf16().enumerate() {
        root[2 + i * 2..4 + i * 2].copy_from_slice(&unit.to_le_bytes());
    }
    let mut deleted = set("gone.txt", false, 3, 5, false);
    for entry in deleted.chunks_mut(32) {
        entry[0] &= 0x7F;
    }
    root.extend(deleted);
    root.extend(set("hello.txt", false, 3, 5, false));
    root.extend(set("صور", true, 4, CLUSTER as u64, false));
    image[at(2)..at(2) + root.len()].copy_from_slice(&root);
    image[at(3)..at(3) + 5].copy_from_slice(b"hello");
    let long = "long name that needs more than one name entry.bin";
    let mut folder = set(long, false, 5, 2500, false);
    folder.extend(set("run.dat", false, 10, 1500, true));
    image[at(4)..at(4) + folder.len()].copy_from_slice(&folder);
    for (i, cluster) in [5u32, 9, 6].into_iter().enumerate() {
        image[at(cluster)..at(cluster) + CLUSTER].fill(b'a' + i as u8);
    }
    image[at(10)..at(10) + CLUSTER].fill(b'x');
    image[at(11)..at(11) + CLUSTER].fill(b'y');
    Image(image)
}

#[test]
fn folders_and_files_of_a_volume_are_read() {
    let mut disk = volume();
    let fs = ExFat::open(&mut disk).unwrap();
    assert_eq!((fs.sector_size(), fs.cluster_size()), (512, 1024));
    let (root, label) = fs.list(&mut disk, &fs.root()).unwrap();
    assert_eq!(label.as_deref(), Some("DATEN"));
    let names: Vec<_> = root
        .iter()
        .map(|n| (n.name.as_str(), n.dir, n.size))
        .collect();
    assert_eq!(
        names,
        [("hello.txt", false, 5), ("صور", true, 1024)],
        "the deleted file is gone"
    );
    assert_eq!(root[0].modified_parts(), (2026, 12, 3, 14, 30, 10));
    let mut buf = [0u8; 16];
    assert_eq!(fs.read(&mut disk, &root[0], 0, &mut buf), Ok(5));
    assert_eq!(&buf[..5], b"hello");
    assert_eq!(fs.read(&mut disk, &root[0], 5, &mut buf), Ok(0));
    assert_eq!(
        fs.read(&mut disk, &root[1], 0, &mut buf),
        Err(Error::WrongKind)
    );
}

#[test]
fn chains_through_the_table_and_runs_without_it() {
    let mut disk = volume();
    let fs = ExFat::open(&mut disk).unwrap();
    // names are found without regard to case, also the Arabic folder
    let long = fs
        .lookup(
            &mut disk,
            "/صور/LONG NAME that needs more than one name entry.BIN",
        )
        .unwrap();
    assert_eq!(long.size, 2500);
    let mut all = vec![0u8; 4000];
    assert_eq!(fs.read(&mut disk, &long, 0, &mut all), Ok(2500));
    assert!(all[..1024].iter().all(|b| *b == b'a'));
    assert!(
        all[1024..2048].iter().all(|b| *b == b'b'),
        "the table says 5 → 9"
    );
    assert!(all[2048..2500].iter().all(|b| *b == b'c'));
    let mut mid = [0u8; 100];
    assert_eq!(fs.read(&mut disk, &long, 2000, &mut mid), Ok(100));
    assert_eq!((mid[47], mid[48]), (b'b', b'c'));
    let run = fs.lookup(&mut disk, "صور/run.dat").unwrap();
    let mut data = vec![0u8; 1500];
    assert_eq!(fs.read(&mut disk, &run, 0, &mut data), Ok(1500));
    assert!(data[..1024].iter().all(|b| *b == b'x') && data[1024..].iter().all(|b| *b == b'y'));
    assert_eq!(fs.lookup(&mut disk, "nothing").err(), Some(Error::NotFound));
    assert_eq!(
        fs.lookup(&mut disk, "hello.txt/x").err(),
        Some(Error::WrongKind)
    );
    assert_eq!(fs.lookup(&mut disk, "").map(|n| n.dir), Ok(true));
}

#[test]
fn a_hostile_volume_is_refused_and_never_runs_in_circles() {
    assert_eq!(
        ExFat::open(&mut Image(vec![0u8; 4096])).err(),
        Some(Error::NotExfat)
    );
    assert_eq!(
        ExFat::open(&mut Image(vec![0u8; 100])).err(),
        Some(Error::Io)
    );
    // sizes that point outside the volume
    for (field, value) in [(92usize, 1_000_000u32), (88, 3), (96, 9999), (84, 0)] {
        let mut disk = volume();
        disk.0[field..field + 4].copy_from_slice(&value.to_le_bytes());
        assert_eq!(
            ExFat::open(&mut disk).err(),
            Some(Error::Damaged),
            "field {field}"
        );
    }
    let mut disk = volume();
    disk.0[108] = 30;
    assert_eq!(ExFat::open(&mut disk).err(), Some(Error::Damaged));
    // a chain in a circle, and one that leaves the volume
    let mut disk = volume();
    fat(&mut disk.0, 6, 5);
    let fs = ExFat::open(&mut disk).unwrap();
    let mut long = fs
        .lookup(&mut disk, "صور")
        .and_then(|d| fs.list(&mut disk, &d))
        .unwrap()
        .0
        .remove(0);
    long.size = u64::MAX / 2;
    long.valid = long.size;
    let mut buf = vec![0u8; 1024];
    assert_eq!(
        fs.read(&mut disk, &long, 1 << 40, &mut buf),
        Err(Error::Damaged)
    );
    fat(&mut disk.0, 2, 2);
    assert_eq!(
        fs.list(&mut disk, &fs.root()).err(),
        Some(Error::Damaged),
        "the root in a circle"
    );
    fat(&mut disk.0, 2, 4000);
    assert_eq!(fs.list(&mut disk, &fs.root()).err(), Some(Error::Damaged));
}

#[test]
fn random_folders_never_panic() {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut disk = volume();
    let fs = ExFat::open(&mut disk).unwrap();
    for _ in 0..400 {
        for byte in &mut disk.0[at(2)..at(2) + CLUSTER] {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            // mostly entry types that mean something
            *byte = match seed % 7 {
                0 => 0x85,
                1 => 0xC0,
                2 => 0xC1,
                3 => 0x83,
                _ => seed as u8,
            };
        }
        if let Ok((nodes, _)) = fs.list(&mut disk, &fs.root()) {
            for node in nodes.iter().take(8) {
                let mut buf = [0u8; 64];
                let _ = fs.read(&mut disk, node, 0, &mut buf);
                let _ = fs.list(&mut disk, node);
            }
        }
    }
}

#[test]
fn the_free_space_comes_from_the_percent_in_use() {
    let mut disk = volume();
    disk.0[112] = 25;
    let fs = ExFat::open(&mut disk).unwrap();
    let (cluster, clusters, free) = fs.space();
    assert_eq!((cluster, clusters), (CLUSTER as u64, u64::from(CLUSTERS)));
    assert_eq!(free, u64::from(CLUSTERS) * 75 / 100);
    // not known (0xff): nothing claimed free
    let mut disk = volume();
    disk.0[112] = 0xff;
    assert_eq!(ExFat::open(&mut disk).unwrap().space().2, 0);
}
