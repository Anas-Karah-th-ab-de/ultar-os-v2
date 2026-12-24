//! Large files with holes, with blocks that were allocated but never written and with blocks beyond
//! their end, changed piece by piece (OFFEN-PLAN 3.9): made by `mke2fs -d` and `debugfs fallocate`,
//! compared byte for byte with a copy in memory, checked by `e2fsck`.

use crate::writer_tests::{debugfs, e2fsck, free_blocks, mkfs_as, on_disk, scratch, ONE};
use crate::Ext4;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

const KIB: usize = 1024;

/// An ext4 with the file `luecken.bin`: the written `parts` of a file of `size` bytes; its content.
fn volume(dir: &Path, bs: &str, size: usize, parts: &[(usize, usize)]) -> (PathBuf, Vec<u8>) {
    volume_as("ext4", dir, bs, size, parts)
}

/// [`volume`] of another `kind`.
fn volume_as(
    kind: &str,
    dir: &Path,
    bs: &str,
    size: usize,
    parts: &[(usize, usize)],
) -> (PathBuf, Vec<u8>) {
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    let f = std::fs::File::create(src.join("luecken.bin")).unwrap();
    f.set_len(size as u64).unwrap();
    let mut model = vec![0u8; size];
    for &(at, len) in parts {
        for (i, b) in model[at..at + len].iter_mut().enumerate() {
            *b = (i % 251) as u8 + 1;
        }
        f.write_all_at(&model[at..at + len], at as u64).unwrap();
    }
    f.sync_all().unwrap();
    (mkfs_as(kind, dir, &["-b", bs], "32M", Some(&src)), model)
}

/// What the file reads as, by the ordinary way.
fn content(fs: &Ext4) -> Vec<u8> {
    let (_, node) = fs.lookup("luecken.bin").unwrap();
    fs.read_res(&node, 32 << 20).unwrap()
}

fn same(a: &[u8], b: &[u8], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: size");
    if let Some(i) = a.iter().zip(b).position(|(x, y)| x != y) {
        panic!("{what}: byte {i} is {} instead of {}", a[i], b[i]);
    }
}

/// Opens the file, writes `writes` (position, bytes) the way `ofile/large.rs` does, stores it; `model`
/// follows.
fn change(fs: &Ext4, model: &mut Vec<u8>, writes: &[(usize, Vec<u8>)]) {
    let grown = fs.spool_open("luecken.bin").unwrap();
    assert_eq!(grown.size, model.len() as u64);
    let (mut sp, mut tail) = (grown.spool, grown.tail);
    let base = model.len() - tail.len();
    same(&tail, &model[base..], "tail");
    for (at, data) in writes {
        let end = at + data.len();
        let below = data.len().min(base.saturating_sub(*at));
        if below > 0 {
            fs.spool_overwrite(&mut sp, *at as u64, &data[..below]).unwrap();
        }
        if end > base {
            let from = at.max(&base) - base;
            tail.resize(tail.len().max(end - base), 0);
            tail[from..end - base].copy_from_slice(&data[below..]);
        }
        model.resize(model.len().max(end), 0);
        model[*at..end].copy_from_slice(data);
    }
    let mut now = vec![0xAAu8; base];
    fs.spool_read(&sp, 0, &mut now).unwrap();
    same(&now, &model[..base], "while it is open");
    fs.spool_append(&mut sp, &tail).unwrap();
    fs.spool_finish(sp, model.len() as u64).unwrap();
    same(&content(fs), model, "when it is stored");
}

