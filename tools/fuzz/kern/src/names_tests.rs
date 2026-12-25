//! Names in folders, kept over changes (`ext4/names.rs`): what that saves, and that it stays small.
//! Whether they are right after every change is asked in `paths_tests.rs`.

use crate::kern::ext4::cache_drop;
use crate::paths_tests::{blocks, counted};
use crate::writer_tests::{e2fsck, mkfs, on_disk, scratch, ONE};

/// A change makes every path unknown. The way to a file then leads over the names that are known, and
/// no folder on it is looked at again.
#[test]
fn a_change_leaves_the_names_on_the_way_known() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("namen-weg");
    let img = mkfs(&dir, &["-b", "4096"], "16M", None);
    let folders = ["a", "a/b", "a/b/c", "a/b/c/d", "a/b/c/d/e"];
    on_disk(&img, |fs| {
        folders.iter().for_each(|p| fs.mkdir(p).unwrap());
        fs.write_file("a/b/c/d/e/f", b"x").unwrap();
    });
    // (opened again: what waits for its place is not counted)
    on_disk(&img, |fs| {
        let look = |name: &str| {
            fs.set_attr("a", 0o755, 0, 0).unwrap();
            let before = blocks();
            let there = fs.lookup(&format!("a/b/c/d/e/{name}")).is_some();
            assert_eq!(there, name == "f");
            blocks() - before
        };
        let cost = ["f", "f", "g", "g"].map(look);
        // (the inode of `f` lies in a block that `set_attr` does not change)
        let known = cost[1..].iter().all(|c| *c <= 1);
        assert!(cost[0] >= folders.len() as u64 && known, "{cost:?} blocks");
    });
    let _ = std::fs::remove_dir_all(dir);
}

/// A change that is taken back takes the names along that it gave, and brings back those it took.
#[test]
fn a_change_that_is_taken_back_leaves_no_name() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("namen-zurueck");
    let img = mkfs(&dir, &["-b", "4096"], "16M", None);
    on_disk(&img, |fs| {
        fs.write_file("alt", b"x").unwrap();
        let old = fs.lookup("alt").unwrap().0;
        let undone = fs.op(|| {
            fs.write_file("neu", b"y")?;
            fs.unlink("alt")?;
            fs.mkdir("ordner")?;
            assert!(fs.lookup("neu").is_some() && fs.lookup("alt").is_none());
            Err::<(), _>("taken back")
        });
        assert!(undone.is_err());
        assert_eq!(fs.lookup("alt").map(|f| f.0), Some(old));
        assert!(fs.lookup("neu").is_none() && fs.lookup("ordner").is_none());
    });
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_names_take_little_room() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("namen-zahl");
    let img = mkfs(&dir, &["-b", "4096"], "16M", None);
    on_disk(&img, |fs| {
        fs.mkdir("viele").unwrap();
        for i in 0..5000 {
            assert!(fs.lookup(&format!("viele/{i}")).is_none());
            assert!(counted("namen") <= 4096);
        }
        assert!(counted("namen") > 500);
        cache_drop();
        assert_eq!(counted("namen"), 0, "short of memory");
        // nobody fills the memory with names no ext4 can have
        for i in 1000..1100 {
            assert!(fs.lookup(&format!("viele/{}", "x".repeat(i))).is_none());
        }
        assert!(counted("namen") <= 1);
        // a folder takes the names in it along: another one may get its number
        let ask = || (0..50).for_each(|i| assert!(fs.lookup(&format!("viele/{i}")).is_none()));
        ask();
        let known = counted("namen");
        fs.unlink("viele").unwrap();
        assert!(counted("namen") <= known - 50);
        fs.mkdir("neu").unwrap();
        fs.write_file("neu/7", b"x").unwrap();
        assert!(fs.lookup("neu/7").is_some() && fs.lookup("viele/7").is_none());
    });
    e2fsck(&img, &["-fn"]);
    let _ = std::fs::remove_dir_all(dir);
}
