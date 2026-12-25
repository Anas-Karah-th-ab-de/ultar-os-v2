use super::*;
use std::os::unix::fs::PermissionsExt;

struct World {
    dir: PathBuf,
    root: PathBuf,
    place: InPlace,
}

impl World {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ulaunch-swap-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("people");
        let place = InPlace {
            areas: Some(dir.join("areas")),
            appdata: dir.join("appdata"),
        };
        for made in [&dir.join("areas"), &place.appdata, &root] {
            std::fs::create_dir_all(made).unwrap();
            std::fs::set_permissions(made, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        Self { dir, root, place }
    }

    fn put(&self, at: &str, text: &str) {
        let at = self.dir.join(at);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }

    fn text(&self, at: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(at)).ok()
    }

    fn exchange(&self, from: u32, to: u32) {
        out(&self.root, &self.place, from, &mut || {}).unwrap();
        into(&self.root, &self.place, to, &mut || {}).unwrap();
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn each_person_finds_only_their_own_and_all_of_it() {
    let w = World::new("two");
    w.put("areas/documents/a/brief.txt", "A");
    w.put("areas/desktop/.hidden", "A");
    w.put("appdata/browser/profile", "A");
    w.exchange(1000, 1002);
    for gone in ["areas/documents", "areas/desktop", "appdata/browser"] {
        assert!(!w.dir.join(gone).exists(), "{gone}");
    }
    w.put("areas/documents/b.txt", "B");
    w.exchange(1002, 1000);
    assert_eq!(w.text("areas/documents/a/brief.txt").as_deref(), Some("A"));
    assert_eq!(w.text("areas/desktop/.hidden").as_deref(), Some("A"));
    assert_eq!(w.text("appdata/browser/profile").as_deref(), Some("A"));
    assert_eq!(w.text("areas/documents/b.txt"), None);
    let kept = w.text("people/1002/areas/documents/b.txt");
    assert_eq!(kept.as_deref(), Some("B"));
    // nobody but the launcher reaches what was put away
    let mode = std::fs::metadata(w.root.join("1002"))
        .unwrap()
        .permissions();
    assert_eq!(mode.mode() & 0o777, 0o700);
}

#[test]
fn an_empty_folder_in_the_way_goes_and_anything_else_is_kept_aside() {
    let w = World::new("way");
    w.put("areas/documents/brief.txt", "whole");
    w.put("people/1000/areas/documents/older.txt", "older");
    std::fs::create_dir_all(w.dir.join("people/1000/areas/downloads")).unwrap();
    w.put("areas/downloads/x.bin", "x");
    out(&w.root, &w.place, 1000, &mut || {}).unwrap();
    let put_away = w.text("people/1000/areas/documents/brief.txt");
    assert_eq!(put_away.as_deref(), Some("whole"));
    let aside = w.text("people/1000/aside/documents.1/older.txt");
    assert_eq!(aside.as_deref(), Some("older"), "never overwritten");
    let moved = w.text("people/1000/areas/downloads/x.bin");
    assert_eq!(moved.as_deref(), Some("x"));
}

#[test]
fn what_cannot_be_moved_stops_the_exchange() {
    let w = World::new("stop");
    w.put("appdata/browser/profile", "A");
    // the person's own folder is not the launcher's private one
    let home = w.root.join("1000");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o777)).unwrap();
    assert!(out(&w.root, &w.place, 1000, &mut || {}).is_err());
    assert_eq!(w.text("appdata/browser/profile").as_deref(), Some("A"));
    // a link in place of a folder of the person's is not followed
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::os::unix::fs::symlink(&w.dir, home.join(APPDATA)).unwrap();
    assert!(out(&w.root, &w.place, 1000, &mut || {}).is_err());
}

#[test]
fn every_change_is_announced_before_it_happens() {
    let w = World::new("steps");
    for app in ["a", "b", "c"] {
        w.put(&format!("appdata/{app}/x"), app);
    }
    let left = |w: &World| std::fs::read_dir(&w.place.appdata).unwrap().count();
    let mut seen = Vec::new();
    out(&w.root, &w.place, 1000, &mut || seen.push(left(&w))).unwrap();
    assert_eq!(seen, [3, 3, 2, 1], "once before the folder, once per entry");
    assert_eq!(left(&w), 0);
}
