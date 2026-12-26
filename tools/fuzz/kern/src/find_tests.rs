//! One name in a folder (`ext4/find.rs`): what the list of the folder says, for a few pieces of
//! memory however many names there are. Before 25.12.2026 every step of every path made that list,
//! two pieces of memory for each name in it: unpacking 15 651 files took 921 s in the kernel.

use crate::asked::asked;
use crate::driver::READ;
use crate::writer_tests::{e2fsck, mkfs, on_disk, scratch, ONE};
use crate::Ext4;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

/// Names in the folder `viele`.
const MANY: usize = 5000;
/// Names in the folder `riesig`: more bytes than the block cache takes of one folder.
const HUGE: usize = 14_000;

fn huge_name(i: usize) -> String {
    format!("ein-recht-langer-name-fuer-eine-datei-{i:06}")
}

/// A volume with the folders `eine` (one name), `viele` and `riesig`; `indexed` as Linux keeps
/// large folders (HTree).
fn volume(dir: &Path, indexed: bool) -> PathBuf {
    let src = dir.join("src");
    let folder = |name: &str| {
        let at = src.join(name);
        std::fs::create_dir_all(&at).unwrap();
        at
    };
    std::fs::write(folder("eine").join("datei"), "x").unwrap();
    let many = folder("viele");
    for i in 0..MANY {
        std::fs::write(many.join(format!("datei-{i}")), "").unwrap();
    }
    // a name from an old Windows archive: no UTF-8
    std::fs::write(many.join(OsStr::from_bytes(b"m\xFCller")), "").unwrap();
    let huge = folder("riesig");
    for i in 0..HUGE {
        std::fs::write(huge.join(huge_name(i)), "").unwrap();
    }
    // Drawn by chance otherwise, and with it the place of every name in an indexed folder. The
    // cache notes each block as used last, and every sixth note or so asks for memory: a name in
    // the last of 32 blocks costs five requests more.
    let seed = "hash_seed=6b5c1f04-8a53-4c0e-9d59-2f1d3a7e4b10";
    let opts = ["-b", "4096", "-N", "24000", "-E", seed];
    let img = mkfs(dir, &opts, "64M", Some(&src));
    if indexed {
        e2fsck(&img, &["-fyD"]);
    }
    img
}

/// Requests for memory until the file at `path` is found, its folders' blocks read before.
fn cost(fs: &Ext4, path: &str) -> u64 {
    fs.lookup(path).expect(path);
    // (a change that changes nothing: what the path named is not known any more, `ext4/paths.rs`)
    fs.op(|| Ok(())).unwrap();
    let before = asked();
    let found = fs.lookup(path).is_some();
    let after = asked();
    assert!(found);
    after - before
}

fn as_the_list_says(fs: &Ext4, folder: &str, n: usize) {
    let list = fs.entries(&fs.lookup(folder).unwrap().1).unwrap();
    assert_eq!(list.len(), n);
    for (name, ino, _) in list {
        let found = fs.lookup(&format!("{folder}/{name}")).map(|f| f.0);
        assert_eq!(found, Some(ino), "{folder}/{name}");
    }
    for missing in ["datei", "datei-", "DATEI-1", "datei-00", "m\u{FFFD}", "x"] {
        assert!(fs.lookup(&format!("{folder}/{missing}")).is_none());
    }
}

fn a_name_is_found_for_little(tag: &str, indexed: bool) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch(tag);
    let img = volume(&dir, indexed);
    on_disk(&img, |fs| {
        let folder = fs.lookup("viele").unwrap().1;
        assert_eq!(folder.flags & 0x1000 != 0, indexed);
        let one = cost(fs, "eine/datei");
        for i in [0, 1, MANY / 2, MANY - 1] {
            let many = cost(fs, &format!("viele/datei-{i}"));
            // (the cache keeps the order of use: a node of its tree every few blocks)
            assert!(many <= one + 16, "{many} requests, {one} beside one name");
        }
        let huge = cost(fs, &format!("riesig/{}", huge_name(HUGE - 1)));
        assert!(huge < 80, "{huge} requests: {one} beside one name");
        as_the_list_says(fs, "viele", MANY + 1);
        for i in (0..HUGE).step_by(977) {
            assert!(fs.lookup(&format!("riesig/{}", huge_name(i))).is_some());
        }
        assert!(fs.lookup(&format!("riesig/{}", huge_name(HUGE))).is_none());
        // what was changed just now lies in the journal's memory, not in its place yet
        fs.write_file("viele/neu", b"neu").unwrap();
        assert!(fs.lookup("viele/neu").is_some());
        fs.unlink("viele/datei-7").unwrap();
        assert!(fs.lookup("viele/datei-7").is_none());
        assert!(fs.write_file("viele", b"").is_err() && fs.mkdir("viele/neu").is_err());
        as_the_list_says(fs, "viele", MANY + 1);
    });
    e2fsck(&img, &["-fn"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_name_in_a_large_folder_costs_no_list() {
    a_name_is_found_for_little("finden", false);
}

#[test]
fn a_name_in_a_large_indexed_folder_costs_no_list() {
    a_name_is_found_for_little("finden-index", true);
}

/// Sectors the disk gave for `change`.
fn read_for(change: impl FnOnce()) -> u64 {
    let before = READ.load(Relaxed);
    change();
    READ.load(Relaxed) - before
}

/// A change reads the one block of the folder it needs from the disk, not all of them: beside
/// 10 000 names a new file took 8 ms and a new name for it 4 (25.12.2026).
#[test]
fn a_change_reads_little_of_a_large_folder() {
    const NAMES: usize = 6000;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("ordner-aendern");
    let many = dir.join("src").join("viele");
    std::fs::create_dir_all(&many).unwrap();
    for i in 0..NAMES {
        std::fs::write(many.join(huge_name(i)), "").unwrap();
    }
    let opts = ["-b", "4096", "-N", "8000"];
    let img = mkfs(&dir, &opts, "32M", Some(&dir.join("src")));
    on_disk(&img, |fs| {
        let at = |i: usize| format!("viele/{}", huge_name(i));
        let folder = fs.lookup("viele").unwrap().1;
        // the last one: for it and for its place every block before it is looked at
        let last = fs.entries(&folder).unwrap().pop().unwrap().0;
        assert!(fs.lookup(&at(NAMES)).is_none());
        let costs = [
            read_for(|| fs.unlink(&format!("viele/{last}")).unwrap()),
            read_for(|| fs.write_file(&at(NAMES), b"x").unwrap()),
            read_for(|| fs.rename_file(&at(NAMES), &at(NAMES + 1)).unwrap().unwrap()),
        ];
        let whole = folder.size / 512;
        let little = costs.iter().all(|c| c * 4 < whole);
        assert!(little, "{costs:?} sectors, the folder has {whole}");
        as_the_list_says(fs, "viele", NAMES);
        assert!(fs.lookup(&at(NAMES + 1)).is_some() && fs.lookup(&at(NAMES)).is_none());
    });
    e2fsck(&img, &["-fn"]);
    let _ = std::fs::remove_dir_all(dir);
}
