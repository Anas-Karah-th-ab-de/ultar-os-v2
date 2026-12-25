//! Files, folders and links whose bytes lie in their inode (`inline_data`, OFFEN-PLAN 3.9), made by
//! `mke2fs -d`: read as they are, changed without damage, checked by `e2fsck` after every step. And what the
//! writer does not know: such a file system is read and not written.

use crate::writer_tests::{debugfs, e2fsck, free_blocks, mkfs, on_disk, run, scratch, ONE};
use crate::{disk, set_disk, Ext4};
use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn bytes(len: usize) -> Vec<u8> {
    (0..len).map(|k| (k * 11 + 3) as u8).collect()
}

/// Lengths around what fits: the first 60 bytes, the rest of an inode of 256 and of 1024 bytes.
const SIZES: [usize; 9] = [0, 1, 59, 60, 61, 100, 130, 700, 5000];

fn volume(tag: &str, isize: &str, features: &str) -> (PathBuf, PathBuf) {
    let dir = scratch(tag);
    let src = dir.join("src");
    std::fs::create_dir_all(src.join("ordner/tief")).unwrap();
    std::fs::create_dir_all(src.join("leer")).unwrap();
    for n in SIZES {
        std::fs::write(src.join(format!("datei{n}")), bytes(n)).unwrap();
    }
    for name in ["ordner/a", "ordner/bb", "ein-laengerer-name", "noch-einer"] {
        std::fs::write(src.join(name), name).unwrap();
    }
    std::os::unix::fs::symlink("x".repeat(80), src.join("zeiger")).unwrap();
    let img = mkfs(&dir, &["-b", "1024", "-I", isize, "-O", features], "16M", Some(&src));
    second_part(&img, isize.parse().unwrap());
    e2fsck(&img, &["-fn"]);
    (dir, img)
}

/// The word behind `label` in `text`.
fn word<'a>(text: &'a str, label: &str) -> &'a str {
    text.split(label).nth(1).and_then(|t| t.split_whitespace().next()).unwrap().trim_end_matches(',')
}

/// Second names of two files in the second part of the folder `ordner`, as Linux makes it when the first
/// one is full (`mke2fs` gives such a folder a block).
fn second_part(img: &Path, isize: usize) {
    let (more, more_len) = (["ein-laengerer-name", "noch-einer"], 48usize);
    let mut value = vec![0u8; more_len];
    for (name, at, len) in [(more[0], 0, 28u16), (more[1], 28, 20)] {
        let ino: u32 = word(&debugfs(img, &format!("stat {name}\n"), false), "Inode: ").parse().unwrap();
        value[at..at + 4].copy_from_slice(&ino.to_le_bytes());
        value[at + 4..at + 6].copy_from_slice(&len.to_le_bytes());
        value[at + 6..at + 8].copy_from_slice(&[name.len() as u8, 1]);
        value[at + 8..at + 8 + name.len()].copy_from_slice(name.as_bytes());
    }
    let place = debugfs(img, "imap ordner\n", false);
    let block: usize = word(&place, "located at block ").parse().unwrap();
    let offset = usize::from_str_radix(word(&place, "offset 0x"), 16).unwrap();
    let mut image = std::fs::read(img).unwrap();
    let raw = &mut image[block * 1024 + offset..][..isize];
    assert_eq!(raw[35] & 0x10, 0x10, "in its inode");
    raw[4..8].copy_from_slice(&(60 + more_len as u32).to_le_bytes());
    let first = 128 + usize::from(raw[128]) + 4;
    raw[first..].fill(0);
    raw[first - 4..first].copy_from_slice(&0xEA02_0000u32.to_le_bytes());
    raw[first..first + 2].copy_from_slice(&[4, 7]);
    raw[first + 2..first + 4].copy_from_slice(&((isize - more_len - first) as u16).to_le_bytes());
    raw[first + 8..first + 12].copy_from_slice(&(more_len as u32).to_le_bytes());
    raw[first + 16..first + 20].copy_from_slice(b"data");
    raw[isize - more_len..].copy_from_slice(&value);
    std::fs::write(img, image).unwrap();
    // (`-n`: the checksum of the folder's inode is written anew with it)
    let cmds = img.with_extension("cmds");
    let two = more.map(|n| format!("sif {n} links_count 2\n")).concat();
    std::fs::write(&cmds, two + "sif ordner generation 7\n").unwrap();
    run(Command::new("debugfs").args(["-n", "-w", "-f"]).arg(&cmds).arg(img));
}

