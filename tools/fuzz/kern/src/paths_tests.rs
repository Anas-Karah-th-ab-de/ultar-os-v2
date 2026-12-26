//! What a path names, kept from one look to the next (`ext4/paths.rs`): asked again it costs nothing, and after every
//! change it is what a walk from the root finds.

use crate::kern::ext4::{cache_clear, cache_drop, cache_text};
use crate::writer_tests::{e2fsck, mkfs, on_disk, scratch, ONE};
use crate::Ext4;

/// Numbers that look random and are the same in every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// The number behind `name` in `/proc/ultar/ext4`.
pub(crate) fn counted(name: &str) -> u64 {
    let text = cache_text();
    let mut words = text.split_whitespace();
    words.find(|w| *w == name).expect(name);
    words.next().unwrap().parse().unwrap()
}

/// Blocks asked for since the start, from the cache or from the disk.
pub(crate) fn blocks() -> u64 {
    counted("treffer") + counted("fehlgriffe")
}

/// The deepest folder of the first two tests, and every path on the way there.
const DEEP: &str = "a/b/c/d/e/f/g/h";

fn deep(fs: &Ext4) -> Vec<String> {
    let ends = DEEP.match_indices('/').map(|(i, _)| i).chain([DEEP.len()]);
    let parts: Vec<String> = ends.map(|i| DEEP[..i].to_owned()).collect();
    for p in &parts {
        fs.mkdir(p).unwrap();
    }
    parts
}

#[test]
fn a_path_asked_again_reads_nothing() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("pfad-wieder");
    let img = mkfs(&dir, &["-b", "4096"], "16M", None);
    on_disk(&img, |fs| {
        deep(fs);
        fs.write_file(&format!("{DEEP}/datei"), b"x").unwrap();
        let ask = || {
            let there = fs.lookup(&format!("{DEEP}/datei")).is_some();
            let not = fs.lookup(&format!("/{DEEP}/keine")).is_some();
            let time = fs.times(&format!("{DEEP}/datei")).is_some();
            let link = fs.link_at(&format!("{DEEP}/datei")).is_some();
            (there, not, time, link)
        };
        assert_eq!(ask(), (true, false, true, false));
        let before = blocks();
        for _ in 0..50 {
            assert_eq!(ask(), (true, false, true, false));
        }
        assert_eq!(blocks() - before, 0, "asked again");
    });
    let _ = std::fs::remove_dir_all(dir);
}

/// The path walk of a cell asks for every folder above a file: each is one step from the one before.
#[test]
fn the_folders_of_a_path_are_one_step_each() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("pfad-schritt");
    let img = mkfs(&dir, &["-b", "4096"], "16M", None);
    on_disk(&img, |fs| {
        let parts = deep(fs);
        let cost = |p: &str| {
            let before = blocks();
            assert!(fs.lookup(p).is_some(), "{p}");
            blocks() - before
        };
        // (a change: nothing is known any more)
        fs.set_attr("a", 0o755, 0, 0).unwrap();
        let first = cost(&parts[0]);
        for p in &parts[1..] {
            assert!(cost(p) <= first + 1, "{p}");
        }
    });
    let _ = std::fs::remove_dir_all(dir);
}

/// A journal that cannot be written any more takes the changes that waited with it: what they made is not there.
#[test]
fn what_went_with_a_lost_journal_is_not_known() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("pfad-verloren");
    let img = mkfs(&dir, &["-b", "1024"], "16M", None);
    crate::set_disk(std::fs::read(&img).unwrap());
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.open_rw());
    fs.mkdir("vorher").unwrap();
    assert!(fs.lookup("vorher").is_some());
    let whole = crate::disk();
    crate::driver::BLOCK.lock()[0].truncate(4096);
    assert!(!fs.sync(), "nothing can be written there");
    crate::driver::BLOCK.lock()[0] = whole;
    assert!(fs.lookup("vorher").is_none());
    let _ = std::fs::remove_dir_all(dir);
}

/// A volume may be looked at before its journal is taken up: what the replay brings counts from then on.
#[test]
fn what_a_replay_brings_is_there() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("pfad-nachgeholt");
    let img = mkfs(&dir, &["-b", "1024"], "16M", None);
    crate::set_disk(std::fs::read(&img).unwrap());
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.open_rw());
    fs.mkdir("neu").unwrap();
    assert!(fs.sync());
    // the power goes here: the journal has it, the folder's own block does not
    let cut = crate::disk();
    drop(fs);
    cache_clear();
    crate::set_disk(cut);
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.lookup("neu").is_none(), "it is home already");
    assert!(fs.open_rw());
    assert!(fs.lookup("neu").is_some());
    let _ = std::fs::remove_dir_all(dir);
}

