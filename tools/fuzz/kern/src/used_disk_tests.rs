//! A disk that was used before. Where nobody wrote since, there are bytes of its former life, and behind
//! the checksums per block (`crypt.rs`) they cannot be read at all: nothing may depend on them
//! (`ext4/inodes.rs`). Every other test here has a new disk, on which such a place reads as zeros; so an
//! installed device came to its limit first: no new file on `/data` after 32 768 (G1, 25.12.2026).

use crate::driver::TORN;
use crate::writer_tests::{e2fsck, mkfs, on_disk, scratch, ONE};
use crate::Ext4;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

/// A number of `n` bytes in `b` at `at`.
fn num(b: &[u8], at: usize, n: usize) -> u64 {
    b[at..at + n]
        .iter()
        .rev()
        .fold(0, |v, b| v << 8 | u64::from(*b))
}

/// A group of the file system: the places of its bitmaps and its table, and what says that they were
/// never written.
struct Group {
    blocks: u64,
    inodes: u64,
    table: u64,
    flags: u64,
    unused: u64,
}

/// Block size, inodes per group and the groups of an ext4 with descriptors of 64 bytes.
fn groups(img: &[u8]) -> (u64, u64, Vec<Group>) {
    let sb = &img[1024..2048];
    let bs = 1024 << num(sb, 24, 4);
    assert_eq!(num(sb, 254, 2), 64, "descriptors of 64 bytes");
    let (first, per) = (num(sb, 20, 4), num(sb, 32, 4));
    let n = (num(sb, 4, 4) - first).div_ceil(per);
    let group = |g: u64| {
        let d = &img[((first + 1) * bs + g * 64) as usize..][..64];
        Group {
            blocks: num(d, 0, 4),
            inodes: num(d, 4, 4),
            table: num(d, 8, 4),
            flags: num(d, 18, 2),
            unused: num(d, 28, 2),
        }
    };
    (bs, num(sb, 40, 4), (0..n).map(group).collect())
}

/// The blocks of the image `at` that mke2fs did not write: bitmaps that are said to be missing, the part
/// of each table no inode of which was ever used, and every free block.
fn never_written(at: &Path) -> Vec<u64> {
    let img = std::fs::read(at).unwrap();
    let (bs, ipg, all) = groups(&img);
    let per = bs / num(&img, 1024 + 88, 2);
    let mut out = Vec::new();
    for g in all {
        out.extend((g.flags & 2 != 0).then_some(g.blocks));
        out.extend((g.flags & 1 != 0).then_some(g.inodes));
        out.extend(g.table + (ipg - g.unused).div_ceil(per)..g.table + ipg / per);
    }
    let said = Command::new("dumpe2fs").arg(at).output().unwrap().stdout;
    let said = String::from_utf8(said).unwrap();
    let free = said
        .lines()
        .filter_map(|l| l.strip_prefix("  Free blocks: "));
    for run in free.flat_map(|l| l.split(", ")).filter(|r| !r.is_empty()) {
        let (first, last) = run.split_once('-').unwrap_or((run, run));
        out.extend(first.parse::<u64>().unwrap()..=last.parse().unwrap());
    }
    out
}

/// The image as a used disk holds it: other bytes in `blocks`, which cannot be read.
fn used(mut img: Vec<u8>, blocks: &[u64]) -> Vec<u8> {
    let bs = groups(&img).0;
    let mut sectors = BTreeSet::new();
    for b in blocks {
        img[(b * bs) as usize..((b + 1) * bs) as usize].fill(0xA5);
        sectors.extend(b * bs / 512..(b + 1) * bs / 512);
    }
    crate::set_disk(img.clone());
    *TORN.lock() = sectors;
    img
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
    let bytes = std::fs::read(&img).unwrap();
    let (_, ipg, all) = groups(&bytes);
    let never = never_written(&img);
    assert!(never.len() > 20_000 && all.iter().filter(|g| g.flags & 1 != 0).count() > 20);
    used(bytes, &never);
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.open_rw());
    let n = ipg as usize * 12;
    assert!(n > 900);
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
    let ipg = on_disk(&img, |fs| {
        let ipg = groups(&crate::disk()).1 as usize;
        fill(fs, "erst-", ipg * 6);
        fs.write_file("erst", &vec![3; 6 << 20]).unwrap();
        // room in each of the groups that are in use
        fs.unlink("erst").unwrap();
        for i in (0..ipg * 6).filter(|i| i % 100 > 2 && i % 7 == 0) {
            fs.unlink(&format!("erst-ordner-{}/{i}", i / 100)).unwrap();
        }
        ipg
    });
    let bytes = std::fs::read(&img).unwrap();
    let all = groups(&bytes).2;
    assert!(all[1..5].iter().all(|g| g.flags & 3 == 0), "in use");
    // the inodes of a group, the blocks of the next, a part of the table of the one after it
    let table = all[3].table;
    let bad = [all[1].inodes, all[2].blocks, table + 2, table + 3];
    used(bytes, &bad);
    let marked = TORN.lock().clone();
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.open_rw());
    fill(&fs, "dann-", ipg * 8);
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
