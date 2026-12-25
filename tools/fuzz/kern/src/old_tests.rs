//! File systems whose files have no extents (OFFEN-PLAN 3.9): ext2, ext3, and an ext4 that was one of them.
//! Everything the writer does there is checked by `e2fsck` after every step, read back by the reader
//! and by `debugfs`, and leaves as many free blocks as there were when all of it is removed again.

use crate::writer_tests::{
    debugfs, e2fsck, free_blocks, mkfs, mkfs_as, on_disk, revision_0, run, scratch, ONE,
};
use crate::Ext4;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Kind, options: block sizes, inode sizes, with and without a journal and types in the entries;
/// the one without features is of revision 0.
const KINDS: [(&str, &[&str]); 7] = [
    ("ext2", &["-b", "1024"]),
    ("ext2", &["-b", "4096", "-O", "^filetype"]),
    ("ext2", &["-b", "1024", "-I", "128", "-O", "none"]),
    ("ext3", &["-b", "1024"]),
    ("ext3", &["-b", "2048", "-I", "128"]),
    ("ext3", &["-b", "4096"]),
    ("ext4", &["-b", "1024", "-O", "^extent,^64bit"]),
];

fn bytes(len: usize, salt: usize) -> Vec<u8> {
    (0..len).map(|k| (k * 7 + k / 1021 + salt) as u8).collect()
}

/// What the files hold, by their path.
type Model = BTreeMap<String, Vec<u8>>;

/// Runs `f` on the volume and checks it: `e2fsck`, then every file, also with `debugfs`.
fn step(img: &Path, model: &mut Model, what: &str, f: impl FnOnce(&Ext4, &mut Model)) {
    on_disk(img, |fs| f(fs, model));
    println!("{what}");
    e2fsck(img, &["-fn"]);
    on_disk(img, |fs| {
        for (name, want) in model.iter() {
            let (_, node) = fs.lookup(name).unwrap_or_else(|| panic!("{what}: {name} is gone"));
            assert_eq!(node.size, want.len() as u64, "{what}: {name}");
            assert!(fs.read_res(&node, 64 << 20).unwrap() == *want, "{what}: {name}");
        }
    });
    let out = img.with_extension("dump");
    for (name, want) in model.iter().filter(|m| !m.1.is_empty()) {
        debugfs(img, &format!("dump /{name} {}\n", out.display()), false);
        assert!(std::fs::read(&out).unwrap() == *want, "{what}: {name}, read by debugfs");
    }
}

/// The file `name` is overwritten, then continued: the way of `ofile/large.rs`.
fn grow(fs: &Ext4, name: &str, model: &mut Model, over: (usize, &[u8]), more: &[u8]) {
    let grown = fs.spool_open(name).unwrap();
    let have = model.get_mut(name).unwrap();
    let mut sp = grown.spool;
    let base = have.len() - grown.tail.len();
    assert_eq!(grown.tail, have[base..]);
    assert!(over.0 + over.1.len() <= base);
    fs.spool_overwrite(&mut sp, over.0 as u64, over.1).unwrap();
    have[over.0..over.0 + over.1.len()].copy_from_slice(over.1);
    have.extend_from_slice(more);
    fs.spool_append(&mut sp, &have[base..]).unwrap();
    fs.spool_finish(sp, have.len() as u64).unwrap();
}

