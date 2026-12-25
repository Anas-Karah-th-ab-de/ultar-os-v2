//! The kernel's ext4 writer on volumes made by `mke2fs`, checked by `e2fsck` (e2fsprogs): indexed
//! (HTree) directories (OFFEN-PLAN 3.15) and extent trees deeper than two levels (3.14).

use crate::{disk, Ext4};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// The kernel code keeps its disk in a global: one test at a time.
pub(crate) static ONE: Mutex<()> = Mutex::new(());

pub(crate) fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ultar-ext4-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub(crate) fn run(cmd: &mut Command) -> String {
    let out = cmd
        .output()
        .unwrap_or_else(|e| panic!("{cmd:?}: {e} (e2fsprogs installed?)"));
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{cmd:?}: {}\n{text}", out.status);
    text
}

/// A volume of `size` made by `mke2fs -t ext4` with `opts`, with the tree `src` in it.
pub(crate) fn mkfs(dir: &Path, opts: &[&str], size: &str, src: Option<&Path>) -> PathBuf {
    mkfs_as("ext4", dir, opts, size, src)
}

/// Makes the volume at `img`, which has no features and inodes of 128 bytes, one of revision 0
/// (before 1995): `mke2fs -r 0` is gone from newer e2fsprogs.
pub(crate) fn revision_0(img: &Path) {
    debugfs(img, "set_super_value rev_level 0\n", true);
    e2fsck(img, &["-fn"]);
}

/// [`mkfs`] of another `kind`: `ext2` and `ext3` know no extents.
pub(crate) fn mkfs_as(
    kind: &str,
    dir: &Path,
    opts: &[&str],
    size: &str,
    src: Option<&Path>,
) -> PathBuf {
    let img = dir.join("img");
    let mut c = Command::new("mke2fs");
    c.args(["-q", "-F", "-t", kind]).args(opts);
    if let Some(s) = src {
        c.arg("-d").arg(s);
    }
    run(c.arg(&img).arg(size));
    img
}

pub(crate) fn e2fsck(img: &Path, args: &[&str]) -> String {
    let out = Command::new("e2fsck")
        .args(args)
        .arg(img)
        .output()
        .expect("e2fsck");
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    // 0: clean; 1: errors corrected (only asked for with -y/-D)
    let code = out.status.code().unwrap_or(99);
    assert!(
        code == 0 || (code == 1 && !args.contains(&"-n")),
        "e2fsck {args:?}: {code}\n{text}"
    );
    text
}

pub(crate) fn debugfs(img: &Path, cmds: &str, write: bool) -> String {
    let f = img.with_extension("cmds");
    std::fs::write(&f, cmds).unwrap();
    let mut c = Command::new("debugfs");
    if write {
        c.arg("-w");
    }
    run(c.arg("-f").arg(&f).arg(img))
}

/// Puts the volume at `img` in as the kernel's disk, one that was used before (`used_disk_tests.rs`); `f`
/// works on it; the disk goes back to `img`.
pub(crate) fn on_disk<R>(img: &Path, f: impl FnOnce(&Ext4) -> R) -> R {
    crate::used_disk_tests::used_before(img);
    let fs = Ext4::probe(0, 0).expect("probe");
    // changes go through the journal, as in the kernel (none on an image without one)
    assert!(fs.open_rw() && fs.writable());
    let r = f(&fs);
    assert!(fs.settle());
    std::fs::write(img, disk()).unwrap();
    r
}

/// Flags of the inode at `path`.
fn flags(fs: &Ext4, path: &str) -> u32 {
    fs.lookup(path).expect(path).1.flags
}

/// `levels` of the index root of the directory at `path` (byte 30 of its first block).
fn levels(fs: &Ext4, path: &str) -> u8 {
    let dir = fs.lookup(path).unwrap().1;
    fs.read(&dir, 64)[30]
}

/// A tree with the folder `d` holding `n` files of names `name(i)`.
fn tree(dir: &Path, n: usize, name: impl Fn(usize) -> String) -> PathBuf {
    let src = dir.join("src");
    std::fs::create_dir_all(src.join("d")).unwrap();
    std::fs::create_dir_all(src.join("other")).unwrap();
    for i in 0..n {
        std::fs::write(src.join("d").join(name(i)), b"x").unwrap();
    }
    src
}

