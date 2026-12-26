//! The kernel's ext4 with its journal under power cuts (OFFEN-PLAN 7.35 (a)): a disk with a volatile
//! write cache may keep any selection of what was written since the last flush, sector by sector.
//! Every such state must be whole – for e2fsck after it replayed the journal (as Linux does), and
//! for the kernel's own replay – and hold what a `sync` had confirmed.
//!
//! Blocks that were taken for a change, and the journal's own, go out without an order of their own
//! (`driver::write_new`): on a partition with checksums such a sector may be unreadable after a cut. Here it holds
//! noise for e2fsck, and the kernel gets an error like there: whoever counts on it is found out.

use crate::driver::{mark, Told, TOLD, TORN};
use crate::writer_tests::{mkfs, mkfs_as, scratch, ONE};
use crate::{disk, set_disk, Ext4, Ns, SECOND};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// xorshift: the same states in every run.
struct Dice(u64);
impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Per file the contents it had, each with the mark it was written after; `None`: removed.
type History = BTreeMap<String, Vec<(usize, Option<Vec<u8>>)>>;

fn content(i: usize) -> Vec<u8> {
    let len = [0, 700, 5000, 40_000, 300_000][i % 5] + i * 13;
    (0..len).map(|k| (k * 7 + i * 31 + k / 1000) as u8).collect()
}

/// The time the odd round `i` gives the file it wrote.
fn given(i: usize) -> Ns {
    (1_300_000_000 + i as Ns) * SECOND + 123_456_789
}

/// A workload as a system has it; the record of the disk and what each file held when.
fn work(fs: &Ext4, rounds: usize) -> History {
    let mut h = History::new();
    let mut step = 0;
    let mut note = |name: String, c: Option<Vec<u8>>, step: usize| {
        h.entry(name).or_default().push((step, c));
    };
    fs.mkdir("ordner").unwrap();
    for i in 0..rounds {
        step += 1;
        mark(step);
        // in the record's order: a content may show up from the moment its writing starts
        let name = format!("ordner/f{}", i % 7);
        note(name.clone(), Some(content(i)), step);
        fs.write_file(&name, &content(i)).unwrap();
        if i % 2 == 1 {
            fs.set_times(&name, |_| Ok::<_, ()>((given(i), given(i)))).unwrap().unwrap();
        }
        if i % 3 == 0 {
            fs.mkdir(&format!("ordner/unter{i}")).unwrap();
            fs.symlink(&format!("ordner/link{i}"), "irgendwohin", (0, 0))
                .unwrap();
        }
        if i % 4 == 1 {
            // the save of an editor: a new file, renamed over the old one
            let (from, to) = (format!("ordner/neu{i}"), "ordner/einstellung".to_string());
            note(from.clone(), Some(content(i + 1)), step);
            fs.write_file(&from, &content(i + 1)).unwrap();
            note(to.clone(), Some(content(i + 1)), step);
            note(from.clone(), None, step);
            fs.rename_file(&from, &to).expect("journal").unwrap();
        }
        if i % 5 == 4 {
            let gone = format!("ordner/f{}", (i + 3) % 7);
            if fs.lookup(&gone).is_some() {
                note(gone.clone(), None, step);
                fs.unlink(&gone).unwrap();
            }
            fs.rename_dir(&format!("ordner/unter{}", i / 3 * 3), &format!("bewegt{i}")).unwrap();
        }
        if i % 6 == 2 {
            let name = "ordner/gross".to_string();
            note(name.clone(), Some(content(i * 5 + 4)), step);
            let mut sp = fs.spool_begin(&name).unwrap();
            let data = content(i * 5 + 4);
            fs.spool_append(&mut sp, &data).unwrap();
            fs.spool_finish(sp, data.len() as u64).unwrap();
        }
        if i % 2 == 0 {
            assert!(fs.sync());
            step += 1;
            mark(step);
        }
        if i % 16 == 15 {
            assert!(fs.settle());
        }
    }
    h
}

/// e2fsck: replay the journal (what Linux does at the mount), then a full check that changes nothing.
pub(crate) fn linux_finds_it_whole(img: &Path) -> Result<(), String> {
    let run = |args: &[&str]| {
        let o = Command::new("e2fsck").args(args).arg(img).output().expect("e2fsck");
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        (
            o.status.code().unwrap_or(99),
            text + &String::from_utf8_lossy(&o.stderr),
        )
    };
    let (code, text) = run(&["-y", "-E", "journal_only"]);
    if code > 1 || text.contains("orrupt") || text.contains("nvalid") {
        return Err(format!("journal: {code} {text}"));
    }
    match run(&["-fn"]) {
        (0, _) => Ok(()),
        (code, text) => Err(format!("check: {code} {text}")),
    }
}