const FOLDERS: [&str; 5] = ["a", "a/b", "a/b/c", "d", "d/e"];
const NAMES: [&str; 4] = ["f", "g", "b", "l"];

/// Every path the changes below may touch, through folders and links, and some ways to write one.
fn watched() -> Vec<String> {
    let mut all: Vec<String> = ["", "/", "a/../d/f", "./a", "a//b/", "l/f", "l/b/c/f", "/g"]
        .map(String::from)
        .into();
    all.extend(NAMES.map(String::from));
    for f in FOLDERS {
        all.push(f.to_owned());
        all.extend(NAMES.iter().map(|n| format!("{f}/{n}")));
    }
    all
}

/// All a program can hear about what `path` names.
fn says(fs: &Ext4, path: &str) -> String {
    let node = fs.lookup(path).map(|(ino, n)| {
        let first = fs.read(&n, 16);
        (
            ino,
            n.mode,
            n.size,
            n.uid,
            n.gid,
            n.is_dir().then_some(0).or(Some(first.len())),
            first,
        )
    });
    let (link, time, links) = (fs.link_at(path), fs.times(path), fs.ino_links(path));
    format!("{node:?} {link:?} {time:?} {links:?}")
}

/// Whether the way to `path` leads over a link.
fn by_link(fs: &Ext4, path: &str) -> bool {
    path.match_indices('/')
        .any(|(i, _)| fs.link_at(&path[..i]).is_some())
}

/// One change of a kind and on paths chosen by `rng`; whether it was refused does not matter here.
fn change(fs: &Ext4, rng: &mut Rng) {
    let mut pick = |from: &[String]| from[rng.below(from.len() as u64) as usize].clone();
    let all: Vec<String> = watched().split_off(8);
    let (p, q) = (pick(&all), pick(&all));
    let n = rng.below(9000);
    let data = vec![b'0' + (n % 10) as u8; n as usize];
    let mode = 0o400 + (n % 0o400) as u16;
    let _ = match rng.below(14) {
        0..=2 => fs.write_file(&p, &data),
        3 | 4 => fs.mkdir(&p),
        5 | 6 => fs.unlink(&p),
        // (a folder never goes below itself: `rename` refuses that before it comes here, on paths without links)
        7 if !q.starts_with(&format!("{p}/")) && !by_link(fs, &q) => fs.rename_dir(&p, &q),
        7 | 8 => fs.rename_file(&p, &q).unwrap_or(Ok(())),
        9 => fs.link(&p, &q),
        10 => {
            let to = ["a", "/d", "../d/f", "g", "nirgends"][(n % 5) as usize];
            fs.symlink(&p, to, (n as u32 % 3, 0))
        }
        11 => fs.set_attr(&p, mode, n as u32, 7),
        12 => fs.truncate(&p, n / 3).map(|_| ()),
        // piece by piece, and a change that is taken back as a whole
        _ if n.is_multiple_of(2) => fs.spool_begin(&p).and_then(|mut s| {
            fs.spool_append(&mut s, &vec![b'p'; 8192])?;
            fs.spool_finish(s, 8192)
        }),
        _ => fs.op(|| {
            fs.write_file(&p, &data)?;
            let _ = fs.lookup(&p);
            fs.unlink(&q)?;
            Err::<(), _>("taken back")
        }),
    };
    if rng.below(8) == 0 {
        let _ = fs.sync();
    }
}

/// What is known after a change is what a walk from the root finds, whatever was asked before it.
#[test]
fn after_every_change_a_path_says_what_a_new_look_finds() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for (i, opts) in [
        &["-b", "4096"][..],
        &["-b", "1024", "-O", "^has_journal"],
        &["-b", "4096", "-I", "256", "-O", "inline_data"],
    ]
    .iter()
    .enumerate()
    {
        let dir = scratch(&format!("pfad-zufall-{i}"));
        let img = mkfs(&dir, opts, "16M", None);
        on_disk(&img, |fs| {
            for f in FOLDERS {
                fs.mkdir(f).unwrap();
            }
            let paths = watched();
            let mut rng = Rng(0x2512_2026 + i as u64);
            let mut found = 0;
            for step in 0..200 {
                change(fs, &mut rng);
                // (the machine is short of memory now and then)
                if step % 17 == 0 {
                    cache_drop();
                }
                let known: Vec<String> = paths.iter().map(|p| says(fs, p)).collect();
                for (p, known) in paths.iter().zip(known) {
                    cache_clear();
                    let new = says(fs, p);
                    assert_eq!(known, new, "{opts:?}, step {step}: {p}");
                    found += usize::from(new.starts_with("Some"));
                }
                // everything is known again before the next change
                paths.iter().for_each(|p| drop(says(fs, p)));
            }
            assert!(found > 1000, "too little there to tell: {found}");
        });
        e2fsck(&img, &["-fn"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
