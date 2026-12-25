//! Power cut while an ext4 file system grows into its larger partition (OFFEN-PLAN 9.9c, 9.13):
//! after every write, and with any part of what was written since the last flush lost,
//! `growth::finish` leaves a file system `e2fsck` finds nothing wrong with and that holds its
//! files. On image files of this test only; skipped where e2fsprogs is missing.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::io::Result as IoResult;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use ultar_volumed::growth::{finish, grow, ready, size_of, unfinished, Place};
use ultar_volumed::table::Disk;

const MIB: u64 = 1 << 20;
/// Where the partition begins on the disk of this test; the image holds the partition only.
const START: u64 = 3 * MIB;
const OLD: u64 = 200 * MIB;
const NEW: u64 = 392 * MIB;
const PLACE: Place = Place {
    start: START,
    size: NEW,
};

type Sectors = BTreeMap<u64, [u8; 512]>;

/// What was asked of the disk, in order.
#[derive(Clone, PartialEq)]
enum Asked {
    Write(u64, Vec<u8>),
    Flush,
}

/// The image as it was made, with everything written since kept in memory.
struct Noted<'a> {
    image: &'a std::fs::File,
    new: Sectors,
    asked: Vec<Asked>,
}

impl<'a> Noted<'a> {
    fn new(image: &'a std::fs::File, new: Sectors) -> Noted<'a> {
        let asked = Vec::new();
        Noted { image, new, asked }
    }
}

fn put(new: &mut Sectors, at: u64, data: &[u8]) {
    for (i, sector) in data.chunks(512).enumerate() {
        new.insert(at / 512 + i as u64, sector.try_into().unwrap());
    }
}

impl Disk for Noted<'_> {
    fn read(&self, at: u64, buf: &mut [u8]) -> IoResult<()> {
        let at = at.checked_sub(START).unwrap();
        self.image.read_exact_at(buf, at)?;
        for (i, sector) in buf.chunks_mut(512).enumerate() {
            if let Some(new) = self.new.get(&(at / 512 + i as u64)) {
                sector.copy_from_slice(&new[..sector.len()]);
            }
        }
        Ok(())
    }
    fn write(&mut self, at: u64, data: &[u8]) -> IoResult<()> {
        let at = at.checked_sub(START).unwrap();
        assert!(at + data.len() as u64 <= NEW, "outside the partition");
        put(&mut self.new, at, data);
        self.asked.push(Asked::Write(at, data.to_vec()));
        Ok(())
    }
    fn flush(&mut self) -> IoResult<()> {
        self.asked.push(Asked::Flush);
        Ok(())
    }
}

struct Image {
    dir: PathBuf,
    file: std::fs::File,
}

impl Drop for Image {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// What `tool` says to the image; no success when it does not end (`e2fsck` 1.47.4 waits for one
/// of its own threads for ever on some of the broken file systems).
fn run(tool: &str, args: &[&str], path: &Path) -> std::process::Output {
    let mut timed = Command::new("timeout");
    timed.args(["-k", "1", "10", tool]).args(args).arg(path);
    timed.output().unwrap()
}

fn big() -> Vec<u8> {
    let mut x = 7u32;
    let next = |_| {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (x >> 16) as u8
    };
    (0..9 * MIB).map(next).collect()
}

/// A file system of `OLD` bytes made by `mke2fs` in an image of `NEW`; `None`: no e2fsprogs here.
fn image(tag: &str, options: &[&str]) -> Option<Image> {
    if Command::new("mke2fs").arg("-V").output().is_err() {
        eprintln!("skipped: no mke2fs");
        return None;
    }
    let dir = std::env::temp_dir().join(format!("growth-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tree/sub")).unwrap();
    std::fs::write(dir.join("tree/brief.txt"), "صورة\n".repeat(900)).unwrap();
    std::fs::write(dir.join("tree/sub/gross.bin"), big()).unwrap();
    let path = dir.join("fs.img");
    let made = Command::new("mke2fs")
        .args(["-q", "-F", "-t", "ext4"])
        .args(options)
        .arg("-d")
        .arg(dir.join("tree"))
        .arg(&path)
        .arg("200M")
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let mut how = std::fs::OpenOptions::new();
    let file = how.read(true).write(true).open(&path).unwrap();
    file.set_len(NEW).unwrap();
    Some(Image { dir, file })
}

impl Image {
    /// What `e2fsck` and `debugfs` say to the image with `new` in it: `Ok` with the size of the
    /// file system when nothing is wrong and both files are whole. The image is as before after.
    fn checked(&self, new: &Sectors) -> Result<u64, String> {
        let mut old = Vec::new();
        for (sector, bytes) in new {
            let mut was = [0; 512];
            self.file.read_exact_at(&mut was, sector * 512).unwrap();
            old.push((sector, was));
            self.file.write_all_at(bytes, sector * 512).unwrap();
        }
        let answer = self.judged();
        for (sector, was) in old {
            self.file.write_all_at(&was, sector * 512).unwrap();
        }
        answer
    }