fn old_name(i: usize) -> String {
    format!("vorhanden-{i:05}-mit-einem-laengeren-namen")
}

/// Names whose bytes above 0x7f tell a signed from an unsigned hash.
fn new_name(i: usize) -> String {
    format!("neu-ÄÖü-{i:05}-{}", "x".repeat(i % 23))
}

/// An indexed folder takes new files, folders, links and removals; its leaves split and the index
/// stays (e2fsck checks every hash range); moved to another folder its root keeps a valid
/// checksum. Before 3.15 every new name there ended with `EIO` ("Verzeichnis mit HTree-Index").
fn indexed_folder_takes_entries(tag: &str, opts: &[&str], hash: &str, unsigned: bool) {
    let dir = scratch(tag);
    let src = tree(&dir, 150, old_name);
    let img = mkfs(&dir, opts, "8M", Some(&src));
    // the hash kind e2fsck -D indexes with, signed or unsigned
    debugfs(
        &img,
        &format!(
            "ssv def_hash_version {hash}\nssv flags {}\n",
            if unsigned { 2 } else { 1 }
        ),
        true,
    );
    // e2fsck -D builds the index (mke2fs -d writes linear folders)
    e2fsck(&img, &["-fyD"]);
    on_disk(&img, |fs| {
        assert_ne!(flags(fs, "d") & 0x1000, 0, "e2fsck -D indexed the folder");
        let version = ["legacy", "half_md4", "tea"]
            .iter()
            .position(|h| *h == hash)
            .unwrap() as u8;
        assert_eq!(
            fs.read(&fs.lookup("d").unwrap().1, 64)[28],
            version,
            "indexed with {hash}"
        );
        for i in 0..400 {
            fs.write_file(&format!("d/{}", new_name(i)), format!("{i}").as_bytes())
                .unwrap();
        }
        fs.mkdir("d/unterordner").unwrap();
        fs.symlink("d/verweis", "../other", (0, 0)).unwrap();
        fs.link(&format!("d/{}", old_name(4)), "d/zweiter-name")
            .unwrap();
        for i in (0..150).step_by(3) {
            fs.unlink(&format!("d/{}", old_name(i))).unwrap();
        }
        assert_ne!(
            flags(fs, "d") & 0x1000,
            0,
            "leaves were split, the index stayed"
        );
        fs.rename_dir("d", "other/d").unwrap();
    });
    moved_folder_is_whole(&img);
    let _ = std::fs::remove_dir_all(dir);
}

/// After [`indexed_folder_takes_entries`]: e2fsck and debugfs find the moved folder whole, every
/// name is there or gone as written.
fn moved_folder_is_whole(img: &Path) {
    let text = e2fsck(img, &["-fn"]);
    assert!(!text.contains("HTREE"), "{text}");
    let listing = debugfs(img, "ls -l /other/d\nhtree /other/d\n", false);
    assert!(!listing.contains("Corrupt"), "{listing}");
    on_disk(img, |fs| {
        for i in 0..400 {
            let (_, node) = fs
                .lookup(&format!("other/d/{}", new_name(i)))
                .expect("new name");
            assert_eq!(fs.read(&node, 16), format!("{i}").as_bytes());
        }
        for i in 0..150 {
            assert_eq!(
                fs.lookup(&format!("other/d/{}", old_name(i))).is_some(),
                i % 3 != 0,
                "{i}"
            );
        }
        assert!(fs.lookup("other/d/unterordner").unwrap().1.is_dir());
        let ino = |p: &str| fs.lookup(p).map(|e| e.0);
        assert_eq!(
            ino("other/d/zweiter-name"),
            ino(&format!("other/d/{}", old_name(4)))
        );
    });
}

#[test]
fn an_indexed_folder_takes_entries_half_md4() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    indexed_folder_takes_entries("md4", &["-b", "1024"], "half_md4", false);
}

#[test]
fn an_indexed_folder_takes_entries_tea_unsigned() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    indexed_folder_takes_entries("tea", &["-b", "1024"], "tea", true);
}

#[test]
fn an_indexed_folder_takes_entries_legacy_4k_without_checksums() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    indexed_folder_takes_entries(
        "legacy",
        &["-b", "4096", "-O", "^metadata_csum"],
        "legacy",
        false,
    );
}

