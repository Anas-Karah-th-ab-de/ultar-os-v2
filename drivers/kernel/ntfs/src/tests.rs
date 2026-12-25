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

/// 17 clusters of 4 KiB for a file record: refused before memory is taken for one.
#[test]
fn a_file_record_of_many_clusters_is_refused() {
    struct Longest(Image, usize);
    impl Disk for Longest {
        fn read(&mut self, offset: u64, buf: &mut [u8]) -> bool {
            self.1 = self.1.max(buf.len());
            self.0.read(offset, buf)
        }
        fn size(&self) -> u64 {
            self.0.size()
        }
    }
    let mut disk = Longest(volume(), 0);
    // sectors in a cluster, first cluster of the file table, clusters in a file record
    (disk.0 .0[0x0D], disk.0 .0[0x30], disk.0 .0[0x40]) = (8, 1, 17);
    assert!(matches!(Volume::open(&mut disk), Err(Error::Damaged)));
    assert!(disk.1 <= 4096, "{} bytes in one read", disk.1);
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
        let Ok(entries) = fs.list(&mut disk, &path) else {
            continue;
        };
        for e in entries.iter().take(24) {
            let p = format!("{path}/{}", e.name);
            let _ = fs.stat(&mut disk, &p);
            if e.dir {
                folders.push(p);
            }
        }
    }
}

/// `testdata/gepackt`: made with mkntfs (4 KiB clusters, 64 KiB compression units) and filled
/// through ntfs-3g with `-o compression` into a folder marked compressed – what Windows'
/// "compress contents" writes (LZNT1).
fn packed() -> Image {
    Image(include_bytes!("../testdata/gepackt").to_vec())
}

/// The text the files of `testdata/gepackt` were made of.
fn lines() -> Vec<u8> {
    (0..4000)
        .flat_map(|i| format!("Zeile {i:06}: das ist gut zu packen\n").into_bytes())
        .collect()
}

/// Reads all of `path` in pieces of `step` bytes.
fn read_all(fs: &Volume, disk: &mut Image, path: &str, step: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = vec![0u8; step];
    loop {
        let n = fs.read(disk, path, out.len() as u64, &mut buf).unwrap();
        if n == 0 {
            return out;
        }
        out.extend_from_slice(&buf[..n]);
    }
}

#[test]
fn compressed_files_of_a_windows_volume_are_unpacked() {
    let mut disk = packed();
    let fs = Volume::open(&mut disk).unwrap();
    let text = lines();
    assert_eq!(text.len(), 144_000);
    // whole, and in pieces that cross the 4 KiB chunks and the 64 KiB units at odd places
    for step in [1 << 20, 65_536, 4096, 1000, 7] {
        if step == 7 {
            // byte by byte would be slow: a few spots across unit borders
            for at in [0u64, 4095, 4096, 65_535, 65_536, 143_990] {
                let mut buf = [0u8; 7];
                let n = fs
                    .read(&mut disk, "gepackt/text.txt", at, &mut buf)
                    .unwrap();
                let want = &text[at as usize..(at as usize + 7).min(text.len())];
                assert_eq!(&buf[..n], want, "at {at}");
            }
            continue;
        }
        assert_eq!(
            read_all(&fs, &mut disk, "gepackt/text.txt", step),
            text,
            "{step}"
        );
    }
    // packed units, a unit stored as it is (random bytes do not pack), units of zeros, and
    // the end inside a unit
    let mixed = read_all(&fs, &mut disk, "gepackt/gemischt.bin", 50_000);
    assert_eq!(mixed.len(), 70_000 + 70_000 + 140_000 + 33_333);
    assert_eq!(&mixed[..70_000], &text[..70_000]);
    let fnv = mixed[70_000..140_000]
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
        });
    assert_eq!(fnv, 0x3ebb_a583_c11d_f07e, "the random part");
    assert!(mixed[140_000..280_000].iter().all(|b| *b == 0));
    assert_eq!(&mixed[280_000..], &text[..33_333]);
    // a small file stays resident and is read as it is
    let mut buf = [0u8; 16];
    assert_eq!(fs.read(&mut disk, "gepackt/klein.txt", 0, &mut buf), Ok(5));
    assert_eq!(&buf[..5], b"hallo");
}

