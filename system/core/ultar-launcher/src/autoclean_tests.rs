//! Tests of the trash and the caches that are cleaned by themselves (`autoclean.rs`).

use super::*;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

/// Long after the files of these tests were made: they came long ago.
static NOW: std::sync::LazyLock<u64> = std::sync::LazyLock::new(|| {
    let since = std::time::SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap().as_secs() + 1000 * DAY
});

fn me() -> u32 {
    rustix::process::getuid().as_raw()
}

/// A trash below the system temp directory (never a real one).
fn trash(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-trash-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::create_dir_all(dir.join("info")).unwrap();
    dir
}

/// The item `name` that went into `trash` `age` days before [`NOW`].
fn put(trash: &Path, name: &str, age: u64) -> PathBuf {
    let item = trash.join("files").join(name);
    std::fs::write(&item, b"data").unwrap();
    let text = format!(
        "[Trash Info]\nPath=documents/{name}\nDeletionDate={}\n",
        *NOW - age * DAY
    );
    std::fs::write(trash.join("info").join(format!("{name}{SUFFIX}")), text).unwrap();
    item
}

fn records(trash: &Path) -> usize {
    std::fs::read_dir(trash.join("info")).unwrap().count()
}

#[test]
fn only_what_lay_in_the_trash_for_long_goes() {
    let dir = trash("basic");
    let (old, fresh) = (put(&dir, "old.txt", 40), put(&dir, "fresh.txt", 2));
    // a folder with something in it, deleted long ago, although its files are young
    let folder = put(&dir, "folder", 31);
    std::fs::remove_file(&folder).unwrap();
    std::fs::create_dir_all(folder.join("deep")).unwrap();
    std::fs::write(folder.join("deep").join("a"), b"x").unwrap();
    assert_eq!(clean_trash(&dir, Owner::Only(me()), *NOW - 30 * DAY), 2);
    assert!(!old.exists() && !folder.exists() && fresh.exists());
    assert_eq!(records(&dir), 1, "the records go with their items");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_nobody_can_date_and_what_is_not_theirs_stays() {
    let dir = trash("hostile");
    let odd = put(&dir, "odd.txt", 40);
    std::fs::write(
        dir.join("info").join("odd.txt.trashinfo"),
        "DeletionDate=1\n",
    )
    .unwrap();
    let bare = dir.join("files").join("bare.txt");
    std::fs::write(&bare, b"no record").unwrap();
    // a record that is a link, and one that points out of the trash by its name
    let far = put(&dir, "far.txt", 40);
    let record = dir.join("info").join("far.txt.trashinfo");
    std::fs::rename(&record, dir.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(dir.join("elsewhere"), &record).unwrap();
    assert_eq!(clean_trash(&dir, Owner::Only(me()), *NOW - 30 * DAY), 0);
    assert!(odd.exists() && bare.exists() && far.exists());
    let old = put(&dir, "theirs.txt", 40);
    assert_eq!(
        clean_trash(&dir, Owner::Only(me() + 1), *NOW - 30 * DAY),
        0,
        "another person's"
    );
    assert!(old.exists());
    // where the trash is one person's, it is theirs whichever app put it there – but not what was
    // deleted while the clock was not set
    let undated = put(&dir, "undated.txt", *NOW / DAY - 1);
    assert_eq!(clean_trash(&dir, Owner::InPlace, *NOW - 30 * DAY), 1);
    assert!(!old.exists() && undated.exists() && odd.exists() && bare.exists() && far.exists());
    // the trash itself is a link: nothing behind it goes
    let link = dir.with_extension("link");
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(dir.join("files"), &link).unwrap();
    assert_eq!(clean_trash(&link, Owner::Only(me()), *NOW - 30 * DAY), 0);
    let _ = std::fs::remove_file(&link);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_link_in_the_trash_goes_and_what_it_points_to_stays() {
    let dir = trash("link");
    let precious = dir.join("precious");
    std::fs::write(&precious, b"kept").unwrap();
    let link = put(&dir, "link", 40);
    std::fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(&precious, &link).unwrap();
    assert_eq!(clean_trash(&dir, Owner::Only(me()), *NOW - 30 * DAY), 1);
    assert!(std::fs::symlink_metadata(&link).is_err() && precious.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn young_files_of_a_cache_stay_with_their_folders() {
    let dir = trash("cache");
    let cache = dir.join(caches::FOLDER);
    let at = |name: &str, age: u64| {
        let path = cache.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"12345").unwrap();
        let when = UNIX_EPOCH + Duration::from_secs(*NOW - age * DAY);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(when).unwrap();
        path
    };
    let (old, gone, young) = (at("a/old", 40), at("b/old", 40), at("a/young", 3));
    let root = Root::open(&dir).unwrap();
    let mut removal = Removal::within(&root, MAX_REMOVED).written_before(*NOW - 30 * DAY);
    assert!(!removal.named(&root, caches::FOLDER), "something is left");
    assert_eq!(removal.bytes(), 10);
    assert!(!old.exists() && !gone.exists() && young.exists());
    assert!(!cache.join("b").exists(), "an empty folder goes");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn both_are_off_until_wanted_and_then_run_once_a_day() {
    let mut c = AutoClean::default();
    assert!(!c.trash.take(*NOW) && !c.temp.take(*NOW) && c.days == DEFAULT_DAYS);
    assert!(c.on_changed(TRASH, &SettingValue::Flag(true)));
    assert!(!c.on_changed(TRASH, &SettingValue::Flag(true)));
    assert!(c.trash.take(*NOW) && !c.trash.take(*NOW + DAY - 1) && !c.temp.take(*NOW));
    assert!(
        c.for_another().trash.take(*NOW + 1),
        "another person's trash was never cleaned"
    );
    assert!(c.trash.take(*NOW + DAY));
    assert!(c.on_changed(AFTER_DAYS, &SettingValue::Integer(7)) && c.days == 7);
    assert!(c.on_changed(AFTER_DAYS, &SettingValue::Integer(0)) && c.days == DEFAULT_DAYS);
    assert!(!c.on_changed(AFTER_DAYS, &SettingValue::Flag(true)));
    assert!(!c.on_changed("privacy.file_history", &SettingValue::Flag(false)));
}