    fn judged(&self) -> Result<u64, String> {
        let path = self.dir.join("fs.img");
        let fsck = run("e2fsck", &["-fn"], &path);
        if !fsck.status.success() {
            return Err(String::from_utf8_lossy(&fsck.stdout).into_owned());
        }
        for file in ["brief.txt", "sub/gross.bin"] {
            let read = run("debugfs", &["-R", &format!("cat /{file}")], &path);
            let was = std::fs::read(self.dir.join("tree").join(file)).unwrap();
            if read.stdout != was {
                return Err(format!("{file} is not what it was"));
            }
        }
        let mut head = [0; 4096];
        self.file.read_exact_at(&mut head, 0).unwrap();
        size_of(&head).ok_or_else(|| "not to be enlarged again".into())
    }

    /// Everything a growth writes, and the sectors after it.
    fn grown(&self) -> (Vec<Asked>, Sectors) {
        let mut disk = Noted::new(&self.file, Sectors::new());
        assert!(grow(&mut disk, PLACE).unwrap());
        (disk.asked, disk.new)
    }
}

/// Which of the sectors written since the last flush the medium has: every one, none, or some.
struct Losses(u64);

impl Losses {
    fn kept(&mut self, round: usize) -> bool {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        round == 0 || (round > 1 && self.0 & 1 == 1)
    }
}

/// The medium after a power cut behind the first `n` orders, on top of what it had.
fn cut(before: &Sectors, asked: &[Asked], round: usize, losses: &mut Losses) -> Sectors {
    let flushed = asked.iter().rposition(|a| *a == Asked::Flush).unwrap_or(0);
    let mut new = before.clone();
    for (i, order) in asked.iter().enumerate() {
        let Asked::Write(at, data) = order else {
            continue;
        };
        for (k, sector) in data.chunks(512).enumerate() {
            if i < flushed || losses.kept(round) {
                put(&mut new, at + k as u64 * 512, sector);
            }
        }
    }
    new
}

/// Cuts the growth of `image` everywhere; says how often the record had to end it.
fn survives(image: &Image) -> usize {
    assert_eq!(image.checked(&Sectors::new()), Ok(OLD));
    let (asked, all) = image.grown();
    assert_eq!(image.checked(&all), Ok(NEW));
    assert!(!unfinished(&Noted::new(&image.file, all), PLACE));
    let mut losses = Losses(0x2545_F491_4F6C_DD1D);
    let mut ended = 0;
    for n in 0..=asked.len() {
        for round in 0..3 {
            let torn = cut(&Sectors::new(), &asked[..n], round, &mut losses);
            let mut disk = Noted::new(&image.file, torn.clone());
            let open = unfinished(&disk, PLACE);
            assert_eq!(finish(&mut disk, PLACE).unwrap(), open, "{n}/{round}");
            let size = image.checked(&disk.new);
            let size = size.unwrap_or_else(|e| panic!("cut {n}/{round}: {e}"));
            assert!(size == NEW || (size == OLD && !open), "{n}/{round}: {size}");
            assert!(!unfinished(&disk, PLACE));
            if !open {
                continue;
            }
            ended += 1;
            // the power goes once more, in the middle of that
            let half = disk.asked.len() / 2;
            let twice = cut(&torn, &disk.asked[..half], 2, &mut losses);
            let mut disk = Noted::new(&image.file, twice);
            finish(&mut disk, PLACE).unwrap();
            assert_eq!(image.checked(&disk.new), Ok(NEW), "{n}/{round}, twice");
        }
    }
    ended
}

#[test]
fn a_power_cut_costs_nothing_while_a_file_system_grows() {
    let Some(image) = image("std", &[]) else {
        return;
    };
    let ended = survives(&image);
    assert!(ended >= 3, "{ended}");
}

#[test]
fn small_blocks_and_many_groups_too() {
    let Some(image) = image("1k", &["-b", "1024", "-O", "^64bit"]) else {
        return;
    };
    let ended = survives(&image);
    assert!(ended >= 3, "{ended}");
}

/// Counter-check: the same cuts without the record break the file system.
#[test]
fn without_the_record_a_cut_breaks_it() {
    let Some(image) = image("ohne", &[]) else {
        return;
    };
    let (asked, _) = image.grown();
    let mut losses = Losses(0x9E37_79B9_7F4A_7C15);
    let mut broken = 0;
    for n in 0..=asked.len() {
        let torn = cut(&Sectors::new(), &asked[..n], 2, &mut losses);
        broken += usize::from(image.checked(&torn).is_err());
    }
    assert!(broken >= 2, "{broken}");
}

/// What an app wrote into a file – byte for byte a record, at the end of the partition – is not
/// done: the superblock is not the one it names. Nor is it where there is no ext4 at all.
#[test]
fn a_files_content_is_no_record() {
    let Some(image) = image("datei", &[]) else {
        return;
    };
    let (asked, mut all) = image.grown();
    let flush = asked.iter().position(|a| *a == Asked::Flush).unwrap();
    let mut planted = Sectors::new();
    for order in [&asked[flush - 1], &asked[flush + 1]] {
        let Asked::Write(at, data) = order else {
            panic!("the record, then its head");
        };
        put(&mut planted, *at, data);
    }
    let bare = planted.clone();
    // the file system was used since: its superblock counts mounts
    let mut used = all[&2];
    used[0x34] += 1;
    all.insert(2, used);
    planted.extend([(2, used), (3, all[&3])]);
    let path = image.dir.join("leer.img");
    let mut how = std::fs::OpenOptions::new();
    let empty = how.read(true).write(true).create_new(true).open(path);
    let empty = empty.unwrap();
    empty.set_len(NEW).unwrap();
    for new in [planted, bare] {
        let mut disk = Noted::new(&empty, new);
        assert!(!unfinished(&disk, PLACE));
        assert!(!finish(&mut disk, PLACE).unwrap());
        assert!(disk.asked.is_empty(), "nothing was written");
    }
}

/// One that is mounted, or was not unmounted cleanly, has a size and is not ready.
#[test]
fn one_in_use_is_not_ready() {
    let Some(image) = image("benutzt", &[]) else {
        return;
    };
    let mut disk = Noted::new(&image.file, Sectors::new());
    assert!(ready(&disk, START).unwrap());
    let mut sb = [0; 512];
    disk.read(START + 1024, &mut sb).unwrap();
    for (at, bit) in [(0x60, 4), (0x3A, 2)] {
        let mut used = sb;
        used[at] |= bit;
        disk.write(START + 1024, &used).unwrap();
        assert!(!ready(&disk, START).unwrap());
        let mut head = [0; 4096];
        disk.read(START, &mut head).unwrap();
        assert_eq!(size_of(&head), Some(OLD));
        disk.asked.clear();
        assert!(!grow(&mut disk, PLACE).unwrap() && disk.asked.is_empty());
    }
}

#[test]
fn what_cannot_grow_is_left_alone() {
    let Some(image) = image("ohne-resize", &["-O", "^resize_inode"]) else {
        return;
    };
    let mut disk = Noted::new(&image.file, Sectors::new());
    assert!(!grow(&mut disk, PLACE).unwrap());
    assert!(disk.asked.is_empty());
    let mut head = [0; 4096];
    disk.read(START, &mut head).unwrap();
    assert_eq!(size_of(&head), None);
}