/// What the files hold is something that was written, and nothing older than the last `sync`.
fn contents_fit(fs: &Ext4, h: &History, synced: usize, reached: usize) -> Result<(), String> {
    for (name, all) in h {
        let there = fs.lookup(name).map(|(_, n)| fs.read(&n, 64 << 20));
        // the last content of the time before the sync, and everything begun since
        let from = all.iter().rposition(|v| v.0 < synced);
        let since = all[from.unwrap_or(0)..].iter().filter(|v| v.0 <= reached);
        let mut may: Vec<Option<&Vec<u8>>> = since.map(|v| v.1.as_ref()).collect();
        if from.is_none() {
            may.push(None);
        }
        // a file written piece by piece: its new name is a change of its own, before the content
        let empty = Vec::new();
        if name == "ordner/gross" {
            may.push(Some(&empty));
        }
        if !may.contains(&there.as_ref()) {
            let len = there.map(|t| t.len());
            return Err(format!(
                "{name}: {len:?} bytes fit nothing written since mark {synced}"
            ));
        }
    }
    Ok(())
}

/// A file has the time of its writing or the one it was given: that one, once a `sync` said so.
fn times_fit(fs: &Ext4, h: &History, rounds: usize, synced: usize) -> Result<(), String> {
    for i in (1..rounds).step_by(2) {
        let name = format!("ordner/f{}", i % 7);
        let node = fs.lookup(&name).map(|(_, n)| n);
        let Some(node) = node.filter(|n| fs.read(n, 64 << 20) == content(i)) else {
            continue;
        };
        let written = h[&name].iter().rfind(|v| v.1.as_ref() == Some(&content(i))).unwrap().0;
        let has = node.times.modified;
        let now = crate::syscall::wall_ns() as Ns;
        if has != given(i) && (written < synced || has != now) {
            return Err(format!("{name}: {has}, not {} (sync {synced})", given(i)));
        }
    }
    Ok(())
}

/// A disk after a power cut, and its sectors that cannot be read.
struct Cut {
    disk: Vec<u8>,
    torn: BTreeSet<u64>,
}

impl Cut {
    /// The kernel finds it so.
    fn put_in(&self) {
        set_disk(self.disk.clone());
        TORN.lock().clone_from(&self.torn);
    }
}

/// The disk after a power cut in the middle of the replay of `state`.
fn replay_cut(state: &Cut, dice: &mut Dice) -> Cut {
    state.put_in();
    *TOLD.lock() = Some(Vec::new());
    let opened = Ext4::probe(0, 0).is_some_and(|f| f.open_rw());
    let told = TOLD.lock().take().unwrap();
    let (mut out, mut torn) = (state.disk.clone(), state.torn.clone());
    if !opened {
        return Cut { disk: out, torn };
    }
    let cut = dice.below(told.len() + 1);
    let safe = told[..cut].iter().rposition(|t| matches!(t, Told::Flush)).unwrap_or(0);
    for (i, t) in told[..cut].iter().enumerate() {
        let (Told::Write(lba, data) | Told::New(lba, data)) = t else {
            continue;
        };
        for (k, s) in data.chunks(512).enumerate() {
            if i < safe || dice.below(2) == 0 {
                out[(*lba as usize + k) * 512..][..512].copy_from_slice(s);
                torn.remove(&(*lba + k as u64));
            }
        }
    }
    Cut { disk: out, torn }
}

/// Counts of states with a finding: by e2fsck, by the kernel's own replay, by the contents.
#[derive(Debug, Default, PartialEq)]
struct Found {
    linux: usize,
    own: usize,
    contents: usize,
}

/// The disk while the record runs: what a flush made durable, and what was written since, sector by
/// sector in every version.
struct Medium<'a> {
    fixed: Vec<u8>,
    open: BTreeMap<u64, Vec<&'a [u8]>>,
    /// Sectors written as new since the last flush.
    new: BTreeSet<u64>,
    /// The last mark reached, and the last one all of which is durable.
    reached: usize,
    synced: usize,
}