/// A folder with two index levels (a root over index blocks over leaves) takes entries too.
#[test]
fn a_folder_with_two_index_levels_takes_entries() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("levels");
    let src = tree(&dir, 3000, old_name);
    let img = mkfs(&dir, &["-b", "1024", "-N", "4096"], "16M", Some(&src));
    e2fsck(&img, &["-fyD"]);
    on_disk(&img, |fs| {
        assert_eq!(levels(fs, "d"), 1, "a root over index blocks");
        for i in 0..300 {
            fs.write_file(&format!("d/{}", new_name(i)), b"n").unwrap();
        }
        assert_ne!(flags(fs, "d") & 0x1000, 0);
    });
    e2fsck(&img, &["-fn"]);
    on_disk(&img, |fs| {
        assert!((0..300).all(|i| fs.lookup(&format!("d/{}", new_name(i))).is_some()));
        assert!((0..3000)
            .step_by(97)
            .all(|i| fs.lookup(&format!("d/{}", old_name(i))).is_some()));
    });
    let _ = std::fs::remove_dir_all(dir);
}

/// A file whose content reads like a folder that names somebody's file: a path that led over a folder when it was
/// checked may lead over such a file when the change comes. Nothing is changed below it, nobody gets the inode it names.
#[test]
fn a_file_is_no_folder_whatever_it_holds() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for opts in [&["-b", "4096"][..], &["-b", "1024", "-O", "^has_journal"]] {
        let dir = scratch("kein-ordner");
        let img = mkfs(&dir, opts, "16M", None);
        on_disk(&img, |fs| {
            fs.write_file("fremd", b"gehoert jemand anderem").unwrap();
            fs.mkdir("mein").unwrap();
            fs.mkdir("mein/ordner").unwrap();
            fs.write_file("mein/datei", b"x").unwrap();
            let (ino, links) = fs.ino_links("fremd").unwrap();
            let mut block = vec![0u8; fs.block_size() as usize];
            block[..4].copy_from_slice(&(ino as u32).to_le_bytes());
            let whole = block.len() as u16;
            block[4..6].copy_from_slice(&whole.to_le_bytes());
            block[6..8].copy_from_slice(&[4, 1]);
            block[8..12].copy_from_slice(b"ziel");
            fs.write_file("falle", &block).unwrap();
            let refused = [
                fs.unlink("falle/ziel"),
                fs.rename_file("falle/ziel", "mein/ziel")
                    .unwrap_or(Err("no journal")),
                fs.rename_file("mein/datei", "falle/neu")
                    .unwrap_or(Err("no journal")),
                fs.rename_dir("falle/ziel", "mein/ziel"),
                fs.rename_dir("mein/ordner", "falle/neu"),
                fs.link("falle/ziel", "mein/ziel"),
                fs.link("mein/datei", "falle/neu"),
                fs.mkdir("falle/neu"),
                fs.write_file("falle/neu", b"y"),
                fs.symlink("falle/neu", "mein", (0, 0)),
                fs.set_attr("falle/ziel", 0o777, 1, 1),
                fs.spool_begin("falle/neu").map(drop),
            ];
            assert!(refused.iter().all(Result::is_err), "{refused:?}");
            assert_eq!(fs.ino_links("fremd"), Some((ino, links)));
            assert!(fs.lookup("mein/ziel").is_none());
            assert_eq!(fs.read(&fs.lookup("falle").unwrap().1, 1 << 20), block);
        });
        e2fsck(&img, &["-fn"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A root that fills up gets a level of index blocks below it (as Linux does), and those split in
/// turn – the folder keeps its index all the way.
#[test]
fn a_full_root_gets_a_level_below_it() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("grow");
    let src = tree(&dir, 150, old_name);
    let img = mkfs(&dir, &["-b", "1024", "-N", "8192"], "16M", Some(&src));
    e2fsck(&img, &["-fyD"]);
    on_disk(&img, |fs| {
        assert_eq!(levels(fs, "d"), 0);
        for i in 0..4000 {
            fs.write_file(&format!("d/{}", new_name(i)), b"n").unwrap();
        }
        assert_ne!(flags(fs, "d") & 0x1000, 0, "still indexed");
        assert_eq!(levels(fs, "d"), 1, "a level below the root");
    });
    e2fsck(&img, &["-fn"]);
    on_disk(&img, |fs| {
        assert!((0..4000)
            .step_by(7)
            .all(|i| fs.lookup(&format!("d/{}", new_name(i))).is_some()))
    });
    let _ = std::fs::remove_dir_all(dir);
}

/// An index this writer does not use (here: an unknown hash kind) is taken away, and the entry
/// goes in linearly: the folder stays whole for e2fsck and Linux.
#[test]
fn an_index_it_does_not_know_is_taken_away() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("unindex");
    let src = tree(&dir, 150, old_name);
    let img = mkfs(&dir, &["-b", "1024"], "8M", Some(&src));
    e2fsck(&img, &["-fyD"]);
    // hash_version 7 in the root of d
    // debugfs echoes the command ("debugfs: bmap /d 0") before the answer
    let bmap = debugfs(&img, "bmap /d 0\n", false);
    let first: u64 = bmap
        .lines()
        .filter(|l| !l.starts_with("debugfs"))
        .find_map(|l| l.trim().parse().ok())
        .expect("block 0 of d");
    assert_ne!(first, 0);
    let mut bytes = std::fs::read(&img).unwrap();
    bytes[first as usize * 1024 + 28] = 7;
    std::fs::write(&img, bytes).unwrap();
    on_disk(&img, |fs| {
        fs.write_file("d/danach", b"d").unwrap();
        assert_eq!(flags(fs, "d") & 0x1000, 0, "no index any more");
    });
    e2fsck(&img, &["-fn"]);
    on_disk(&img, |fs| {
        assert!(fs.lookup("d/danach").is_some());
        assert!((0..150).all(|i| fs.lookup(&format!("d/{}", old_name(i))).is_some()));
    });
    let _ = std::fs::remove_dir_all(dir);
}

/// The free block ranges `dumpe2fs` names.
pub(crate) fn free_blocks(img: &Path) -> Vec<u64> {
    let text = run(Command::new("dumpe2fs").arg(img));
    let mut out = Vec::new();
    // the lines of the groups (indented), not the superblock's count
    for line in text
        .lines()
        .filter_map(|l| l.strip_prefix("  Free blocks: "))
    {
        for part in line.split(", ").filter(|p| !p.is_empty()) {
            let (a, b) = part.split_once('-').unwrap_or((part, part));
            out.extend(a.parse::<u64>().unwrap()..=b.parse::<u64>().unwrap());
        }
    }
    out
}

/// A file in more pieces than two levels of 1-KiB index blocks name (4 × 84 leaves of 84 extents
/// = 28 224): the writer builds a third level (before 3.14: "Datei zu zerstückelt"), e2fsck accepts
/// the tree, and the reader reads the file back.
#[test]
fn a_file_in_more_pieces_gets_a_deeper_extent_tree() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("deep");
    // no BLOCK_UNINIT groups (whose bitmaps the writer derives instead of reading what debugfs set)
    let img = mkfs(
        &dir,
        &[
            "-b",
            "1024",
            "-N",
            "64",
            "-O",
            "^has_journal,^resize_inode,^metadata_csum,^uninit_bg",
        ],
        "72M",
        None,
    );
    // every other free block taken for the time of the write: the file gets one-block pieces
    let held: Vec<u64> = free_blocks(&img).into_iter().step_by(2).collect();
    let cmds: String = held.iter().map(|b| format!("setb {b}\n")).collect();
    debugfs(&img, &cmds, true);
    let pieces = 28_400usize;
    let data: Vec<u8> = (0..pieces * 1024)
        .map(|i| (i % 251) as u8 ^ (i / 1024) as u8)
        .collect();
    on_disk(&img, |fs| fs.write_file("zerstueckelt.bin", &data).unwrap());
    let cmds: String = held.iter().map(|b| format!("freeb {b}\n")).collect();
    debugfs(&img, &cmds, true);
    let ex = debugfs(&img, "ex /zerstueckelt.bin\n", false);
    assert!(
        ex.contains(" 0/ 3 "),
        "three levels of index blocks:\n{}",
        &ex[..ex.len().min(800)]
    );
    e2fsck(&img, &["-fn"]);
    on_disk(&img, |fs| {
        let (_, node) = fs.lookup("zerstueckelt.bin").unwrap();
        assert_eq!(node.size, data.len() as u64);
        assert!(fs.read(&node, 64 << 20) == data, "read back whole");
    });
    let _ = std::fs::remove_dir_all(dir);
}