/// `testdata/stuecke`: a file of 1000 written pieces with holes between them – its list of runs lies in
/// several file records ($ATTRIBUTE_LIST), the first part in the file's own one. It read as empty.
#[test]
fn a_file_in_many_pieces_is_read_whole() {
    let mut disk = Image(include_bytes!("../testdata/stuecke").to_vec());
    let fs = Volume::open(&mut disk).unwrap();
    let mut want = vec![0u8; 1000 * 1024 + 77];
    for k in 0..1000usize {
        for i in 0..512 {
            want[k * 1024 + i] = (k * 7 + i) as u8;
        }
    }
    let size = want.len() as u64;
    assert_eq!(fs.stat(&mut disk, "stuecke.bin"), Ok((false, size)));
    for step in [1 << 20, 65_536, 5000] {
        let all = read_all(&fs, &mut disk, "stuecke.bin", step);
        assert!(all == want, "{step}: {} bytes", all.len());
    }
    // from any place, also in the last part
    for at in [0, 511, 700_001, size - 78, size - 5] {
        let mut buf = [1u8; 1000];
        let n = fs.read(&mut disk, "stuecke.bin", at, &mut buf).unwrap();
        let end = (at as usize + 1000).min(want.len());
        assert_eq!(&buf[..n], &want[at as usize..end], "at {at}");
    }
}

/// What Windows reserved but never wrote reads as zeros, not as what the clusters held before.
#[test]
fn bytes_behind_the_written_part_are_zeros() {
    let mut disk = Image(include_bytes!("../testdata/stuecke").to_vec());
    let size = 1000u64 * 1024 + 77;
    // in the attribute's head the written size (999 pieces and a half) follows the size
    let both = [size.to_le_bytes(), (999 * 1024 + 512u64).to_le_bytes()].concat();
    let places: Vec<usize> = (0..disk.0.len() - 16)
        .step_by(8)
        .filter(|&i| disk.0[i..i + 16] == both[..])
        .collect();
    assert!(!places.is_empty());
    for i in places {
        disk.0[i + 8..i + 16].copy_from_slice(&5000u64.to_le_bytes());
    }
    let fs = Volume::open(&mut disk).unwrap();
    let all = read_all(&fs, &mut disk, "stuecke.bin", 3000);
    assert_eq!(all.len() as u64, size);
    assert!(all[4096..4608].iter().any(|b| *b != 0));
    assert!(all[5000..].iter().all(|b| *b == 0));
}

#[test]
fn lznt1_reads_stored_and_packed_chunks_and_refuses_bad_references() {
    // a stored chunk: header 0x3000 | (len - 1) without bit 15
    let mut stored = vec![0x02, 0x30];
    stored.extend_from_slice(b"abc");
    let mut out = [0u8; 8];
    assert_eq!(lznt1(&stored, &mut out), Some(8));
    assert_eq!(&out[..3], b"abc");
    // packed: "abc" then a reference 3 back of 6 bytes -> "abcabcabc"
    // flags 0b1000: three literals, then a token; at pos 3 the length takes 12 bits:
    // distance 3 -> (3 - 1) << 12, length 6 -> 6 - 3
    let token: u16 = (2 << 12) | 3;
    let body = [&[0b1000u8][..], b"abc", &token.to_le_bytes()].concat();
    let mut packed = (0xB000u16 | (body.len() as u16 - 1)).to_le_bytes().to_vec();
    packed.extend_from_slice(&body);
    let mut out = [0u8; 9];
    assert_eq!(lznt1(&packed, &mut out), Some(9));
    assert_eq!(&out, b"abcabcabc");
    // a reference before the chunk's start, and a chunk longer than the input
    let bad = [0x02, 0xB0, 0b1, 0x00, 0x10];
    assert_eq!(lznt1(&bad, &mut [0u8; 16]), None);
    assert_eq!(lznt1(&[0xFF, 0xBF, 0], &mut [0u8; 16]), None);
    // random input never panics and never writes beyond the buffer
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    for _ in 0..2000 {
        let input: Vec<u8> = (0..64)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed as u8
            })
            .collect();
        let _ = lznt1(&input, &mut [0u8; 100]);
    }
}

/// The exponent of the compression unit is a byte of the disk. Of 4 KiB shifted by 52 nothing is
/// left in 64 bits: a unit of no bytes, by which reading divided (in the kernel: a stop when the
/// file is opened). Found by the coverage-guided fuzzer
/// (`tools/fuzz/regressions/ntfs/compression-unit-of-no-bytes`).
#[test]
fn a_compression_unit_of_no_bytes_is_refused() {
    let mut disk = packed();
    // the non-resident data attributes marked as packed, 16 clusters in a unit
    let units: Vec<usize> = disk
        .0
        .windows(35)
        .enumerate()
        .filter(|(_, w)| {
            w[..4] == [0x80, 0, 0, 0] && w[8] == 1 && w[12..14] == [1, 0] && w[34] == 4
        })
        .map(|(at, _)| at + 34)
        .collect();
    assert!(!units.is_empty());
    for exponent in [0u8, 9, 52, 63, 64, 255] {
        for &at in &units {
            disk.0[at] = exponent;
        }
        let fs = Volume::open(&mut disk).unwrap();
        let read = fs.read(&mut disk, "gepackt/text.txt", 0, &mut [0u8; 16]);
        assert!(
            matches!(read, Err(Error::Unsupported)),
            "exponent {exponent}: {read:?}"
        );
    }
}