fn inline(fs: &Ext4, path: &str) -> bool {
    fs.lookup(path).unwrap().1.flags & 0x1000_0000 != 0
}

fn content(fs: &Ext4, path: &str) -> Vec<u8> {
    fs.read_res(&fs.lookup(path).expect(path).1, 1 << 20).expect(path)
}

fn names(fs: &Ext4, path: &str) -> BTreeSet<String> {
    fs.entries(&fs.lookup(path).unwrap().1).unwrap().into_iter().map(|e| e.0).collect()
}

const FORMS: [(&str, &str); 3] =
    [("256", "inline_data"), ("1024", "inline_data"), ("256", "inline_data,^metadata_csum,^extent,^64bit")];

#[test]
fn content_in_the_inode_is_read() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (isize, features) in FORMS {
        let (dir, img) = volume("inline-lesen", isize, features);
        // mke2fs keeps the owner of what it takes in: whoever runs this
        let me = std::fs::metadata(&dir).unwrap();
        let (uid, gid) = (me.uid(), me.gid());
        on_disk(&img, |fs| {
            for n in SIZES {
                let name = format!("datei{n}");
                assert!(content(fs, &name) == bytes(n), "{isize} {name}");
            }
            assert!(inline(fs, "datei61") && inline(fs, "ordner") && !inline(fs, "datei5000"));
            let want = ["a", "bb", "ein-laengerer-name", "noch-einer", "tief"];
            assert_eq!(names(fs, "ordner"), want.map(String::from).into());
            assert!(names(fs, "ordner/tief").is_empty());
            assert_eq!(content(fs, "ordner/noch-einer"), b"noch-einer");
            assert_eq!(fs.link_at("zeiger"), Some(("x".repeat(80), uid, gid)));
        });
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn content_in_the_inode_is_replaced() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (isize, features) in FORMS {
        let (dir, img) = volume("inline-datei", isize, features);
        // an attribute of the person beside it
        debugfs(&img, "ea_set datei61 user.n mein\n", true);
        let before = free_blocks(&img).len();
        on_disk(&img, |fs| {
            for n in SIZES {
                fs.write_file(&format!("datei{n}"), &bytes(n + 1)).unwrap();
            }
            let mut sp = fs.spool_begin("ordner/a").unwrap();
            fs.spool_append(&mut sp, &bytes(3000)).unwrap();
            fs.spool_finish(sp, 3000).unwrap();
            fs.set_attr("ordner/bb", 0o600, 5, 6).unwrap();
        });
        e2fsck(&img, &["-fn"]);
        on_disk(&img, |fs| {
            for n in SIZES {
                assert!(content(fs, &format!("datei{n}")) == bytes(n + 1), "{isize} {n}");
                assert!(!inline(fs, &format!("datei{n}")));
            }
            assert!(content(fs, "ordner/a") == bytes(3000));
            assert_eq!(content(fs, "ordner/bb"), b"ordner/bb");
            for n in SIZES {
                fs.unlink(&format!("datei{n}")).unwrap();
            }
            fs.unlink("ordner/a").unwrap();
            fs.unlink("zeiger").unwrap();
        });
        e2fsck(&img, &["-fn"]);
        // what had no block before gave none back: only `datei5000` (5), and what was too long for 256 bytes
        let freed = free_blocks(&img).len() - before;
        assert_eq!(freed, if isize == "256" { 5 + 2 } else { 5 }, "{isize}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn an_attribute_beside_the_content_stays() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (dir, img) = volume("inline-attribut", "256", "inline_data");
    debugfs(&img, "ea_set datei61 user.n mein\n", true);
    on_disk(&img, |fs| fs.write_file("datei61", &bytes(2000)).unwrap());
    e2fsck(&img, &["-fn"]);
    let kept = debugfs(&img, "ea_list datei61\n", false);
    assert!(kept.contains("user.n (4) = \"mein\"") && !kept.contains("system.data"), "{kept}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_folder_in_its_inode_takes_and_loses_names() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (isize, features) in FORMS {
        let (dir, img) = volume("inline-ordner", isize, features);
        let before = free_blocks(&img).len();
        // names out of both of its parts, where they are: no block is needed
        on_disk(&img, |fs| {
            for name in ["ordner/a", "ordner/noch-einer"] {
                fs.unlink(name).unwrap();
            }
            assert_eq!(fs.unlink("ordner/fehlt"), Err(crate::msg::EXT4_NOT_FOUND));
            assert!(inline(fs, "ordner"));
            assert_eq!(names(fs, "ordner"), ["bb", "ein-laengerer-name", "tief"].map(String::from).into());
        });
        e2fsck(&img, &["-fn"]);
        assert_eq!(free_blocks(&img).len(), before);
        // moved with what is in it: the folder above it stands in its inode
        on_disk(&img, |fs| fs.rename_dir("ordner/tief", "leer/tief").unwrap());
        e2fsck(&img, &["-fn"]);
        // new names, more than fit: it gets a block, then another
        on_disk(&img, |fs| {
            for i in 0..60 {
                fs.write_file(&format!("ordner/neu-{i:03}-mit-einem-laengeren-namen"), b"x").unwrap();
            }
            fs.mkdir("ordner/neuer-ordner").unwrap();
            assert!(!inline(fs, "ordner") && inline(fs, "leer/tief"));
            assert_eq!(content(fs, "ordner/ein-laengerer-name"), b"ein-laengerer-name");
        });
        e2fsck(&img, &["-fn"]);
        on_disk(&img, |fs| {
            assert_eq!(names(fs, "ordner").len(), 2 + 60 + 1);
            for name in names(fs, "ordner") {
                fs.unlink(&format!("ordner/{name}")).unwrap();
            }
            fs.unlink("ordner").unwrap();
            assert_eq!(fs.unlink("leer"), Err(crate::msg::EXT4_NOT_EMPTY));
            fs.unlink("leer/tief").unwrap();
            fs.unlink("leer").unwrap();
        });
        e2fsck(&img, &["-fn"]);
        assert_eq!(free_blocks(&img).len(), before, "{isize} {features}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A folder in its inode on a volume without a free block still loses names.
#[test]
fn a_full_volume_loses_names_from_a_folder_in_its_inode() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (dir, img) = volume("inline-voll", "256", "inline_data");
    on_disk(&img, |fs| {
        let mut n = 1usize << 24;
        let mut k = 0;
        while n >= 1024 {
            k += 1;
            if fs.write_file(&format!("fuellung{k}"), &vec![1; n]).is_err() {
                n /= 2;
            }
        }
        assert!(fs.write_file("ordner/neu", b"x").is_err());
        fs.unlink("ordner/bb").unwrap();
        assert!(inline(fs, "ordner") && fs.lookup("ordner/bb").is_none());
    });
    e2fsck(&img, &["-fn"]);
    let _ = std::fs::remove_dir_all(dir);
}

/// The volume at `img` is read, and nothing on it changes.
fn only_read(img: &Path, what: &str) {
    let before = std::fs::read(img).unwrap();
    set_disk(before.clone());
    let fs = Ext4::probe(0, 0).unwrap_or_else(|| panic!("{what}: not read either"));
    assert!(!fs.open_rw() && !fs.writable(), "{what} is written");
    assert_eq!(content(&fs, "datei"), b"lesbar", "{what}");
    assert!(fs.settle() && disk() == before, "{what}: changed");
}

#[test]
fn unknown_features_leave_a_file_system_alone() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("merkmale");
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("datei"), "lesbar").unwrap();
    for features in ["quota", "project,quota", "ea_inode", "mmp"] {
        let img = mkfs(&dir, &["-b", "1024", "-O", features], "16M", Some(&src));
        only_read(&img, features);
    }
    let img = mkfs(&dir, &["-b", "1024"], "16M", Some(&src));
    run(Command::new("tune2fs").args(["-O", "read-only"]).arg(&img));
    only_read(&img, "read-only");
    // bits nobody knows yet, in both fields (without checksums: only the superblock says so)
    for (at, bit) in [(96usize, 0x8000_0000u32), (100, 0x4000_0000), (100, 0x80), (96, 1), (76, 2)] {
        let img = mkfs(&dir, &["-b", "1024", "-O", "^metadata_csum"], "16M", Some(&src));
        let mut image = std::fs::read(&img).unwrap();
        let field = &mut image[1024 + at..1024 + at + 4];
        let old = u32::from_le_bytes((&*field).try_into().unwrap());
        field.copy_from_slice(&(old | bit).to_le_bytes());
        std::fs::write(&img, &image).unwrap();
        only_read(&img, &format!("{at}: {bit:#x}"));
    }
    // the journal of another file system has no files at all
    let img = dir.join("journal");
    run(Command::new("mke2fs").args(["-q", "-F", "-b", "1024", "-O", "journal_dev"]).arg(&img).arg("8M"));
    set_disk(std::fs::read(&img).unwrap());
    assert!(Ext4::probe(0, 0).is_none());
    let _ = std::fs::remove_dir_all(dir);
}