/// Writes into holes, across their edges, over data and behind the end, in 1- and 4-KiB blocks, with
/// extents and with block numbers.
#[test]
fn a_file_with_holes_is_changed_in_place() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (kind, bs) in [("ext4", "1024"), ("ext4", "4096"), ("ext3", "1024"), ("ext2", "4096")] {
        let dir = scratch(&format!("luecken-{kind}-{bs}"));
        let parts = [(64 * KIB, 40 * KIB), (1024 * KIB, 100 * KIB), (3000 * KIB, 8 * KIB)];
        let (img, mut model) = volume_as(kind, &dir, bs, 5000 * KIB + 77, &parts);
        let before = free_blocks(&img).len();
        // nothing changed: nothing taken
        on_disk(&img, |fs| same(&content(fs), &model, "as mke2fs made it"));
        on_disk(&img, |fs| {
            let grown = fs.spool_open("luecken.bin").unwrap();
            fs.spool_abort(grown.spool);
        });
        assert_eq!(free_blocks(&img).len(), before);
        let w = |at: usize, len: usize, v: u8| (at, vec![v; len]);
        on_disk(&img, |fs| {
            let writes = [w(5, 10, 201), w(60 * KIB + 3, 9 * KIB, 202), w(103 * KIB, 5000, 203), w(2048 * KIB, 300 * KIB, 204)];
            change(fs, &mut model, &writes);
        });
        e2fsck(&img, &["-fn"]);
        // the end, a hole until now, and behind it
        on_disk(&img, |fs| change(fs, &mut model, &[w(5000 * KIB + 70, 100 * KIB, 205)]));
        e2fsck(&img, &["-fn"]);
        // about 420 KiB were written; the holes stayed holes
        let taken = (before - free_blocks(&img).len()) * bs.parse::<usize>().unwrap();
        assert!((400 * KIB..600 * KIB).contains(&taken), "{bs}: {taken} bytes taken");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Zeros written into a hole take no room (a shared mapping writes back pages it only read).
#[test]
fn zeros_leave_a_hole_a_hole() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("luecken-null");
    let (img, mut model) = volume(&dir, "4096", 2000 * KIB, &[(0, 8 * KIB)]);
    let before = free_blocks(&img).len();
    let mut data = vec![0u8; 400 * KIB];
    data[100 * KIB] = 1;
    on_disk(&img, |fs| change(fs, &mut model, &[(1000 * KIB, data)]));
    e2fsck(&img, &["-fn"]);
    assert_eq!(before - free_blocks(&img).len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

/// A write that is not stored leaves the file and the free blocks as they were.
#[test]
fn an_unfinished_write_into_a_hole_leaves_nothing() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("luecken-ab");
    let (img, model) = volume(&dir, "4096", 2000 * KIB, &[(0, 8 * KIB)]);
    let before = free_blocks(&img);
    on_disk(&img, |fs| {
        let mut sp = fs.spool_open("luecken.bin").unwrap().spool;
        fs.spool_overwrite(&mut sp, 100_000, &[7; 50_000]).unwrap();
        fs.spool_abort(sp);
        same(&content(fs), &model, "after the abort");
    });
    assert_eq!(free_blocks(&img), before);
    e2fsck(&img, &["-fn"]);
    let _ = std::fs::remove_dir_all(dir);
}

/// Allocated, never written blocks read as zeros and are given back, those beyond the end too.
#[test]
fn unwritten_blocks_are_a_hole() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("luecken-uninit");
    let (img, mut model) = volume(&dir, "4096", 1000 * KIB, &[(0, 20 * KIB), (600 * KIB, 4 * KIB)]);
    // blocks 10..=59 inside the file, 250..=299 beyond its end (debugfs leaves the size alone)
    debugfs(&img, "fallocate luecken.bin 10 59\nfallocate luecken.bin 250 299\n", true);
    e2fsck(&img, &["-fy"]);
    let before = free_blocks(&img).len();
    on_disk(&img, |fs| {
        same(&content(fs), &model, "allocated");
        change(fs, &mut model, &[(100 * KIB + 1, vec![9; 5 * KIB])]);
    });
    e2fsck(&img, &["-fn"]);
    // two blocks written, the rest of what debugfs allocated is free again
    let freed = free_blocks(&img).len() as i64 - before as i64;
    assert!((40..=100).contains(&freed), "{freed} blocks given back");
    let _ = std::fs::remove_dir_all(dir);
}

/// Cut inside a hole, inside data, at the very end and to nothing.
#[test]
fn a_file_with_holes_is_cut() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (kind, bs) in [("ext4", "4096"), ("ext3", "4096"), ("ext3", "1024")] {
        let dir = scratch("luecken-kurz");
        let parts = [(40 * KIB, 60 * KIB), (800 * KIB, 100 * KIB)];
        let (img, mut model) = volume_as(kind, &dir, bs, 1500 * KIB + 5, &parts);
        for len in [1500 * KIB + 5, 1500 * KIB + 1, 1200 * KIB + 9, 850 * KIB + 3, 300 * KIB + 1, 50 * KIB + 7, 0] {
            on_disk(&img, |fs| {
                fs.truncate("luecken.bin", len as u64).unwrap();
                model.truncate(len);
                same(&content(fs), &model, "cut");
            });
            e2fsck(&img, &["-fn"]);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Many random writes, stored in between: every state is the model, e2fsck stays clean.
#[test]
fn random_writes_into_a_file_with_holes() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    random_writes("ext4");
    random_writes("ext3");
}

fn random_writes(kind: &str) {
    let dir = scratch("luecken-zufall");
    let parts = [(500 * KIB, 9 * KIB), (2000 * KIB, 700 * KIB)];
    let (img, mut model) = volume_as(kind, &dir, "1024", 3000 * KIB + 1, &parts);
    let mut seed = 0x2026_1224u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for round in 0..12 {
        on_disk(&img, |fs| {
            let mut writes = Vec::new();
            for k in 0..25 {
                let at = next(model.len() - 1);
                let len = 1 + next(if k % 5 == 0 { 60_000 } else { 3000 });
                writes.push((at, vec![(round * 25 + k) as u8 | 1; len]));
            }
            // (a write that starts behind the end does not happen here: zeros go there first)
            change(fs, &mut model, &writes);
        });
        e2fsck(&img, &["-fn"]);
    }
    let _ = std::fs::remove_dir_all(dir);
}