/// Files that end around every step of the map, replaced, grown, overwritten and cut.
fn files(img: &Path, bs: usize, model: &mut Model) {
    let (direct, one) = (12 * bs, (12 + bs / 4) * bs);
    let sizes = [0, 1, direct, direct + 1, one - 1, one, one + 1, one + 5 * bs + 7];
    step(img, model, "new files", |fs, model| {
        fs.mkdir("ordner").unwrap();
        for (i, n) in sizes.into_iter().enumerate() {
            let name = format!("ordner/datei{i}");
            fs.write_file(&name, &bytes(n, i)).unwrap();
            model.insert(name, bytes(n, i));
        }
    });
    step(img, model, "new content", |fs, model| {
        for (i, n) in sizes.into_iter().rev().enumerate() {
            let name = format!("ordner/datei{i}");
            fs.write_file(&name, &bytes(n, 50 + i)).unwrap();
            model.insert(name, bytes(n, 50 + i));
        }
    });
    step(img, model, "piece by piece", |fs, model| {
        let data = bytes(direct + 3000, 9);
        let mut sp = fs.spool_begin("stueck").unwrap();
        fs.spool_append(&mut sp, &data[..8 * bs]).unwrap();
        fs.spool_append(&mut sp, &data[8 * bs..]).unwrap();
        fs.spool_finish(sp, data.len() as u64).unwrap();
        model.insert("stueck".into(), data);
    });
    step(img, model, "over the second step", |fs, model| {
        grow(fs, "stueck", model, (bs + 5, &bytes(2 * bs, 77)), &bytes(one, 78));
    });
    step(img, model, "in place", |fs, model| {
        grow(fs, "stueck", model, (11 * bs + 1, &bytes(3 * bs, 79)), &[]);
    });
    for len in [one + bs + 1, one, direct + 1, direct, 5 * bs + 3, 0] {
        step(img, model, &format!("cut to {len}"), |fs, model| {
            fs.truncate("stueck", len as u64).unwrap();
            model.get_mut("stueck").unwrap().truncate(len);
        });
    }
}

/// A folder over many blocks, moved; links; names given anew.
fn names(img: &Path, model: &mut Model) {
    let long = format!("ordner/{}", "x".repeat(90));
    step(img, model, "many names", |fs, model| {
        fs.mkdir("viele").unwrap();
        for i in 0..260 {
            let name = format!("viele/eintrag-{i:04}-mit-einem-laengeren-namen");
            fs.write_file(&name, &bytes(i % 40, i)).unwrap();
            model.insert(name, bytes(i % 40, i));
        }
        // (one of the system, one an app made: owner and group stand in the inode, past 16 bits too)
        fs.symlink("kurz", "ordner/datei1", (0, 0)).unwrap();
        fs.symlink("lang", &long, (70_001, 20_002)).unwrap();
    });
    step(img, model, "moved", |fs, model| {
        fs.rename_dir("viele", "ordner/bewegt").unwrap();
        let there: Vec<_> = model.keys().filter(|k| k.starts_with("viele/")).cloned().collect();
        for old in there {
            let data = model.remove(&old).unwrap();
            model.insert(old.replace("viele/", "ordner/bewegt/"), data);
        }
        fs.link("ordner/datei2", "zweiter-name").unwrap();
        model.insert("zweiter-name".into(), model["ordner/datei2"].clone());
        assert_eq!(fs.link_at("kurz"), Some(("ordner/datei1".into(), 0, 0)));
        assert_eq!(fs.link_at("lang"), Some((long.clone(), 70_001, 20_002)));
        // by name alone where there is a journal, else the kernel copies
        if let Some(done) = fs.rename_file("ordner/datei3", "ordner/datei4") {
            done.unwrap();
            let data = model.remove("ordner/datei3").unwrap();
            model.insert("ordner/datei4".into(), data);
        }
    });
}