impl<'a> Medium<'a> {
    fn take(&mut self, told: &'a [Told], flushes: bool) {
        for t in told {
            match t {
                Told::Write(lba, data) | Told::New(lba, data) => {
                    for (at, s) in (*lba..).zip(data.chunks(512)) {
                        self.open.entry(at).or_default().push(s);
                        // (written over like any other: the checksums' own flush came first)
                        if matches!(t, Told::New(..)) {
                            self.new.insert(at);
                        } else {
                            self.new.remove(&at);
                        }
                    }
                }
                Told::Flush if flushes => {
                    self.new.clear();
                    for (s, v) in std::mem::take(&mut self.open) {
                        self.fixed[s as usize * 512..][..512].copy_from_slice(v[v.len() - 1]);
                    }
                }
                Told::Flush => {}
                Told::Mark(n) => {
                    // marks after a sync are odd ones of the pairs `work` makes: told apart by the flush
                    if self.open.is_empty() {
                        self.synced = *n;
                    }
                    self.reached = *n;
                }
            }
        }
    }

    /// What a power cut may leave: of every sector not durable yet any version, or none that can be read.
    fn cut(&self, dice: &mut Dice) -> Cut {
        let (mut state, mut torn) = (self.fixed.clone(), BTreeSet::new());
        for (s, v) in &self.open {
            let sector = &mut state[*s as usize * 512..][..512];
            if self.new.contains(s) && dice.below(2) == 0 {
                sector.fill_with(|| dice.below(256) as u8);
                torn.insert(*s);
                continue;
            }
            let k = dice.below(v.len() + 1);
            if k > 0 {
                sector.copy_from_slice(v[k - 1]);
            }
        }
        Cut { disk: state, torn }
    }
}

/// Runs [`work`] on the disk `before`: everything that went to the disk, and what the files held when.
/// Without a cut the result is whole.
fn record(img: &Path, before: Vec<u8>, rounds: usize) -> (Vec<Told>, History) {
    set_disk(before);
    *TOLD.lock() = Some(Vec::new());
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.open_rw());
    let h = work(&fs, rounds);
    let told = TOLD.lock().take().unwrap();
    drop(fs);
    std::fs::write(img, disk()).unwrap();
    linux_finds_it_whole(img).expect("without a cut");
    (told, h)
}

/// `states` cuts at random places of the record of `rounds` rounds on a volume of `kind`.
fn cuts(
    dir: &Path,
    kind: &str,
    opts: &[&str],
    rounds: usize,
    states: usize,
    seed: u64,
    flushes: bool,
) -> Found {
    let img = mkfs_as(kind, dir, opts, "24M", None);
    let before = std::fs::read(&img).unwrap();
    let (told, h) = record(&img, before.clone(), rounds);
    let mut dice = Dice(seed);
    let mut at: Vec<usize> = (0..states).map(|_| 1 + dice.below(told.len())).collect();
    at.sort_unstable();
    let mut medium = Medium {
        fixed: before,
        open: BTreeMap::new(),
        new: BTreeSet::new(),
        reached: 0,
        synced: 0,
    };
    let (mut next, mut found, mut said) = (0, Found::default(), 0);
    for cut in at {
        medium.take(&told[next..cut], flushes);
        next = cut;
        let state = medium.cut(&mut dice);
        std::fs::write(&img, &state.disk).unwrap();
        let mut say = |what: &str, e: String| {
            said += 1;
            if said <= 4 && flushes {
                println!("cut before {cut} of {} ({what}): {e}", told.len());
            }
        };
        if let Err(e) = linux_finds_it_whole(&img) {
            found.linux += 1;
            say("e2fsck", e);
        }
        // the kernel's own replay, itself cut somewhere and done again
        replay_cut(&state, &mut dice).put_in();
        let fs = Ext4::probe(0, 0).filter(|f| f.open_rw());
        let whole = fs.as_ref().ok_or("not opened".to_string()).and_then(|_| {
            std::fs::write(&img, disk()).unwrap();
            linux_finds_it_whole(&img)
        });
        if let Err(e) = whole {
            found.own += 1;
            say("own replay", e);
        }
        if let Some(Err(e)) = fs.map(|f| {
            contents_fit(&f, &h, medium.synced, medium.reached)?;
            times_fit(&f, &h, rounds, medium.synced)
        }) {
            found.contents += 1;
            say("contents", e);
        }
    }
    found
}

fn every_cut_is_whole(tag: &str, kind: &str, opts: &[&str]) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch(tag);
    let found = cuts(&dir, kind, opts, 60, 250, 0x1234_5678_9ABC_DEF1, true);
    assert_eq!(found, Found::default());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_power_cut_leaves_a_whole_file_system_1k() {
    every_cut_is_whole("cut1k", "ext4", &["-b", "1024"]);
}