/// What `fsync` of a file written piece by piece does (OFFEN-PLAN 3.9 (b), `ofile/large.rs`
/// `sync_spooled`): the pieces so far become the file, the file is opened again to grow at its
/// end (onto its partly filled last block), and the next pieces follow – e2fsck is clean after
/// each step, and the file is what was written.
#[test]
fn a_spooled_file_is_stored_and_grows_on() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("sync");
    let img = mkfs(&dir, &["-b", "4096"], "32M", None);
    let all: Vec<u8> = (0..3_000_000u32).map(|i| (i % 253) as u8).collect();
    let first = 1_234_567;
    on_disk(&img, |fs| {
        let mut sp = fs.spool_begin("gross.bin").unwrap();
        fs.spool_append(&mut sp, &all[..first]).unwrap();
        fs.spool_finish(sp, first as u64).unwrap();
    });
    e2fsck(&img, &["-fn"]);
    on_disk(&img, |fs| {
        let grown = fs.spool_open("gross.bin").unwrap();
        assert_eq!(grown.size, first as u64);
        assert_eq!(grown.tail.as_slice(), &all[first / 4096 * 4096..first]);
        let mut sp = grown.spool;
        let mut more = grown.tail.clone();
        more.extend_from_slice(&all[first..]);
        fs.spool_append(&mut sp, &more).unwrap();
        fs.spool_finish(sp, all.len() as u64).unwrap();
    });
    e2fsck(&img, &["-fn"]);
    on_disk(&img, |fs| {
        let (_, node) = fs.lookup("gross.bin").unwrap();
        assert!(fs.read(&node, 8 << 20) == all);
    });
    let _ = std::fs::remove_dir_all(dir);
}

