//! Large files that are read while they are replaced or removed (`ext4/hold.rs`): the reader sees what it
//! opened, on a disk written full since, and the room is there again when it is done.

use crate::journal_tests::linux_finds_it_whole;
use crate::writer_tests::{mkfs, scratch, ONE};
use crate::{disk, set_disk, Ext4};

const FILM: usize = 9_000_123;

fn film() -> Vec<u8> {
    (0..FILM).map(|i| (i * 7 + i / 4096) as u8).collect()
}

fn opened(tag: &str) -> (std::path::PathBuf, std::path::PathBuf, Ext4) {
    let dir = scratch(tag);
    let img = mkfs(&dir, &["-b", "4096"], "40M", None);
    set_disk(std::fs::read(&img).unwrap());
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.open_rw());
    fs.write_file("davor", &[1; 70_000]).unwrap();
    fs.write_file("film", &film()).unwrap();
    assert!(fs.sync());
    (dir, img, fs)
}

/// Everything free is written, in files of 1 MiB.
fn fill(fs: &Ext4) {
    let mut n = 0;
    while fs.write_file(&format!("fueller{n}"), &[0xEE; 1 << 20]).is_ok() {
        n += 1;
        assert!(fs.sync());
    }
    assert!(n > 10, "{n}");
}

fn whole_and_gone(dir: std::path::PathBuf, img: &std::path::Path, fs: &Ext4) {
    // the reader is done: its room is there
    fs.write_file("danach", &vec![7; 8 << 20]).unwrap();
    assert!(fs.settle());
    std::fs::write(img, disk()).unwrap();
    linux_finds_it_whole(img).unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_reader_keeps_the_file_it_opened() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for how in ["unlink", "write", "rename", "cut"] {
        let (dir, img, fs) = opened(&format!("hold-{how}"));
        let l = fs.layout("film", 1).unwrap();
        match how {
            "unlink" => fs.unlink("film").unwrap(),
            "write" => fs.write_file("film", b"neu").unwrap(),
            "cut" => fs.truncate("film", 5000).unwrap(),
            _ => {
                fs.write_file("neu", b"neu").unwrap();
                fs.rename_file("neu", "film").unwrap().unwrap();
            }
        }
        // on the disk its blocks are free at once: a power cut now leaves nothing behind
        assert!(fs.sync());
        std::fs::write(&img, disk()).unwrap();
        linux_finds_it_whole(&img).unwrap();
        fill(&fs);
        let mut back = Vec::new();
        for (_, start, len) in &l.runs {
            back.extend(fs.blocks(*start, *len).unwrap());
        }
        back.truncate(FILM);
        let mut want = film();
        if how == "cut" {
            // the rest of its last block is emptied: that is still the file itself
            want[5000..8192].fill(0);
        }
        assert!(back == want, "{how}");
        drop(l);
        whole_and_gone(dir, &img, &fs);
    }
}

/// The same for a file opened to be written piece by piece.
#[test]
fn a_file_removed_while_it_grows_hits_nobody() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (dir, img, fs) = opened("hold-grow");
    let mut grown = fs.spool_open("film").unwrap();
    fs.unlink("film").unwrap();
    assert!(fs.sync());
    fill(&fs);
    let mut back = vec![0; FILM];
    fs.spool_read(&grown.spool, 0, &mut back).unwrap();
    assert!(back == film());
    assert!(fs.spool_overwrite(&mut grown.spool, 0, &[1; 9000]).is_err());
    fs.spool_abort(grown.spool);
    whole_and_gone(dir, &img, &fs);
}
