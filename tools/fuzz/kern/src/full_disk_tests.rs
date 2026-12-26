//! A full disk: what somebody deletes is room at once, for the next file already. Blocks a change gave back
//! are not used again before that change is durable (`ext4/journal.rs`, `Log::held`); when nothing else is
//! left, the change goes to the medium first, instead of a "no room" that is not true (N-170).

use crate::kern::ext4::NO_SPACE;
use crate::writer_tests::{e2fsck, mkfs, on_disk, scratch, ONE};
use crate::Ext4;

/// Files `name0`, `name1` … of `size` bytes, until there is no room; how many there are.
fn fill(fs: &Ext4, name: &str, size: usize) -> usize {
    for i in 0.. {
        match fs.write_file(&format!("{name}{i}"), &vec![i as u8; size]) {
            Ok(_) => {}
            Err(e) => {
                assert_eq!(e, NO_SPACE, "after {i}");
                return i;
            }
        }
    }
    unreachable!()
}

/// `data` as the kernel stores a large file: piece by piece, named at the end.
fn piecewise(fs: &Ext4, name: &str, data: &[u8]) -> Result<(), &'static str> {
    let mut sp = fs.spool_begin(name).unwrap();
    for piece in data.chunks(1 << 20) {
        if let Err(e) = fs.spool_append(&mut sp, piece) {
            fs.spool_abort(sp);
            return Err(e);
        }
    }
    fs.spool_finish(sp, data.len() as u64).map(|_| ())
}

#[test]
fn deleting_on_a_full_disk_makes_room_at_once() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for bs in ["1024", "4096"] {
        let dir = scratch("voll");
        let img = mkfs(&dir, &["-b", bs, "-m", "0"], "40M", None);
        on_disk(&img, |fs| {
            let big = vec![7; 16 << 20];
            fs.write_file("gross", &big).unwrap();
            fill(fs, "f", 1 << 20);
            fill(fs, "k", 1);
            for round in 0..12 {
                fs.unlink("gross").unwrap();
                let stored = match round % 3 {
                    0 => fs.write_file("gross", &big).map(|_| ()),
                    1 => piecewise(fs, "gross", &big),
                    // in two changes, the first of which takes less than what was there before
                    _ => fs
                        .write_file("vorab", &big[..3 << 20])
                        .and_then(|_| fs.unlink("vorab"))
                        .and_then(|_| fs.write_file("gross", &big).map(|_| ())),
                };
                assert_eq!(stored, Ok(()), "block size {bs}, round {round}");
                assert_eq!(fs.write_file("mehr", &big[..1 << 20]).err(), Some(NO_SPACE));
            }
            let node = fs.lookup("gross").unwrap().1;
            assert!(fs.read(&node, 17 << 20) == big);
        });
        e2fsck(&img, &["-fn"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn deleting_gives_an_inode_back_at_once() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("inodes-voll");
    let img = mkfs(&dir, &["-b", "1024", "-N", "128"], "16M", None);
    on_disk(&img, |fs| {
        let made = fill(fs, "f", 0);
        assert!(made > 90, "{made}");
        for i in 0..made {
            fs.unlink(&format!("f{i}")).unwrap();
            fs.write_file(&format!("neu{i}"), b"").unwrap();
            assert_eq!(fs.mkdir("ordner").err(), Some(NO_SPACE));
        }
    });
    e2fsck(&img, &["-fn"]);
    let _ = std::fs::remove_dir_all(dir);
}
