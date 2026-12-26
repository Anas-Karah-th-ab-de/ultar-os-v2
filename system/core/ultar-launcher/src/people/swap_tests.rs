use super::*;
use rustix::fs::mknodat;
use std::cell::Cell;
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::UnixListener;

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

/// The app whose files these tests move, and what it left among them when it ended: a socket and
/// a pipe, and a link to a folder outside with a socket in it.
const APP: &str = "appdata/office";

fn left_behind(w: &World) {
    w.put(&format!("{APP}/settings"), "S");
    w.put(&format!("{APP}/.cache/deep/file"), "F");
    let below = w.dir.join(APP).join(".cache");
    drop(UnixListener::bind(below.join("sock")).unwrap());
    let made = open(&below, dir_flags(), Mode::empty()).unwrap();
    mknodat(&made, "deep/pipe", FileType::Fifo, Mode::RUSR, 0).unwrap();
    let outside = w.dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    drop(UnixListener::bind(outside.join("sock")).unwrap());
    std::os::unix::fs::symlink(&outside, below.join("link")).unwrap();
}

fn is_socket(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_socket())
}

/// Moves `name` out of the apps' data on a file system that says `EXDEV` as long as `refuses`;
/// what came of it, and how often it was asked.
fn moved_by(w: &World, name: &CStr, refuses: &dyn Fn() -> bool) -> (io::Result<()>, usize) {
    let to = w.dir.join("people/1000/appdata");
    std::fs::create_dir_all(&to).unwrap();
    let folder = |dir: &Path| open(dir, dir_flags(), Mode::empty()).unwrap();
    let asked = Cell::new(0);
    let rename = |src: &OwnedFd, dst: &OwnedFd, name: &CStr| {
        asked.set(asked.get() + 1);
        if refuses() {
            return Err(Errno::XDEV);
        }
        by_name(src, dst, name)
    };
    let (src, dst) = (folder(&w.place.appdata), folder(&to));
    let done = move_one(&rename, (&src, &dst), name);
    (done, asked.get())
}

#[test]
fn what_an_ended_app_left_behind_goes_along() {
    let w = World::new("left");
    left_behind(&w);
    w.exchange(1000, 1002);
    assert!(is_socket(
        &w.root.join("1000").join(APP).join(".cache/sock")
    ));
    w.exchange(1002, 1000);
    assert!(is_socket(&w.dir.join(APP).join(".cache/sock")));
}

/// The kernel of before 25.12.2026: no folder with a socket or a pipe in it is moved.
#[test]
fn sockets_and_pipes_never_keep_a_folder_from_moving() {
    let w = World::new("nodes");
    left_behind(&w);
    let cache = w.dir.join(APP).join(".cache");
    let (sock, pipe) = (cache.join("sock"), cache.join("deep/pipe"));
    let (done, asked) = moved_by(&w, c"office", &|| sock.exists() || pipe.exists());
    done.unwrap();
    assert_eq!(asked, 2, "once more after they went");
    let there = |at: &str| w.text(&format!("people/1000/{APP}/{at}"));
    assert_eq!(there("settings").as_deref(), Some("S"));
    assert_eq!(there(".cache/deep/file").as_deref(), Some("F"));
    let link = w.root.join("1000").join(APP).join(".cache/link");
    assert!(std::fs::symlink_metadata(link).unwrap().is_symlink());
    assert!(
        is_socket(&w.dir.join("outside/sock")),
        "no link is followed"
    );
}

#[test]
fn a_stray_socket_goes_and_a_folder_that_never_moves_stays_whole() {
    let w = World::new("never");
    left_behind(&w);
    let stray = w.place.appdata.join("stray");
    drop(UnixListener::bind(&stray).unwrap());
    let (done, asked) = moved_by(&w, c"stray", &|| true);
    assert!(done.is_ok() && asked == 1 && !stray.exists());
    let (done, asked) = moved_by(&w, c"office", &|| true);
    let number = Errno::XDEV.raw_os_error();
    assert_eq!(done.unwrap_err().raw_os_error(), Some(number));
    assert_eq!(asked, 2, "not again and again");
    let kept = w.text(&format!("{APP}/.cache/deep/file"));
    assert_eq!(kept.as_deref(), Some("F"));
}

#[test]
fn the_entry_that_stops_an_exchange_is_named() {
    let w = World::new("named");
    w.put("appdata/browser/profile", "A");
    w.put("people/1000/appdata/browser/older", "older");
    // the place for what stands in the way is taken by a file
    w.put("people/1000/aside", "");
    for own in ["people/1000", "people/1000/appdata"] {
        let private = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(w.dir.join(own), private).unwrap();
    }
    let stuck = out(&w.root, &w.place, 1000, &mut || {}).unwrap_err();
    assert_eq!(stuck.entry, Some((APPDATA, "browser".to_owned())));
    let number = Errno::NOTDIR.raw_os_error();
    assert_eq!(stuck.error.raw_os_error(), Some(number));
    assert_eq!(w.text("appdata/browser/profile").as_deref(), Some("A"));
}
