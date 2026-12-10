//! Target `exfat`: `drivers/kernel/exfat` opens a volume and walks it as the kernel's `/media` does.

use crate::image::{self, read_at};
use std::sync::OnceLock;
use ultar_exfat::{Disk, ExFat, Node};

/// Largest volume.
pub const MAX: usize = 4 << 20;

struct Mem(Vec<u8>);

impl Disk for Mem {
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> bool {
        read_at(&self.0, offset, buf)
    }
}

const SECTOR: usize = 512;
const CLUSTER: usize = 1024;
const FAT_AT: usize = 4 * SECTOR;
const HEAP_AT: usize = 8 * SECTOR;
const CLUSTERS: usize = 64;

fn at(cluster: usize) -> usize {
    HEAP_AT + (cluster - 2) * CLUSTER
}

/// The entry set of one file: file entry, stream entry, name entries.
fn set(name: &str, dir: bool, first: u32, size: u64, contiguous: bool) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().collect();
    let mut out = vec![0u8; 64];
    out[0] = 0x85;
    out[1] = 1 + units.len().div_ceil(15) as u8;
    out[4] = if dir { 0x10 } else { 0x20 };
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

/// A small volume (as in the crate's tests): a label, a file, a folder with a file in a chain
/// through the table and one in contiguous clusters.
fn build() -> Vec<u8> {
    let mut v = vec![0u8; HEAP_AT + CLUSTERS * CLUSTER];
    v[3..11].copy_from_slice(b"EXFAT   ");
    let sectors = (v.len() / SECTOR) as u64;
    v[72..80].copy_from_slice(&sectors.to_le_bytes());
    for (o, x) in [(80, 4u32), (84, 4), (88, 8), (92, CLUSTERS as u32), (96, 2)] {
        v[o..o + 4].copy_from_slice(&x.to_le_bytes());
    }
    v[108] = 9;
    v[109] = 1;
    v[510] = 0x55;
    v[511] = 0xAA;
    for (cluster, next) in [
        (2, u32::MAX),
        (3, u32::MAX),
        (4, u32::MAX),
        (5, 9),
        (9, 6),
        (6, u32::MAX),
    ] {
        let p = FAT_AT + cluster * 4;
        v[p..p + 4].copy_from_slice(&next.to_le_bytes());
    }
    let mut root = vec![0x83, 5];
    root.extend("DATEN".encode_utf16().flat_map(u16::to_le_bytes));
    root.resize(32, 0);
    root.extend(set("hello.txt", false, 3, 5, false));
    root.extend(set("folder", true, 4, CLUSTER as u64, false));
    v[at(2)..at(2) + root.len()].copy_from_slice(&root);
    v[at(3)..at(3) + 5].copy_from_slice(b"hello");
    let mut folder = set(
        "a long name that needs two name entries.bin",
        false,
        5,
        2500,
        false,
    );
    folder.extend(set("run.dat", false, 10, 1500, true));
    v[at(4)..at(4) + folder.len()].copy_from_slice(&folder);
    for (i, c) in [5usize, 9, 6, 10, 11].into_iter().enumerate() {
        v[at(c)..at(c) + CLUSTER].fill(b'a' + i as u8);
    }
    v
}

/// The base volume.
pub fn base() -> &'static [u8] {
    static BASE: OnceLock<Vec<u8>> = OnceLock::new();
    BASE.get_or_init(build)
}

/// The seeds: the base unchanged, the base as patches over zeros.
pub fn seeds() -> Vec<Vec<u8>> {
    vec![image::unchanged(0), image::encode(0, base())]
}

fn read_file(fs: &ExFat, disk: &mut Mem, file: &Node) {
    let mut buf = vec![0u8; 3000];
    let mut offset = 0u64;
    for _ in 0..8 {
        match fs.read(disk, file, offset, &mut buf) {
            Ok(n) if n > 0 => {
                assert!(n <= buf.len(), "read more than asked");
                offset += n as u64;
            }
            _ => break,
        }
    }
    let _ = fs.read(disk, file, file.size.saturating_sub(1), &mut buf);
}

/// Opens the volume, lists every folder (bounded), reads every file and looks every path up.
pub fn run(data: &[u8]) {
    let mut disk = Mem(image::decode(data, base(), MAX).bytes);
    let Ok(fs) = ExFat::open(&mut disk) else {
        return;
    };
    let _ = (fs.cluster_size(), fs.sector_size());
    let mut folders = vec![(fs.root(), String::new(), 0)];
    let mut budget = 32;
    while let Some((dir, path, depth)) = folders.pop() {
        budget -= 1;
        if budget == 0 {
            break;
        }
        let Ok((entries, _label)) = fs.list(&mut disk, &dir) else {
            continue;
        };
        for e in entries.iter().take(32) {
            let _ = e.modified_parts();
            let p = format!("{path}/{}", e.name);
            if e.dir && depth < 8 {
                folders.push((e.clone(), p.clone(), depth + 1));
            } else if !e.dir {
                read_file(&fs, &mut disk, e);
            }
            let _ = fs.lookup(&mut disk, &p);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_base_volume_opens_and_lists() {
        let mut disk = super::Mem(super::base().to_vec());
        let fs = super::ExFat::open(&mut disk).unwrap();
        let (entries, label) = fs.list(&mut disk, &fs.root()).unwrap();
        assert_eq!(label.as_deref(), Some("DATEN"));
        assert_eq!(entries.len(), 2);
        assert!(fs.lookup(&mut disk, "folder/run.dat").is_ok());
        for s in super::seeds() {
            super::run(&s);
        }
    }
}
