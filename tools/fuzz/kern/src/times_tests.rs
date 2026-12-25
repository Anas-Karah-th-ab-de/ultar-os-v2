//! The times in an inode (`ext4/times.rs`): given ones come back to the nanosecond, on every kind of
//! volume, and `debugfs` reads the same; content, names and attributes note theirs; and nobody
//! reaches a file through a link.

use crate::syscall::{set_wall_ns, wall_ns};
use crate::writer_tests::{debugfs, e2fsck, mkfs, mkfs_as, on_disk, scratch, ONE};
use crate::{set_disk, Ext4, Ns, Times, SECOND};
use std::path::Path;

/// 2011-03-04 05:06:07.89.
const THEN: Ns = 1_299_215_167 * SECOND + 890_123_457;

fn give(fs: &Ext4, path: &str, accessed: Ns, modified: Ns) {
    let done = fs.set_times(path, |_| Ok::<_, ()>((accessed, modified)));
    assert_eq!(done, Ok(Ok(())), "{path}");
}

/// The clock goes on by a second and a bit; what it shows then.
fn later() -> Ns {
    set_wall_ns(wall_ns() + 1_000_000_007);
    wall_ns() as Ns
}

/// A time of `path` as Linux' own tool reads it: seconds and nanoseconds.
fn linux(img: &Path, path: &str, which: &str) -> (i64, i64) {
    let stat = debugfs(img, &format!("stat {path}\n"), false);
    let line = stat.lines().find(|l| l.trim_start().starts_with(&format!("{which}: ")));
    let hex = line.unwrap().split_whitespace().nth(1).unwrap();
    let mut words = hex.trim_start_matches("0x").split(':');
    let mut word = || i64::from_str_radix(words.next().unwrap_or("0"), 16).unwrap();
    let (low, extra) = (word(), word());
    (i64::from(low as u32 as i32) + ((extra & 3) << 32), extra >> 2)
}

