//! The backup on a drive: what is brought back is what was there, also of an earlier version; only
//! the passphrase opens it elsewhere; a run that breaks off leaves the versions as they were;
//! nothing of the person can be read on the drive.
#![allow(clippy::unwrap_used)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use ultar_backup::drive::Meter;
use ultar_backup::job::{Order, Outcome};
use ultar_backup::places::Places;
use ultar_backup::plan::Plan;
use ultar_backup::secret::Secret;
use ultar_backup::store::Store;
use ultar_backup::vault::{found, Fault, Vault, Version, FOLDER};

const WORDS: &str = "ein langer Satz am Abend";

struct World {
    dir: PathBuf,
}

impl World {
    fn new(name: &str) -> World {
        let dir = std::env::temp_dir().join(format!("ultar-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in [
            "areas/documents/Briefe",
            "areas/media-pictures",
            "stick",
            "back",
        ] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let world = World { dir };
        world.write("documents/Briefe/an Öğretmen.txt", b"geheim: Kontostand");
        world.write("documents/leer.txt", b"");
        world.write(
            "documents/\u{0631}\u{0633}\u{0627}\u{0644}\u{0629}.txt",
            "سلام".as_bytes(),
        );
        world.write("media-pictures/gross.bin", &noise(3_000_000, 7));
        world
    }

    fn area(&self, name: &str) -> PathBuf {
        self.dir.join("areas").join(name)
    }

    fn write(&self, rel: &str, bytes: &[u8]) {
        std::fs::write(self.area(rel), bytes).unwrap();
    }

    fn vault(&self) -> PathBuf {
        self.dir.join("stick").join(FOLDER).join("a1")
    }

    fn folders(&self) -> Vec<PathBuf> {
        vec![self.area("documents"), self.area("media-pictures")]
    }

    fn back(&self, name: &str) -> PathBuf {
        self.dir.join("back").join(name)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn meter() -> Arc<Meter> {
    Arc::default()
}

/// Bytes that do not compress.
fn noise(len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x as u8
    };
    (0..len).map(|_| next()).collect()
}

/// Every file below `dir` with its place in it and its bytes.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut open = vec![dir.to_owned()];
    while let Some(d) = open.pop() {
        for e in std::fs::read_dir(d).unwrap() {
            let path = e.unwrap().path();
            match path.is_dir() {
                true => open.push(path),
                false => {
                    let place = path.strip_prefix(dir).unwrap().to_owned();
                    out.push((place, std::fs::read(path).unwrap()));
                }
            }
        }
    }
    out.sort();
    out
}

#[test]
fn every_version_comes_back_as_it_was() {
    let w = World::new("versions");
    let vault = Vault::create(&w.vault(), WORDS, meter()).unwrap();
    let key = vault.key();
    assert_eq!(vault.versions().unwrap(), []);
    let first = vault.run(&w.folders(), 10).unwrap();
    assert_eq!(
        (first.changed, first.unread, first.version.files),
        (4, 0, 4)
    );
    assert!(first.added > 2_900_000, "{first:?}");
    let before = files(&w.area("documents"));
    w.write("documents/leer.txt", b"nicht mehr leer");
    std::fs::remove_file(w.area("documents/Briefe/an Öğretmen.txt")).unwrap();
    let again = Vault::open(&w.vault(), key.show(), meter()).unwrap();
    let second = again.run(&w.folders(), 10).unwrap();
    assert_eq!((second.changed, second.version.files), (1, 3));
    assert!(second.added < 100_000, "only what is new: {}", second.added);
    // on another device, with the passphrase alone
    assert_eq!(found(&w.dir.join("stick")), [w.vault()]);
    let other = || Vault::unlock(&w.vault(), WORDS, meter()).unwrap();
    let versions = other().versions().unwrap();
    let ids: Vec<&str> = versions.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, [&second.version.id, &first.version.id], "newest first");
    assert_eq!(versions[1].folders, w.folders());
    other()
        .restore(ids[1], &w.area("documents"), &w.back("alt"))
        .unwrap();
    assert_eq!(files(&w.back("alt")), before);
    other()
        .restore(ids[0], &w.area("documents"), &w.back("neu"))
        .unwrap();
    assert_eq!(files(&w.back("neu")), files(&w.area("documents")));
    let pictures = w.area("media-pictures");
    other()
        .restore(ids[0], &pictures, &w.back("bilder"))
        .unwrap();
    assert_eq!(files(&w.back("bilder")), files(&pictures));
    assert_eq!(other().check(), Ok(()));
}