#[test]
fn every_power_cut_leaves_a_whole_file_system_4k() {
    every_cut_is_whole("cut4k", "ext4", &["-b", "4096"]);
}

#[test]
fn every_power_cut_leaves_a_whole_file_system_without_checksums() {
    every_cut_is_whole("cutnosum", "ext4", &["-b", "1024", "-O", "^metadata_csum,^64bit"]);
}

/// The journal of an ext3 has block numbers itself (until 24.12.2026 it was left aside: every change went
/// straight to its places).
#[test]
fn every_power_cut_leaves_a_whole_ext3() {
    every_cut_is_whole("cutext3", "ext3", &["-b", "1024"]);
    every_cut_is_whole("cutext3-4k", "ext3", &["-b", "4096"]);
}

/// The counter-check of the model: a disk that ignores the flushes loses data in it.
#[test]
fn a_disk_that_ignores_flushes_is_found_out() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("cutlie");
    let found = cuts(&dir, "ext4", &["-b", "1024"], 40, 40, 99, false);
    assert!(found.linux > 0 && found.own > 0, "{found:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A file larger than the free space is changed in its own blocks, as without a journal: what the first
/// attempt took and gave back is there for its tree. And blocks that wait for a durable change are had
/// again when nothing else is left.
#[test]
fn a_nearly_full_disk_goes_on() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("full");
    let img = mkfs(&dir, &["-b", "1024"], "32M", None);
    set_disk(std::fs::read(&img).unwrap());
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.open_rw());
    let big = |n: usize| (0..17 << 20).map(|i| (i * n) as u8).collect::<Vec<u8>>();
    fs.write_file("gross", &big(3)).unwrap();
    for n in [5, 7, 9] {
        fs.write_file("gross", &big(n)).unwrap();
        assert!(fs.read(&fs.lookup("gross").unwrap().1, 64 << 20) == big(n));
    }
    fs.unlink("gross").unwrap();
    // its blocks wait; the next file needs them
    fs.write_file("neu", &big(11)).unwrap();
    assert!(fs.write_file("zuviel", &vec![1; 20 << 20]).is_err());
    assert!(fs.lookup("zuviel").is_none(), "a refused change leaves nothing");
    fs.write_file("klein", b"geht noch").unwrap();
    assert!(fs.settle());
    std::fs::write(&img, disk()).unwrap();
    linux_finds_it_whole(&img).unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