/// Removes everything the steps made.
fn clear(img: &Path, model: &mut Model) {
    step(img, model, "removed", |fs, model| {
        for name in model.keys().map(String::as_str).chain(["kurz", "lang"]) {
            fs.unlink(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        model.clear();
        for dir in ["ordner/bewegt", "ordner"] {
            fs.unlink(dir).unwrap();
        }
    });
}

#[test]
fn file_systems_without_extents_are_written() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (k, (kind, opts)) in KINDS.into_iter().enumerate() {
        println!("== {kind} {opts:?}");
        let dir = scratch(&format!("alt{k}"));
        let img = mkfs_as(kind, &dir, opts, "48M", None);
        if opts.contains(&"none") {
            revision_0(&img);
        }
        let bs = opts[opts.iter().position(|o| *o == "-b").unwrap() + 1].parse().unwrap();
        let before = free_blocks(&img);
        let mut model = Model::new();
        files(&img, bs, &mut model);
        names(&img, &mut model);
        clear(&img, &mut model);
        assert_eq!(free_blocks(&img).len(), before.len(), "{kind} {opts:?}: blocks without an owner");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// 80 MiB in 1-KiB blocks: three levels of numbers, written in pieces and changed far behind.
#[test]
fn a_file_three_levels_deep() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("alt-tief");
    let img = mkfs_as("ext3", &dir, &["-b", "1024"], "120M", None);
    let before = free_blocks(&img).len();
    let mut data = bytes(80 << 20, 3);
    on_disk(&img, |fs| {
        let mut sp = fs.spool_begin("gross").unwrap();
        for piece in data.chunks(5 << 20) {
            fs.spool_append(&mut sp, piece).unwrap();
        }
        fs.spool_finish(sp, data.len() as u64).unwrap();
    });
    e2fsck(&img, &["-fn"]);
    let at = (12 + 256 + 65536) * 1024 - 700;
    on_disk(&img, |fs| {
        let grown = fs.spool_open("gross").unwrap();
        let mut sp = grown.spool;
        data[at..at + 5000].fill(0xEE);
        fs.spool_overwrite(&mut sp, at as u64, &[0xEE; 5000]).unwrap();
        data.extend_from_slice(&[0xDD; 12345]);
        fs.spool_append(&mut sp, &[0xDD; 12345]).unwrap();
        fs.spool_finish(sp, data.len() as u64).unwrap();
        // the kernel's way to large files: parts of it, by its place on the disk
        let places = fs.layout("gross", 1 << 20).expect("a layout");
        assert_eq!(places.runs.iter().map(|r| r.2).sum::<u64>(), (data.len() as u64).div_ceil(1024));
    });
    e2fsck(&img, &["-fn"]);
    let out = dir.join("dump");
    debugfs(&img, &format!("dump /gross {}\n", out.display()), false);
    assert!(std::fs::read(&out).unwrap() == data);
    // cut back over all three levels, and gone
    for len in [(12 + 256 + 65536) * 1024 + 1, (12 + 256) * 1024 + 5, 7000] {
        on_disk(&img, |fs| fs.truncate("gross", len).unwrap());
        e2fsck(&img, &["-fn"]);
    }
    on_disk(&img, |fs| {
        let (_, node) = fs.lookup("gross").unwrap();
        assert!(fs.read(&node, 1 << 20) == data[..7000]);
        fs.unlink("gross").unwrap();
    });
    e2fsck(&img, &["-fn"]);
    assert_eq!(free_blocks(&img).len(), before);
    let _ = std::fs::remove_dir_all(dir);
}

/// An ext4 that was an ext3: its files keep their numbers until they are written, then they get extents.
#[test]
fn old_files_of_an_ext4_get_extents_when_they_are_written() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("alt-ext4");
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    let old = bytes(700_000, 5);
    for name in ["bleibt", "ersetzt", "waechst", "kurz", "weg"] {
        std::fs::write(src.join(name), &old).unwrap();
    }
    let img = mkfs(&dir, &["-b", "1024", "-O", "^extent,^64bit"], "32M", Some(&src));
    run(Command::new("tune2fs").args(["-O", "extent"]).arg(&img));
    let mut model: Model = ["bleibt", "ersetzt", "waechst", "kurz", "weg"].map(|n| (n.to_string(), old.clone())).into();
    let extents = |fs: &Ext4, name: &str| fs.lookup(name).unwrap().1.flags & 0x80000 != 0;
    step(&img, &mut model, "written", |fs, model| {
        assert!(!extents(fs, "ersetzt"), "the files are old ones");
        fs.write_file("ersetzt", b"neu").unwrap();
        model.insert("ersetzt".into(), b"neu".to_vec());
        grow(fs, "waechst", model, (100_000, &[1; 5000]), &bytes(90_000, 6));
        fs.truncate("kurz", 300_001).unwrap();
        model.get_mut("kurz").unwrap().truncate(300_001);
        fs.unlink("weg").unwrap();
        model.remove("weg");
        assert!(!extents(fs, "bleibt"));
        assert!(["ersetzt", "waechst", "kurz"].iter().all(|n| extents(fs, n)));
    });
    let _ = std::fs::remove_dir_all(dir);
}

/// What is no file keeps what stands in its inode: a device was freed as the block of its number, a pipe, a
/// device or a link was given content, and every one of them got the type of a file under a new name.
#[test]
fn devices_and_pipes_have_no_blocks() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (kind, features) in [("ext4", "^metadata_csum"), ("ext4", "metadata_csum"), ("ext3", "dir_index")] {
        let dir = scratch("geraete");
        let img = mkfs_as(kind, &dir, &["-b", "1024", "-O", features], "16M", None);
        // (block 0x0801 and 0x1905 = 2049 and 6405: both of this volume, one taken, one free)
        let cmds = "mknod platte b 8 1\nmknod leitung p\nmknod zeichen c 25 5\nmknod weg b 8 1\n";
        debugfs(&img, cmds, true);
        on_disk(&img, |fs| {
            fs.symlink("zeiger", "irgendwohin", (0, 0)).unwrap();
            // (`stat` gave every link the time the system had started, VM 25.12.2026)
            let made = fs.times("zeiger").unwrap().modified / crate::SECOND;
            assert_eq!(made as u64, crate::syscall::epoch_secs());
        });
        e2fsck(&img, &["-fn"]);
        let before = free_blocks(&img);
        on_disk(&img, |fs| {
            for name in ["platte", "leitung", "zeichen", "zeiger"] {
                assert_eq!(fs.write_file(name, b"Inhalt"), Err(crate::msg::EXT4_NOT_FILE), "{name}");
                assert!(fs.spool_begin(name).is_err() && fs.spool_open(name).is_err(), "{name}");
                if name != "zeiger" {
                    fs.link(name, &format!("{name}-zwei")).unwrap();
                }
                fs.rename_file(name, &format!("{name}-neu")).expect("journal").unwrap();
            }
            fs.unlink("weg").unwrap();
        });
        e2fsck(&img, &["-fn"]);
        assert_eq!(free_blocks(&img), before);
        on_disk(&img, |fs| {
            for name in ["platte", "leitung", "zeichen"] {
                fs.unlink(&format!("{name}-neu")).unwrap();
                fs.unlink(&format!("{name}-zwei")).unwrap();
            }
            fs.unlink("zeiger-neu").unwrap();
        });
        e2fsck(&img, &["-fn"]);
        assert_eq!(free_blocks(&img), before);
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A volume with the files `eins` and `zwei` that share one block of attributes, and the free blocks before.
fn shared_attributes(dir: &Path, opts: &[&str]) -> PathBuf {
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    for name in ["eins", "zwei"] {
        std::fs::write(src.join(name), bytes(5000, 1)).unwrap();
    }
    let img = mkfs(dir, opts, "16M", Some(&src));
    // too long for the inode
    let value = "w".repeat(700);
    debugfs(&img, &format!("ea_set eins user.notiz {value}\n"), true);
    let stat = debugfs(&img, "stat eins\n", false);
    let block = stat.split("File ACL: ").nth(1).and_then(|s| s.split_whitespace().next()).unwrap();
    let count = stat.split("Blockcount: ").nth(1).and_then(|s| s.split_whitespace().next()).unwrap();
    assert_ne!(block, "0", "{stat}");
    debugfs(&img, &format!("sif zwei file_acl {block}\nsif zwei blocks {count}\n"), true);
    // e2fsck counts two inodes for it now
    e2fsck(&img, &["-fy"]);
    e2fsck(&img, &["-fn"]);
    img
}

/// The block with an inode's attributes counts in its size, stays with it when it is written, is given
/// back with the last inode that has it – not before, and not never.
#[test]
fn a_block_of_attributes_goes_with_its_last_inode() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for features in ["^metadata_csum", "metadata_csum", "^extent,^64bit,^metadata_csum"] {
        let dir = scratch("attribute");
        let img = shared_attributes(&dir, &["-b", "1024", "-O", features]);
        let before = free_blocks(&img).len();
        on_disk(&img, |fs| fs.write_file("eins", &bytes(9000, 2)).unwrap());
        e2fsck(&img, &["-fn"]);
        assert_eq!(free_blocks(&img).len(), before - 4);
        on_disk(&img, |fs| fs.unlink("eins").unwrap());
        e2fsck(&img, &["-fn"]);
        assert_eq!(free_blocks(&img).len(), before + 5, "the file, not the attributes");
        on_disk(&img, |fs| fs.unlink("zwei").unwrap());
        e2fsck(&img, &["-fn"]);
        assert_eq!(free_blocks(&img).len(), before + 5 + 5 + 1, "and those");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A file over 2 GiB on an old volume that never had one: the superblock says so afterwards. One without
/// features (revision 0) refuses it.
#[test]
fn the_first_file_over_2_gib_is_noted() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (kind, opts, fits) in [
        ("ext3", &["-b", "4096", "-O", "^large_file,^resize_inode"][..], true),
        ("ext2", &["-b", "4096", "-I", "128", "-O", "none"][..], false),
    ] {
        let dir = scratch("alt-2g");
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::File::create(src.join("loch")).unwrap().set_len((2 << 30) - 4096).unwrap();
        let img = mkfs_as(kind, &dir, opts, "16M", Some(&src));
        if !fits {
            revision_0(&img);
        }
        let has = |img: &Path| run(Command::new("dumpe2fs").arg("-h").arg(img)).contains("large_file");
        assert!(!has(&img));
        on_disk(&img, |fs| {
            let grown = fs.spool_open("loch").unwrap();
            let (mut sp, len) = (grown.spool, grown.size + 8192);
            fs.spool_append(&mut sp, &[5; 8192]).unwrap();
            let done = fs.spool_finish(sp, len);
            assert_eq!(done, if fits { Ok(()) } else { Err(crate::msg::EXT4_TOO_BIG) });
        });
        e2fsck(&img, &["-fn"]);
        assert_eq!(has(&img), fits);
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Volumes prepared by hand – maps that name anything, broken attributes and folders in the inode, wrong
/// fields everywhere: every call ends with an answer, never with a panic (an overflow is one here), a loop
/// or a list no memory holds.
#[test]
fn damaged_old_volumes_never_stop_the_kernel() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("alt-schaden");
    let src = dir.join("src");
    std::fs::create_dir_all(src.join("ordner")).unwrap();
    for (name, len) in [("ordner/a", 40), ("ordner/b", 90), ("mittel", 20_000), ("gross", 400_000), ("weg", 300_000)] {
        std::fs::write(src.join(name), bytes(len, len)).unwrap();
    }
    std::os::unix::fs::symlink("y".repeat(70), src.join("lang")).unwrap();
    let mut seed = 0x2026_1224_0309u64;
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for (kind, opts) in [
        ("ext2", ["-b", "1024", "-O", "^resize_inode"]),
        ("ext3", ["-b", "1024", "-J", "size=1"]),
        ("ext4", ["-b", "1024", "-O", "inline_data,^extent,^64bit,^has_journal,^metadata_csum"]),
        ("ext4", ["-b", "1024", "-O", "inline_data,^has_journal,^metadata_csum"]),
    ] {
        let img = mkfs_as(kind, &dir, &opts, "4M", Some(&src));
        let good = std::fs::read(&img).unwrap();
        // the bytes that are set in the first 1.5 MiB: superblock, descriptors, inodes, maps, folders
        let set: Vec<usize> = (1024..1536 << 10).filter(|&i| good[i] != 0).collect();
        let inodes: Vec<usize> = set.iter().copied().filter(|i| *i < 128 << 10).collect();
        for round in 0..400 {
            let mut bad = good.clone();
            for _ in 0..1 + below(12) {
                let at = if below(3) == 0 { set[below(set.len())] } else { inodes[below(inodes.len())] };
                bad[at + below(4)] = [0, 1, 0x80, 0xFF, below(256) as u8][below(5)];
            }
            crate::set_disk(bad);
            let Some(fs) = Ext4::probe(0, 0) else { continue };
            let open = fs.open_rw();
            for name in ["", "ordner", "ordner/a", "ordner/b", "mittel", "gross", "weg", "lang"] {
                let _ = (fs.link_at(name), fs.layout(name, 0).map(|l| l.runs.len()));
                let _ = fs.lookup(name).map(|(_, n)| (fs.read_res(&n, 1 << 20), fs.entries(&n)));
            }
            if !open {
                continue;
            }
            if let Ok(mut grown) = fs.spool_open("gross") {
                let _ = fs.spool_overwrite(&mut grown.spool, 100, &[1; 5000]);
                let _ = fs.spool_append(&mut grown.spool, &grown.tail);
                let _ = fs.spool_finish(grown.spool, grown.size);
            }
            let _ = fs.truncate("gross", 20_000);
            let _ = (fs.unlink("weg"), fs.unlink("lang"), fs.unlink("ordner/a"));
            let _ = (fs.write_file("ordner/neu", b"neu"), fs.write_file("mittel", &bytes(50_000, round)));
            let _ = (fs.mkdir("ordner/tief"), fs.rename_dir("ordner", "umzug"), fs.settle());
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}
