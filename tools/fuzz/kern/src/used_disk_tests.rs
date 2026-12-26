//! A disk that was used before. Where nobody wrote since, there are bytes of its former life, and behind
//! the checksums per block (`crypt.rs`) they cannot be read at all: nothing may depend on them
//! (`ext4/inodes.rs`). Every other test here has a new disk, on which such a place reads as zeros; so an
//! installed device came to its limit first: no new file on `/data` after 32 768 (G1, 25.12.2026).

use crate::driver::TORN;
use crate::writer_tests::{e2fsck, mkfs, on_disk, scratch, ONE};
use crate::Ext4;
use std::path::Path;
use std::process::Command;

/// A group of the file system, as `dumpe2fs` tells it.
#[derive(Default)]
struct Group {
    blocks: u64,
    inodes: u64,
    /// First and last block of its inode table.
    table: (u64, u64),
    /// What its descriptor says was never written: the inode bitmap, the block bitmap.
    missing: [bool; 2],
    /// Inodes at the end of the table nobody ever used.
    unused: u64,
    /// Runs of free blocks.
    free: Vec<(u64, u64)>,
}

/// `a-b` or a single number.
fn run(s: &str) -> (u64, u64) {
    let (a, b) = s.split_once('-').unwrap_or((s, s));
    (a.parse().unwrap(), b.parse().unwrap())
}

/// Block size, inodes per block and the groups of the file system in the image `at`.
fn groups(at: &Path) -> (u64, u64, Vec<Group>) {
    let out = Command::new("dumpe2fs").arg(at).output().unwrap().stdout;
    let text = String::from_utf8_lossy(&out).into_owned();
    let of = |name: &str| {
        let line = text.lines().find_map(|l| l.strip_prefix(name))?;
        line.trim().parse::<u64>().ok()
    };
    let bs = of("Block size:").unwrap();
    // (revision 0 has no other inodes)
    let isize = of("Inode size:").unwrap_or(128);
    let mut all: Vec<Group> = Vec::new();
    for line in text.lines() {
        if line.starts_with("Group ") && line.contains("(Blocks ") {
            all.push(Group {
                missing: ["INODE_UNINIT", "BLOCK_UNINIT"].map(|w| line.contains(w)),
                ..Group::default()
            });
        }
        let Some(g) = all.last_mut() else { continue };
        // "Block bitmap at 260 (+259)", "Free blocks: 1-5, 9"
        let first = |s: &str| run(s.split([' ', ',']).next().unwrap());
        let line = line.trim();
        if let Some(l) = line.strip_prefix("Block bitmap at ") {
            g.blocks = first(l).0;
        } else if let Some(l) = line.strip_prefix("Inode bitmap at ") {
            g.inodes = first(l).0;
        } else if let Some(l) = line.strip_prefix("Inode table at ") {
            g.table = first(l);
        } else if let Some(l) = line.strip_suffix(" unused inodes") {
            g.unused = l.rsplit(' ').next().unwrap().parse().unwrap();
        } else if let Some(l) = line.strip_prefix("Free blocks: ") {
            g.free = l.split(", ").map(run).collect();
        }
    }
    (bs, bs / isize, all)
}

/// The blocks of the image `at` whose content nobody wrote, or does not count any more: bitmaps that are
/// said to be missing, the part of each table no inode of which was ever used, and every free block.
fn never_written(at: &Path) -> Vec<u64> {
    let (_, per, all) = groups(at);
    let mut out = Vec::new();
    for g in all {
        let [inodes, blocks] = g.missing;
        out.extend(inodes.then_some(g.inodes));
        out.extend(blocks.then_some(g.blocks));
        out.extend(g.table.1 + 1 - g.unused / per..=g.table.1);
        out.extend(g.free.iter().flat_map(|(a, b)| *a..=*b));
    }
    out
}

/// Puts the image `at` in as a used disk holds it: other bytes in `blocks`, which cannot be read.
fn put_in(at: &Path, blocks: &[u64]) {
    let mut img = std::fs::read(at).unwrap();
    let bs = groups(at).0;
    for b in blocks {
        img[(b * bs) as usize..((b + 1) * bs) as usize].fill(0xA5);
    }
    crate::set_disk(img);
    let sectors = blocks.iter().flat_map(|b| b * bs / 512..(b + 1) * bs / 512);
    *TORN.lock() = sectors.collect();
}

/// The image `at` as the kernel's disk, one that was used before: whatever a test does then, the kernel
/// must not read a block before it wrote it. Nearly every test of the writer begins here.
pub(crate) fn used_before(at: &Path) {
    put_in(at, &never_written(at));
}