#[test]
fn only_the_passphrase_opens_it_and_nothing_can_be_read_on_the_drive() {
    let w = World::new("closed");
    let vault = Vault::create(&w.vault(), WORDS, meter()).unwrap();
    vault.run(&w.folders(), 10).unwrap();
    let wrong = Vault::unlock(&w.vault(), "ein langer Satz am Morgen", meter());
    assert_eq!(wrong.err(), Some(Fault::Passphrase));
    let other = Vault::create(&w.dir.join("stick").join(FOLDER).join("b2"), WORDS, meter());
    let strange = Vault::open(&w.vault(), other.unwrap().key().show(), meter());
    assert!(strange.is_err(), "the key of another backup");
    for (name, bytes) in files(&w.dir.join("stick")) {
        let name = name.to_string_lossy();
        assert!(!name.contains("Briefe") && !name.contains("txt"), "{name}");
        for secret in ["Kontostand", "Briefe", "documents", "leer.txt"] {
            let secret = secret.as_bytes();
            let seen = bytes.windows(secret.len()).any(|w| w == secret);
            assert!(!seen, "{name} tells {:?}", String::from_utf8_lossy(secret));
        }
    }
}

#[test]
fn a_run_that_is_ended_leaves_the_versions_as_they_were() {
    let w = World::new("ended");
    let vault = Vault::create(&w.vault(), WORDS, meter()).unwrap();
    let key = vault.key();
    let first = vault.run(&w.folders(), 10).unwrap();
    w.write("media-pictures/noch.bin", &noise(24_000_000, 9));
    let stop = meter();
    let vault = Vault::open(&w.vault(), key.show(), stop.clone()).unwrap();
    let run = {
        let folders = w.folders();
        std::thread::spawn(move || vault.run(&folders, 10))
    };
    while stop.done.load(Ordering::Relaxed) == 0 && !run.is_finished() {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    stop.stop.store(true, Ordering::Relaxed);
    assert_eq!(run.join().unwrap().err(), Some(Fault::Stopped));
    let open = || Vault::open(&w.vault(), key.show(), meter()).unwrap();
    let versions = open().versions().unwrap();
    assert_eq!(versions, std::slice::from_ref(&first.version));
    assert_eq!(open().check(), Ok(()));
    // the next run goes through, and nothing half is left
    let next = open().run(&w.folders(), 10).unwrap();
    assert_eq!(next.version.files, 5);
    let names = files(&w.dir.join("stick"));
    assert!(
        names.iter().all(|(n, _)| n.extension().is_none()),
        "a .part is left"
    );
    open()
        .restore(&next.version.id, &w.area("media-pictures"), &w.back("x"))
        .unwrap();
    assert_eq!(files(&w.back("x")), files(&w.area("media-pictures")));
}

#[test]
fn the_oldest_versions_go_and_the_others_stay_whole() {
    let w = World::new("keep");
    let vault = Vault::create(&w.vault(), WORDS, meter()).unwrap();
    let key = vault.key();
    let open = || Vault::open(&w.vault(), key.show(), meter()).unwrap();
    let mut made = Vec::new();
    for i in 0..5u64 {
        w.write("media-pictures/gross.bin", &noise(2_000_000, i + 20));
        made.push(open().run(&w.folders(), 3).unwrap().version.id);
    }
    let left: Vec<String> = open()
        .versions()
        .unwrap()
        .into_iter()
        .map(|v| v.id)
        .collect();
    let newest: Vec<String> = made.iter().rev().take(3).cloned().collect();
    assert_eq!(left, newest);
    assert_eq!(open().check(), Ok(()));
    let oldest = &newest[2];
    open()
        .restore(oldest, &w.area("media-pictures"), &w.back("alt"))
        .unwrap();
    assert_eq!(files(&w.back("alt"))[0].1, noise(2_000_000, 22));
}

#[test]
fn a_new_device_leaves_the_versions_of_a_lost_one() {
    let w = World::new("devices");
    let (areas, drives) = (w.dir.join("areas"), w.dir.clone());
    let places = Places { areas, drives };
    let plan = Plan {
        keep: 2,
        ..Plan::default()
    };
    let (old, new) = (Store(w.dir.join("old")), Store(w.dir.join("new")));
    let run = |order: Order, at: &Store| order.run(at, &places, &plan, meter()).unwrap();
    let (passphrase, called) = (Secret::new(WORDS), "Stick".to_owned());
    let create = Order::Create {
        drive: w.dir.join("stick"),
        called: called.clone(),
        passphrase: passphrase.clone(),
    };
    let Outcome::Backed(lost) = run(create, &old) else {
        panic!("no version")
    };
    // the new device opens it with the passphrase, and has hardly any files yet
    let unlock = Order::Unlock {
        dir: places.backups().remove(0),
        called,
        passphrase,
    };
    run(unlock, &new);
    std::fs::remove_file(w.area("media-pictures/gross.bin")).unwrap();
    for i in 0..4u8 {
        w.write("documents/leer.txt", &[i]);
        run(Order::Run, &new);
    }
    let Outcome::Versions(versions) = run(Order::List, &new) else {
        panic!("no list")
    };
    assert_eq!(versions.last(), Some(&lost.version), "{versions:?}");
    assert_eq!(versions.len(), 3, "two of its own and that one");
    let back = Order::Restore {
        version: lost.version.id,
        folder: w.area("media-pictures"),
        to: "alt".into(),
    };
    let Outcome::Back(to) = run(back, &new) else {
        panic!("nothing back")
    };
    assert_eq!(files(&to)[0].1, noise(3_000_000, 7));
}

/// Three devices at one backup, each with a file of 3 MB nobody else has; the third, `new`, is the
/// one that is there still.
struct Three {
    w: World,
    places: Places,
    new: Store,
}

impl Three {
    fn new(name: &str) -> Three {
        let w = World::new(name);
        let (areas, drives) = (w.dir.join("areas"), w.dir.clone());
        let places = Places { areas, drives };
        let mut three = Three {
            w,
            places,
            new: Store("weg".into()),
        };
        for (i, device) in ["laptop", "werkstatt", "tablet"].iter().enumerate() {
            three.new = Store(three.w.dir.join(device));
            let gross = noise(3_000_000, i as u64 + 40);
            three.w.write("media-pictures/gross.bin", &gross);
            let (passphrase, called) = (Secret::new(WORDS), "Stick".to_owned());
            if i == 0 {
                let create = Order::Create {
                    drive: three.w.dir.join("stick"),
                    called,
                    passphrase,
                };
                three.run(create).unwrap();
                continue;
            }
            let unlock = Order::Unlock {
                dir: three.places.backups().remove(0),
                called,
                passphrase,
            };
            three.run(unlock).unwrap();
            three.run(Order::Run).unwrap();
        }
        three
    }

    /// Does `order` at the device that is there still.
    fn run(&self, order: Order) -> Result<Outcome, Fault> {
        let called = self.new.0.file_name().unwrap().to_str().unwrap();
        let plan = Plan {
            keep: 5,
            called: called.to_owned(),
            ..Plan::default()
        };
        order.run(&self.new, &self.places, &plan, meter())
    }

    fn versions(&self) -> Vec<Version> {
        match self.run(Order::List).unwrap() {
            Outcome::Versions(versions) => versions,
            other => panic!("{other:?}"),
        }
    }

    /// Bytes the backup takes on the drive.
    fn size(&self) -> usize {
        let files = files(&self.w.dir.join("stick"));
        files.iter().map(|(_, bytes)| bytes.len()).sum()
    }

    fn vault(&self) -> Vault {
        let (kept, dir) = (self.new.read(), self.places.backups().remove(0));
        Vault::open(&dir, kept.key.show(), meter()).unwrap()
    }
}

#[test]
fn only_the_versions_that_were_chosen_go_and_the_drive_has_the_room_again() {
    let t = Three::new("others");
    let others = t.new.read().others;
    let names: Vec<&str> = others.iter().map(|o| o.called.as_str()).collect();
    assert_eq!(names, ["werkstatt", "laptop"], "the one of last time first");
    let versions = t.versions();
    assert_eq!(versions.len(), 3);
    let own = versions.iter().find(|v| v.called == "tablet").unwrap();
    let laptop = &others[1];
    assert_eq!(laptop.ids.len(), 1);
    assert!(laptop.bytes > 2_900_000 && laptop.from == laptop.to);
    // the person chose the laptop; this device's own version and one that is gone are no choice
    let before = t.size();
    let ids = [laptop.ids[0].clone(), own.id.clone(), "0".repeat(64)];
    assert_eq!(t.run(Order::Forget(ids.to_vec())), Ok(Outcome::Gone(1)));
    let left = t.versions();
    assert!(left.iter().all(|v| v.called != "laptop") && left.len() == 2);
    let freed = before - t.size();
    assert!(freed > 2_900_000, "only {freed} bytes are free again");
    let kept = t.new.read();
    assert_eq!((kept.others.len(), kept.uncleared), (1, false));
    assert_eq!(t.run(Order::Check), Ok(Outcome::Whole));
    // the file of the workshop is there as it was
    let back = Order::Restore {
        version: others[0].ids[0].clone(),
        folder: t.w.area("media-pictures"),
        to: "alt".into(),
    };
    let Ok(Outcome::Back(to)) = t.run(back) else {
        panic!("nothing back")
    };
    assert_eq!(files(&to)[0].1, noise(3_000_000, 41));
}

#[test]
fn a_removal_waits_for_others_and_the_next_run_makes_up_for_one_that_broke_off() {
    let t = Three::new("broken-off");
    let laptop = t.new.read().others[1].ids.clone();
    // somebody else on this device is at the same backup
    let somebody = t.vault();
    let busy = t.run(Order::Forget(laptop.clone()));
    assert_eq!(busy, Err(Fault::Busy));
    assert_eq!((t.versions().len(), t.new.read().uncleared), (3, false));
    drop(somebody);
    // the versions are gone, then the device lost its power
    let before = t.size();
    t.new.change(|k| k.uncleared = true).unwrap();
    assert_eq!(t.vault().forget(&laptop), Ok(1));
    assert!(
        before - t.size() < 100_000,
        "what they needed is there still"
    );
    t.run(Order::Run).unwrap();
    assert!(
        before - t.size() > 2_900_000,
        "the next run cleared it away"
    );
    let kept = t.new.read();
    assert_eq!((kept.others.len(), kept.uncleared), (1, false));
    assert_eq!(t.run(Order::Check), Ok(Outcome::Whole));
}

#[test]
fn a_device_with_a_new_name_goes_on_from_its_last_version() {
    let w = World::new("renamed");
    let vault = Vault::create(&w.vault(), WORDS, meter()).unwrap();
    let key = vault.key();
    let first = vault.of("a1b2c3d4", "laptop").run(&w.folders(), 10);
    let first = first.unwrap();
    assert_eq!((first.changed, first.version.files), (4, 4));
    assert_eq!(first.version.called, "laptop");
    let vault = Vault::open(&w.vault(), key.show(), meter()).unwrap();
    let second = vault.of("a1b2c3d4", "kueche").run(&w.folders(), 10);
    let second = second.unwrap();
    assert_eq!(second.version.called, "kueche");
    assert_eq!(second.changed, 0, "no file was read anew");
}

#[test]
fn damage_a_full_or_missing_drive_and_unreadable_files_are_told() {
    let w = World::new("damage");
    let vault = Vault::create(&w.vault(), WORDS, meter()).unwrap();
    let key = vault.key();
    let first = vault.run(&w.folders(), 10).unwrap();
    let open = || Vault::open(&w.vault(), key.show(), meter());
    // a flipped byte in the largest file of the backup
    let data = w.vault().join("data");
    let mut packs = files(&data);
    packs.sort_by_key(|(_, bytes)| bytes.len());
    let (name, mut bytes) = packs.pop().unwrap();
    bytes[1000] ^= 1;
    std::fs::write(data.join(&name), &bytes).unwrap();
    assert_eq!(open().unwrap().check(), Err(Fault::Damaged));
    let id = &first.version.id;
    let pictures = w.area("media-pictures");
    let back = open().unwrap().restore(id, &pictures, &w.back("x"));
    assert_eq!(
        back,
        Err(Fault::Damaged),
        "a damaged file is not brought back"
    );
    assert!(!w.back("x").exists(), "nothing half stays");
    // the drive was pulled out
    std::fs::rename(w.dir.join("stick"), w.dir.join("weg")).unwrap();
    assert_eq!(open().err(), Some(Fault::Drive));
    std::fs::rename(w.dir.join("weg"), w.dir.join("stick")).unwrap();
    // a place that exists already is never written into
    std::fs::create_dir(w.back("da")).unwrap();
    let there = open()
        .unwrap()
        .restore(id, &w.area("documents"), &w.back("da"));
    assert_eq!(there, Err(Fault::Files));
    assert_eq!(files(&w.back("da")), []);
    // a file nobody may read is counted (root reads everything: nothing to see then)
    let closed = w.area("documents/leer.txt");
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::File::open(&closed).is_err() {
        let done = open().unwrap().run(&w.folders(), 10).unwrap();
        assert_eq!(done.unread, 1);
    }
}

#[test]
fn dates_programs_and_links_come_back_too() {
    use std::time::{Duration, SystemTime};
    let w = World::new("dates");
    let day = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let times = std::fs::FileTimes::new().set_modified(day);
    let (letter, tool) = (
        w.area("documents/leer.txt"),
        w.area("documents/werkzeug.sh"),
    );
    w.write("documents/werkzeug.sh", b"#!/bin/sh");
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o750)).unwrap();
    std::os::unix::fs::symlink("leer.txt", w.area("documents/verweis")).unwrap();
    for path in [letter, w.area("documents/Briefe")] {
        std::fs::File::open(path).unwrap().set_times(times).unwrap();
    }
    let vault = Vault::create(&w.vault(), WORDS, meter()).unwrap();
    let key = vault.key();
    let done = vault.run(&w.folders(), 10).unwrap();
    let open = || Vault::open(&w.vault(), key.show(), meter()).unwrap();
    let how_far = meter();
    let vault = Vault::open(&w.vault(), key.show(), how_far.clone()).unwrap();
    vault
        .restore(&done.version.id, &w.area("documents"), &w.back("neu"))
        .unwrap();
    let meta = |name: &str| std::fs::symlink_metadata(w.back("neu").join(name)).unwrap();
    assert_eq!(meta("leer.txt").modified().unwrap(), day);
    assert_eq!(
        meta("Briefe").modified().unwrap(),
        day,
        "the folder's, not today's"
    );
    assert!(meta("werkzeug.sh").permissions().mode() & 0o100 != 0);
    assert!(meta("leer.txt").permissions().mode() & 0o111 == 0);
    let link = std::fs::read_link(w.back("neu/verweis")).unwrap();
    assert_eq!(link, Path::new("leer.txt"));
    assert_eq!(how_far.share(), Some(1.0));
    // ended by the person: nothing of it stays
    let stop = meter();
    let vault = Vault::open(&w.vault(), key.show(), stop.clone()).unwrap();
    stop.stop.store(true, Ordering::Relaxed);
    let ended = vault.restore(&done.version.id, &w.area("documents"), &w.back("halb"));
    assert_eq!(ended, Err(Fault::Stopped));
    assert!(!w.back("halb").exists());
    assert_eq!(open().check(), Ok(()));
}

#[test]
fn an_empty_folder_comes_back_empty() {
    let w = World::new("empty");
    std::fs::create_dir(w.area("home")).unwrap();
    let vault = Vault::create(&w.vault(), WORDS, meter()).unwrap();
    let key = vault.key();
    let folders = [w.area("documents"), w.area("home")];
    let done = vault.run(&folders, 10).unwrap();
    let vault = Vault::open(&w.vault(), key.show(), meter()).unwrap();
    vault
        .restore(&done.version.id, &w.area("home"), &w.back("leer"))
        .unwrap();
    assert_eq!(files(&w.back("leer")), []);
    // a device without a single file yet
    let vault = Vault::open(&w.vault(), key.show(), meter()).unwrap();
    let done = vault.run(&[w.area("home")], 10).unwrap();
    assert_eq!((done.version.files, done.unread), (0, 0));
}
