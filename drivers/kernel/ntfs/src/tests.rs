//! The reader on a real NTFS volume (`testdata/testfs1`, made with mkntfs) and on damaged ones.

use super::*;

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

    fn size(&self) -> u64 {
        self.0.len() as u64
    }
}

fn volume() -> Image {
    Image(include_bytes!("../testdata/testfs1").to_vec())
}

#[test]
fn folders_and_files_of_a_windows_volume_are_read() {
    let mut disk = volume();
    let fs = Volume::open(&mut disk).unwrap();
    assert_eq!(fs.label(&mut disk).as_deref(), Some("mylabel"));
    let mut root = fs.list(&mut disk, "").unwrap();
    root.sort_by(|a, b| a.name.cmp(&b.name));
    let seen: Vec<_> = root
        .iter()
        .map(|e| (e.name.as_str(), e.dir, e.size))
        .collect();
    assert_eq!(
        seen,
        [
            ("1000-bytes-file", false, 1000),
            ("empty-file", false, 0),
            ("file-with-12345", false, 5),
            ("many_subdirs", true, 0),
            ("sparse-file", false, 500_005),
        ],
        "the volume's own $ files are not listed"
    );
    let mut buf = [0u8; 16];
    assert_eq!(fs.read(&mut disk, "file-with-12345", 0, &mut buf), Ok(5));
    assert_eq!(&buf[..5], b"12345");
    assert_eq!(
        fs.read(&mut disk, "/FILE-WITH-12345", 3, &mut buf),
        Ok(2),
        "case does not count"
    );
    assert_eq!(&buf[..2], b"45");
    assert_eq!(fs.read(&mut disk, "empty-file", 0, &mut buf), Ok(0));
    assert_eq!(fs.stat(&mut disk, "1000-bytes-file"), Ok((false, 1000)));
    assert_eq!(fs.stat(&mut disk, "many_subdirs"), Ok((true, 0)));
}

#[test]
fn large_folders_sparse_files_and_what_is_not_there() {
    let mut disk = volume();
    let fs = Volume::open(&mut disk).unwrap();
    // a folder larger than one index block
    let many = fs.list(&mut disk, "many_subdirs").unwrap();
    assert_eq!(many.len(), 512);
    assert!(many.iter().all(|e| e.dir) && many.iter().any(|e| e.name == "512"));
    assert_eq!(fs.list(&mut disk, "many_subdirs/77"), Ok(Vec::new()));
    // a file that lies in runs on the disk, with a hole that reads as zeros
    let mut all = vec![0xAAu8; 600_000];
    assert_eq!(fs.read(&mut disk, "sparse-file", 0, &mut all), Ok(500_005));
    assert_eq!(&all[..5], b"12345");
    assert!(all[5..500_000].iter().all(|b| *b == 0));
    assert_eq!(&all[500_000..500_005], b"11111");
    let mut tail = [0u8; 10];
    assert_eq!(fs.read(&mut disk, "sparse-file", 500_003, &mut tail), Ok(2));
    assert_eq!(fs.read(&mut disk, "sparse-file", 900_000, &mut tail), Ok(0));
    assert_eq!(fs.stat(&mut disk, "nothing").err(), Some(Error::NotFound));
    assert_eq!(
        fs.list(&mut disk, "empty-file").err(),
        Some(Error::WrongKind)
    );
    assert_eq!(
        fs.read(&mut disk, "many_subdirs", 0, &mut tail).err(),
        Some(Error::WrongKind)
    );
    assert_eq!(
        fs.stat(&mut disk, "empty-file/x").err(),
        Some(Error::WrongKind)
    );
    assert_eq!(
        fs.stat(&mut disk, "$MFT").map(|s| s.0),
        Ok(false),
        "reachable by name, only not listed"
    );
}

#[test]
fn what_is_no_ntfs_volume_is_refused_and_damage_never_panics() {
    assert_eq!(
        Volume::open(&mut Image(vec![0u8; 4096])).err(),
        Some(Error::NotNtfs)
    );
    assert_eq!(
        Volume::open(&mut Image(Vec::new())).err(),
        Some(Error::NotNtfs)
    );
    // a volume cut off behind its start, and volumes with random damage: errors, no panic
    let mut cut = volume();
    cut.0.truncate(64 * 1024);
    if let Ok(fs) = Volume::open(&mut cut) {
        let _ = fs.list(&mut cut, "");
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    for round in 0..400 {
        let mut disk = volume();
        for _ in 0..(4 + round % 150) {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let at = (seed % disk.0.len() as u64) as usize;
            disk.0[at] ^= (seed >> 32) as u8 | 1;
        }
        let Ok(fs) = Volume::open(&mut disk) else {
            continue;
        };
        if let Ok(entries) = fs.list(&mut disk, "") {
            let mut buf = [0u8; 4096];
            for e in entries.iter().take(8) {
                let _ = fs.read(&mut disk, &e.name, 0, &mut buf);
                let _ = fs.list(&mut disk, &e.name);
            }
        }
    }
}

#[test]
fn an_index_root_whose_entries_end_before_they_start_is_an_error() {
    // Found by the coverage-guided fuzzer (tools/fuzz, target `ntfs`): after this change the root
    // folder's index root says its entries start at byte 1 and its used size is 0, so the entry
    // range ran backwards and the vendored crate panicked on the slice.
    let mut disk = volume();
    disk.0[0x5555..0x555d].copy_from_slice(&[0x40, 0, 0, 1, 0, 0, 0, 0]);
    let fs = Volume::open(&mut disk).unwrap();
    assert_eq!(fs.list(&mut disk, "").err(), Some(Error::Damaged));
}

#[test]
fn an_index_subnode_that_leads_back_up_is_an_error_not_a_hang() {
    // Found by the coverage-guided fuzzer (tools/fuzz, target `ntfs`, main run 48773837532):
    // after this change an index entry of a folder names a subnode that leads back to itself, and
    // the vendored crate's search descended forever (timeout). Every walk of an index is now
    // bounded in depth and in nodes read (vendor/ntfs/src/index.rs, "Ultar:").
    let mut disk = volume();
    disk.0.resize(4 << 20, 0);
    disk.0[0x45544..0x45565].copy_from_slice(&[
        0xde, 0xde, 0xde, 0xde, 0xde, 0xde, 0xde, 0xde, 0xde, 0xde, 0xde, 0xde, 0xde, 0x05, 0x41,
        0x12, 0x97, 0x00, 0x40, 0x58, 0x00, 0x05, 0x55, 0x55, 0x55, 0xff, 0x55, 0x01, 0xff, 0x55,
        0x45, 0x40, 0x00,
    ]);
    let fs = Volume::open(&mut disk).unwrap();
    let mut folders = vec![String::new()];
    let mut walked = 0;
    while let Some(path) = folders.pop() {
        walked += 1;
        if walked > 16 {
            break;
        }
        let Ok(entries) = fs.list(&mut disk, &path) else { continue };
        for e in entries.iter().take(24) {
            let p = format!("{path}/{}", e.name);
            let _ = fs.stat(&mut disk, &p);
            if e.dir {
                folders.push(p);
            }
        }
    }
}