/// Files, folders and links, `n` together, and all of them read back; the folders' names begin with
/// `sort`.
fn fill(fs: &Ext4, sort: &str, n: usize) {
    let folder = |i: usize| format!("{sort}ordner-{}", i / 100);
    let name = |i: usize| format!("{}/{i}", folder(i));
    for i in 0..n {
        let made = match i % 100 {
            0 => fs.mkdir(&folder(i)),
            k if k % 9 == 0 => fs.symlink(&name(i), "../ziel", (0, 0)),
            k if k % 5 == 0 => fs.write_file(&name(i), name(i).as_bytes()),
            _ => fs.write_file(&name(i), b""),
        };
        made.unwrap_or_else(|e| panic!("{i} of {n}: {e}"));
    }
    for i in (0..n).filter(|i| i % 100 != 0) {
        if i % 100 % 9 == 0 {
            assert_eq!(fs.link_at(&name(i)).expect("it is there").0, "../ziel");
            continue;
        }
        let (_, node) = fs.lookup(&name(i)).expect("it is there");
        let text = if i % 5 == 0 { name(i) } else { String::new() };
        assert_eq!(fs.read(&node, 64), text.as_bytes());
    }
}

fn whole(img: &Path) {
    TORN.lock().clear();
    std::fs::write(img, crate::disk()).unwrap();
    e2fsck(img, &["-fn"]);
}

/// Small groups, so that a few hundred files use up the first ones; the tables of the others stay as
/// they are, as after `ultar-ext4grow`.
const INODES: usize = 128;
const LAZY: [&str; 8] = [
    "-b",
    "1024",
    "-g",
    "1024",
    "-N",
    "4096",
    "-E",
    "lazy_itable_init=1",
];

#[test]
fn a_new_group_of_a_used_disk_takes_inodes() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("gebraucht");
    let img = mkfs(&dir, &LAZY, "32M", None);
    let new = groups(&img).2.iter().filter(|g| g.missing[0]).count();
    let never = never_written(&img);
    assert!(new > 20 && never.len() > 20_000, "{new} {}", never.len());
    used_before(&img);
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.open_rw());
    let n = INODES * 12;
    fill(&fs, "", n);
    fs.write_file("gross", &vec![7; (5 << 20) + 300]).unwrap();
    let node = fs.lookup("gross").unwrap().1;
    assert!(fs.read(&node, 6 << 20) == vec![7; (5 << 20) + 300]);
    // given back and taken again: a block of the table that is empty once more
    for i in (200..900).filter(|i| i % 100 != 0) {
        fs.unlink(&format!("ordner-{}/{i}", i / 100)).unwrap();
    }
    for i in 0..700 {
        fs.write_file(&format!("ordner-0/neu-{i}"), b"x").unwrap();
    }
    assert!(fs.settle());
    whole(&img);
    let _ = std::fs::remove_dir_all(dir);
}

/// A block that was in use and cannot be read any more costs its group, or its part of the table,
/// and nothing else.
#[test]
fn a_group_that_cannot_be_read_is_passed_over() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("uebergangen");
    let img = mkfs(&dir, &LAZY[..6], "32M", None);
    on_disk(&img, |fs| {
        fill(fs, "erst-", INODES * 6);
        fs.write_file("erst", &vec![3; 6 << 20]).unwrap();
        // room in each of the groups that are in use
        fs.unlink("erst").unwrap();
        for i in (0..INODES * 6).filter(|i| i % 100 > 2 && i % 7 == 0) {
            fs.unlink(&format!("erst-ordner-{}/{i}", i / 100)).unwrap();
        }
    });
    let all = groups(&img).2;
    assert!(all[1..5].iter().all(|g| g.missing == [false; 2]), "in use");
    // the inodes of a group, the blocks of the next, a part of the table of the one after it
    let table = all[3].table.0;
    put_in(&img, &[all[1].inodes, all[2].blocks, table + 2, table + 3]);
    let marked = TORN.lock().clone();
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.open_rw());
    fill(&fs, "dann-", INODES * 8);
    fs.write_file("gross", &vec![7; 6 << 20]).unwrap();
    let node = fs.lookup("gross").unwrap().1;
    assert!(fs.read(&node, 7 << 20) == vec![7; 6 << 20]);
    assert!(fs.settle());
    assert_eq!(*TORN.lock(), marked, "nobody wrote there");
    TORN.lock().clear();
    let _ = std::fs::remove_dir_all(dir);
}

/// A disk that is gone is no disk of bad blocks: the search ends after a few of them.
#[test]
fn a_disk_that_is_gone_is_not_searched() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("weg");
    let img = mkfs(&dir, &["-b", "1024", "-g", "1024"], "32M", None);
    crate::set_disk(std::fs::read(&img).unwrap());
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.open_rw());
    let sectors = crate::disk().len() as u64 / 512;
    *TORN.lock() = (4..sectors).collect();
    crate::kern::ext4::cache_clear();
    assert!(fs.write_file("neu", b"x").is_err());
    TORN.lock().clear();
    let _ = std::fs::remove_dir_all(dir);
}