#[test]
fn given_times_are_there_after_the_next_mount() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // before 1970, today, beyond the 32 bits of the seconds, and the last one the kernel counts to
    let all = [-1_500_000_000, 0, THEN, 5_000_000_000 * SECOND + 1, i64::MAX];
    for (kind, opts) in [
        ("ext4", ["-b", "1024"]),
        ("ext4", ["-b", "4096"]),
        ("ext3", ["-b", "1024"]),
        ("ext4", ["-I", "128"]),
        ("ext2", ["-I", "128"]),
    ] {
        let dir = scratch("times");
        let img = mkfs_as(kind, &dir, &opts, "16M", None);
        let narrow = opts[0] == "-I";
        on_disk(&img, |fs| {
            fs.mkdir("ordner").unwrap();
            for (i, at) in all.into_iter().enumerate() {
                fs.write_file(&format!("ordner/f{i}"), b"x").unwrap();
                give(fs, &format!("ordner/f{i}"), THEN, at);
            }
            give(fs, "ordner", THEN + 1, THEN + 2);
        });
        e2fsck(&img, &["-fn"]);
        // an inode of 128 bytes: whole seconds, until 2038
        let held = |at: Ns| match narrow {
            true => at.div_euclid(SECOND).min(i64::from(i32::MAX)) * SECOND,
            false => at,
        };
        on_disk(&img, |fs| {
            for (i, at) in all.into_iter().enumerate() {
                let t = fs.times(&format!("ordner/f{i}")).unwrap();
                assert_eq!((t.accessed, t.modified), (held(THEN), held(at)), "{kind} {opts:?} {i}");
            }
            let t = fs.times("ordner").unwrap();
            let own = (held(THEN + 1), held(THEN + 2));
            assert_eq!((t.accessed, t.modified), own, "{kind} {opts:?}");
        });
        for (i, at) in all.into_iter().enumerate() {
            let (secs, nanos) = linux(&img, &format!("ordner/f{i}"), "mtime");
            assert_eq!(secs * SECOND + nanos, held(at), "{kind} {opts:?} {i}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn a_change_notes_its_time() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("noted");
    let img = mkfs(&dir, &["-b", "1024"], "16M", None);
    on_disk(&img, |fs| {
        let made = later();
        fs.mkdir("a").unwrap();
        fs.mkdir("b").unwrap();
        fs.write_file("a/f", b"eins").unwrap();
        assert_eq!(fs.times("a/f"), Some(Times::all(made)));
        // given: the change of the inode is now, whatever was given
        let set = later();
        give(fs, "a/f", THEN, THEN + 5);
        let has = |path: &str, accessed, modified, changed| {
            assert_eq!(fs.times(path), Some(Times { accessed, modified, changed }), "{path}");
        };
        has("a/f", THEN, THEN + 5, set);
        // mode, owner and another name: only the change of the inode
        let mode = later();
        fs.set_attr("a/f", 0o600, 7, 7).unwrap();
        has("a/f", THEN, THEN + 5, mode);
        has("a", made, made, made);
        let linked = later();
        fs.link("a/f", "b/zwei").unwrap();
        has("a/f", THEN, THEN + 5, linked);
        has("b", made, linked, linked);
        // new content, whole or piece by piece; reading it is not noted
        for n in 0..2 {
            let written = later();
            if n == 0 {
                fs.write_file("a/f", b"zwei").unwrap();
            } else {
                let mut sp = fs.spool_begin("a/f").unwrap();
                fs.spool_append(&mut sp, &[7; 3000]).unwrap();
                fs.spool_finish(sp, 3000).unwrap();
            }
            has("a/f", THEN, written, written);
        }
        // what a folder holds: made, moved out and in, removed; what moves is as old as before
        let before = fs.times("a/f").unwrap();
        let moved = later();
        fs.rename_file("a/f", "b/f").expect("journal").unwrap();
        has("b/f", before.accessed, before.modified, moved);
        assert_eq!([fs.times("a").unwrap().modified, fs.times("b").unwrap().modified], [moved; 2]);
        let gone = later();
        fs.unlink("b/f").unwrap();
        has("b", made, gone, gone);
        assert_eq!(fs.times("a").unwrap().modified, moved);
        fs.mkdir("a/ordner").unwrap();
        give(fs, "a/ordner", THEN, THEN);
        let moved = later();
        fs.rename_dir("a/ordner", "b/ordner").unwrap();
        has("b/ordner", THEN, THEN, moved);
    });
    e2fsck(&img, &["-fn"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_link_is_no_way_to_the_times_of_another_file() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("times-link");
    let src = dir.join("src");
    for folder in ["zelle", "dienst"] {
        std::fs::create_dir_all(src.join(folder)).unwrap();
    }
    std::fs::write(src.join("dienst/geheim"), "x").unwrap();
    std::os::unix::fs::symlink("../dienst", src.join("zelle/hinauf")).unwrap();
    std::os::unix::fs::symlink("../dienst/geheim", src.join("zelle/datei")).unwrap();
    let img = mkfs(&dir, &["-b", "1024"], "16M", Some(&src));
    set_disk(std::fs::read(&img).unwrap());
    let fs = Ext4::probe(0, 0).unwrap().plain();
    assert!(fs.open_rw());
    let before = fs.times("dienst/geheim");
    // through a folder that is a link: nothing there
    assert!(fs.set_times("zelle/hinauf/geheim", |_| Ok::<_, ()>((1, 1))).is_err());
    // the last name is a link: the link itself
    give(&fs, "zelle/datei", THEN, THEN);
    assert_eq!(fs.times("zelle/datei").unwrap().modified, THEN);
    // and who asks what it is may refuse: nothing is written
    let mut seen = 0;
    let refused = fs.set_times("dienst/geheim", |n| {
        seen = n.uid;
        Err::<(Ns, Ns), i64>(-1)
    });
    assert_eq!(refused, Ok(Err(-1)));
    assert_eq!(seen, fs.lookup("dienst/geheim").unwrap().1.uid);
    assert_eq!(fs.times("dienst/geheim"), before);
    assert!(fs.settle());
    std::fs::write(&img, crate::disk()).unwrap();
    e2fsck(&img, &["-fn"]);
    let _ = std::fs::remove_dir_all(dir);
}