/// File systems with `meta_bg` (descriptor blocks in their meta group) and `sparse_super2` (two
/// backups): the writer finds every group's descriptor where mke2fs put it, fills uninitialised
/// groups and leaves e2fsck nothing to repair (OFFEN-PLAN 3.14; before, it took the classic table
/// for granted – wrong descriptors from the second meta group on).
fn other_layout(tag: &str, opts: &[&str]) {
    let dir = scratch(tag);
    let img = mkfs(&dir, opts, "64M", None);
    let data: Vec<u8> = (0..40u32 << 20).map(|i| (i % 249) as u8).collect();
    on_disk(&img, |fs| {
        fs.mkdir("ordner").unwrap();
        for i in 0..200 {
            fs.write_file(&format!("ordner/f{i}"), &data[i * 1000..i * 1000 + 3000])
                .unwrap();
        }
        fs.write_file("gross.bin", &data).unwrap();
    });
    e2fsck(&img, &["-fn"]);
    on_disk(&img, |fs| {
        let (_, node) = fs.lookup("gross.bin").unwrap();
        assert!(fs.read(&node, 64 << 20) == data);
        assert!((0..200).all(|i| fs.lookup(&format!("ordner/f{i}")).is_some()));
    });
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_meta_bg_file_system_is_written_where_its_descriptors_are() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let opts = ["-b", "1024", "-g", "1024", "-O", "meta_bg,^resize_inode"];
    // 64 groups, 16 descriptors per block: four meta groups
    let dir = scratch("metabg-layout");
    let img = mkfs(&dir, &opts, "64M", None);
    let text = run(Command::new("dumpe2fs").arg("-h").arg(&img));
    assert!(text.contains(" meta_bg "), "{text}");
    let _ = std::fs::remove_dir_all(dir);
    other_layout("metabg", &opts);
}

#[test]
fn a_sparse_super2_file_system_is_written_without_damage() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    other_layout(
        "ssuper2",
        &[
            "-b",
            "1024",
            "-g",
            "1024",
            "-O",
            "sparse_super2",
            "-E",
            "num_backup_sb=2",
        ],
    );
}

/// `uninit_bg` without `metadata_csum`: CRC-16 over the group descriptors (what `volumed` writes, and
/// volumes from before 2018). Until 24.12.2026 such a volume was mounted read-only.
#[test]
fn a_file_system_with_group_checksums_only_is_written_without_damage() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (tag, features) in [
        ("gdt32", "^metadata_csum,^64bit,uninit_bg"),
        ("gdt64", "^metadata_csum,64bit,uninit_bg"),
        ("gdt-ohne-journal", "^metadata_csum,^has_journal,uninit_bg"),
    ] {
        other_layout(tag, &["-b", "1024", "-g", "8192", "-O", features]);
    }
}
