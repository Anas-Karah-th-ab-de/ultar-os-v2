//! Target `ntfs`: `drivers/kernel/ntfs` (and the vendored `ntfs` crate under it) opens a volume and
//! walks it as the kernel's `/media` does. The base volume is the crate's test volume
//! (`drivers/kernel/ntfs/testdata/testfs1`, made with mkntfs).

use crate::image::{self, read_at};
use ultar_ntfs::{Disk, Volume};

/// Largest volume.
pub const MAX: usize = 4 << 20;

/// The base volume.
pub const BASE: &[u8] = include_bytes!("../../../drivers/kernel/ntfs/testdata/testfs1");

struct Mem(Vec<u8>);

impl Disk for Mem {
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> bool {
        read_at(&self.0, offset, buf)
    }
    fn size(&self) -> u64 {
        self.0.len() as u64
    }
}

/// The seeds: the volume unchanged, and with a changed boot sector, MFT record and index entry.
pub fn seeds() -> Vec<Vec<u8>> {
    let mut seeds = vec![image::unchanged(0)];
    for (at, bytes) in [
        (0x0Bu32, &[0x00u8, 0x04][..]),
        (0x4000 + 0x30, &[0xFF; 4][..]),
        (0x86C00 + 0x58, &[0x7F; 8][..]),
    ] {
        let mut s = image::unchanged(0);
        s.extend_from_slice(&at.to_le_bytes());
        s.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        s.extend_from_slice(bytes);
        seeds.push(s);
    }
    seeds
}

/// Opens the volume, reads its label, lists folders (bounded), reads and stats every file.
pub fn run(data: &[u8]) {
    let mut disk = Mem(image::decode(data, BASE, MAX).bytes);
    let Ok(fs) = Volume::open(&mut disk) else {
        return;
    };
    let _ = fs.label(&mut disk);
    let mut folders = vec![(String::new(), 0)];
    let mut budget = 16;
    let mut buf = vec![0u8; 4096];
    while let Some((path, depth)) = folders.pop() {
        budget -= 1;
        if budget == 0 {
            break;
        }
        let Ok(entries) = fs.list(&mut disk, &path) else {
            continue;
        };
        for e in entries.iter().take(24) {
            let p = format!("{path}/{}", e.name);
            let _ = fs.stat(&mut disk, &p);
            if e.dir && depth < 6 {
                folders.push((p, depth + 1));
            } else if !e.dir {
                for offset in [0, e.size.saturating_sub(10), e.size / 2] {
                    if let Ok(n) = fs.read(&mut disk, &p, offset, &mut buf) {
                        assert!(n <= buf.len(), "read more than asked");
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_base_volume_opens_and_the_seeds_run() {
        let mut disk = super::Mem(super::BASE.to_vec());
        let fs = super::Volume::open(&mut disk).unwrap();
        assert_eq!(fs.list(&mut disk, "").unwrap().len(), 5);
        for s in super::seeds() {
            super::run(&s);
        }
    }
}