/// A stick prepared by hand: a journal in use with bytes changed at random – opening it ends with an
/// answer, never a panic or a loop, and what follows (reading, writing) too.
#[test]
fn a_damaged_journal_never_stops_the_kernel() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("hostile");
    let mut dice = Dice(0xFEED_F00D_1234);
    for opts in [["-O", "^metadata_csum,^64bit"], ["-O", "metadata_csum"]] {
        let img = mkfs(&dir, &[opts[0], opts[1], "-b", "1024"], "12M", None);
        set_disk(std::fs::read(&img).unwrap());
        let fs = Ext4::probe(0, 0).unwrap();
        assert!(fs.open_rw());
        work(&fs, 9);
        let (state, places) = (disk(), fs.journal_places());
        drop(fs);
        for round in 0..200 {
            let mut bad = state.clone();
            for _ in 0..1 + dice.below(30) {
                // half of the bytes in the first blocks: superblock and descriptors
                let near = if dice.below(2) == 0 { 4 } else { 200 };
                let block = places + dice.below(near) as u64;
                let at = block as usize * 1024 + dice.below(if near == 4 { 64 } else { 1024 });
                bad[at] = [0, 1, 0xFF, dice.below(256) as u8][dice.below(4)];
            }
            set_disk(bad);
            let Some(fs) = Ext4::probe(0, 0) else { continue };
            if fs.open_rw() {
                let _ = fs.write_file("danach", &content(round));
                let _ = fs.unlink("ordner/f1");
                let _ = fs.settle();
            }
            let _ = fs.lookup("ordner/f2").map(|(_, n)| fs.read(&n, 1 << 20));
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// How every program of the system replaces a file (`atomic::write`: a new name, its mode, the bytes,
/// `fsync`, the rename, `fsync` of the directory), on file systems as the system and its tests make them.
#[test]
fn a_file_is_replaced_by_a_rename() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let kinds: [&[&str]; 3] = [
        &["-O", "^metadata_csum,^uninit_bg", "-m", "0"],
        &[],
        &["-b", "1024"],
    ];
    for (k, opts) in kinds.iter().enumerate() {
        let dir = scratch(&format!("umbenennen{k}"));
        let img = mkfs(&dir, opts, "64M", None);
        set_disk(std::fs::read(&img).unwrap());
        let fs = Ext4::probe(0, 0).unwrap();
        assert!(fs.open_rw());
        fs.mkdir("state").unwrap();
        fs.set_attr("state", 0o700, 0, 0).unwrap();
        fs.mkdir("state/manifests").unwrap();
        for i in 0..40 {
            let (new, old) = (
                format!("state/manifests/.app{}.toml.new", i % 5),
                format!("state/manifests/app{}.toml", i % 5),
            );
            fs.write_file(&new, b"").unwrap();
            fs.set_attr(&new, 0o600, 836, 836).unwrap();
            fs.write_file(&new, &content(i)).unwrap();
            assert!(fs.sync());
            fs.rename_file(&new, &old).expect("journal").unwrap();
            assert!(fs.sync());
            let (_, inode) = fs.lookup(&old).unwrap();
            assert_eq!((inode.mode & 0o7777, inode.uid, inode.gid), (0o600, 836, 836));
            assert!(fs.read(&inode, 1 << 20) == content(i));
            assert!(fs.lookup(&new).is_none());
        }
        // what may not be there is moved away before (the launcher's program folders): "not there" is
        // an answer of its own, not a failure of the disk, and it changes nothing
        let missing = fs.rename_file("state/fehlt", "state/manifests/app1.toml");
        assert_eq!(missing, Some(Err(crate::msg::EXT4_NOT_FOUND)));
        let no_folder = fs.rename_file("state/manifests/app1.toml", "gibtsnicht/x");
        assert_eq!(no_folder, Some(Err(crate::msg::EXT4_NO_DIR)));
        let onto = fs.rename_file("state/manifests/app1.toml", "state/manifests");
        assert_eq!(onto, Some(Err(crate::msg::EXT4_IS_DIR)));
        assert!(fs.lookup("state/manifests/app1.toml").is_some());
        assert!(fs.settle());
        std::fs::write(&img, disk()).unwrap();
        linux_finds_it_whole(&img).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A new small file with `fsync` costs one transaction: its name, its mode and its bytes go to the
/// medium together, with two flushes (before and after the commit block; OFFEN-PLAN 7.35 (b)).
#[test]
fn a_new_file_with_fsync_costs_two_flushes() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = scratch("flushes");
    let img = mkfs(&dir, &[], "64M", None);
    set_disk(std::fs::read(&img).unwrap());
    let fs = Ext4::probe(0, 0).unwrap();
    assert!(fs.open_rw());
    // the journal is taken into use with the first change
    fs.write_file("erste", b"1").unwrap();
    assert!(fs.sync());
    *TOLD.lock() = Some(Vec::new());
    for i in 0..10 {
        let name = format!("n{i}");
        fs.write_file(&name, b"").unwrap();
        fs.set_attr(&name, 0o600, 0, 0).unwrap();
        fs.write_file(&name, &content(2)).unwrap();
        assert!(fs.sync());
    }
    let told = TOLD.lock().take().unwrap();
    let flushes = told.iter().filter(|t| matches!(t, Told::Flush)).count();
    assert_eq!(flushes, 20);
    let _ = std::fs::remove_dir_all(dir);
}

/// A superblock that is gone while the file system is in use: every change is refused, and what stands
/// there is not made to look right again – with the change waiting in memory, and with none. Once a
/// change could not be written the file system says that it takes no more (`statfs`, `EROFS`).
#[test]
fn a_lost_superblock_ends_writing() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    for waiting in [false, true] {
        let dir = scratch("sb-lost");
        let img = mkfs(&dir, &["-b", "1024"], "16M", None);
        set_disk(std::fs::read(&img).unwrap());
        let fs = Ext4::probe(0, 0).unwrap();
        assert!(fs.open_rw() && !fs.stopped());
        if waiting {
            fs.mkdir("vorher").unwrap();
        }
        let mut damaged = disk();
        damaged[1024 + 56..1024 + 58].fill(0);
        set_disk(damaged.clone());
        assert_eq!(fs.mkdir("eins").is_ok(), waiting);
        assert!(!waiting || !fs.sync() && fs.stopped());
        assert!(fs.mkdir("zwei").is_err() || !fs.sync());
        assert!(disk()[1024..2048] == damaged[1024..2048], "{waiting}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
