//! What an `inotify` instance tells (`kernel/ultar-kern/src/notify/watch.rs`): the words and the
//! order of Linux 6.18, the queue at its limit, and watches that follow whole trees of renames,
//! against a model that keeps every watch by itself. The same calls against a running Linux:
//! `kernel/ultar-kern/user/fdtest-beobachten.c`.

use crate::notify_watch::*;

const NAMES: u32 = CREATE | DELETE | MOVED_FROM | MOVED_TO;
const CHANGES: u32 = NAMES | MODIFY | ATTRIB | CLOSE_WRITE | DELETE_SELF | MOVE_SELF;
/// The key of a file without a name.
const KEY: &str = "\u{0}1f0";

/// An event as it is read.
#[derive(Debug, Clone, PartialEq)]
struct Told {
    wd: i32,
    mask: u32,
    cookie: u32,
    name: String,
}

/// The same without the cookie.
type Event = (i32, u32, String);

fn ev(wd: i32, mask: u32, name: &str) -> Event {
    (wd, mask, name.into())
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// The events in `b`; every name is padded with zeros to the next 16 bytes.
fn parse(b: &[u8]) -> Vec<Told> {
    let (mut all, mut at) = (Vec::new(), 0);
    while at < b.len() {
        let len = word(b, at + 12) as usize;
        let field = &b[at + 16..at + 16 + len];
        let end = field.iter().position(|c| *c == 0).unwrap_or(0);
        assert!(len.is_multiple_of(16) && (len == 0) == (end == 0));
        assert!(field[end..].iter().all(|c| *c == 0));
        all.push(Told {
            wd: word(b, at) as i32,
            mask: word(b, at + 4),
            cookie: word(b, at + 8),
            name: String::from_utf8(field[..end].to_vec()).unwrap(),
        });
        at += 16 + len;
    }
    all
}

/// Everything that waits, read with a buffer of `room` bytes at a time.
fn read(w: &mut Watches, room: usize) -> Vec<Told> {
    let mut all = Vec::new();
    loop {
        let n = w.front(room).unwrap();
        if n == 0 {
            assert_eq!(w.waiting(), 0);
            return all;
        }
        let mut b = Vec::with_capacity(n);
        w.take(n, &mut b);
        assert_eq!(b.len(), n);
        all.extend(parse(&b));
    }
}

fn all(w: &mut Watches) -> Vec<Event> {
    let short = |e: Told| (e.wd, e.mask, e.name);
    read(w, 65536).into_iter().map(short).collect()
}

fn new() -> Watches {
    Watches::new().unwrap()
}

/// An instance that watches `paths`, numbered from 1.
fn watching(paths: &[&str], mask: u32) -> Watches {
    let mut w = new();
    for (n, at) in paths.iter().enumerate() {
        assert_eq!(w.add(at, mask), Ok(n as i32 + 1));
    }
    w
}

#[test]
fn a_folder_hears_names_a_file_hears_only_that_it_happened() {
    let mut w = new();
    assert_eq!(w.wanted(), 0);
    assert_eq!(w.add("/a", CHANGES), Ok(1));
    assert_eq!(w.add("/a/x", MODIFY), Ok(2));
    assert_eq!(w.wanted(), CHANGES | IGNORED);
    assert!(w.made("/a/x", CREATE) && w.tell("/a/x", MODIFY));
    for elsewhere in ["/a/z/y", "/b", "/ab/x"] {
        assert!(!w.tell(elsewhere, MODIFY));
    }
    assert!(!w.tell("/a/x", ACCESS), "nobody asked for it");
    let want = [ev(1, CREATE, "x"), ev(1, MODIFY, "x"), ev(2, MODIFY, "")];
    assert_eq!(all(&mut w), want);
    // a folder at the root, and the root itself
    assert_eq!(w.add("/", CREATE | ATTRIB), Ok(3));
    assert!(w.made("/neu", CREATE | ISDIR));
    assert!(w.tell("/", ATTRIB | ISDIR));
    let want = [ev(3, CREATE | ISDIR, "neu"), ev(3, ATTRIB | ISDIR, "")];
    assert_eq!(all(&mut w), want);
}

#[test]
fn the_same_event_in_a_row_is_told_once() {
    let mut w = watching(&["/a"], CHANGES);
    assert!(w.tell("/a/x", MODIFY) && !w.tell("/a/x", MODIFY));
    // another name – also one that only begins the same –, another event, something in between
    assert!(w.tell("/a/xy", MODIFY) && w.tell("/a/x", MODIFY));
    assert!(w.tell("/a/x", ATTRIB));
    let names: Vec<String> = all(&mut w).into_iter().map(|e| e.2).collect();
    assert_eq!(names, ["x", "xy", "x", "x"]);
    assert!(w.tell("/a/x", ATTRIB), "read since: news");
    assert_eq!(all(&mut w).len(), 1);
}

#[test]
fn a_rename_is_joined_by_its_cookie_and_the_watches_follow() {
    let paths = ["/a", "/b", "/a/t", "/a/t/u", "/a/tu", "/b/alt"];
    let mut w = watching(&paths, CHANGES);
    // a folder in place of another one (empty, watched)
    assert!(w.renamed("/a/t", "/b/alt", true) && w.over("/b/alt"));
    assert!(!w.moved("/a/t", "/b/alt", |_| true));
    let told = read(&mut w, 65536);
    let want = [
        (1, MOVED_FROM | ISDIR, "t"),
        (2, MOVED_TO | ISDIR, "alt"),
        (6, ATTRIB | ISDIR, ""),
        (3, MOVE_SELF, ""),
        (6, DELETE_SELF, ""),
        (6, IGNORED, ""),
    ];
    let short = |e: &'_ Told| (e.wd, e.mask, e.name.clone());
    let short: Vec<Event> = told.iter().map(short).collect();
    assert_eq!(short, want.map(|e| ev(e.0, e.1, e.2)));
    let first = told[0].cookie;
    assert!(first != 0 && told[1].cookie == first && told[2].cookie == 0);
    // what lay below is heard at its new place; a neighbour whose name begins the same stays
    assert!(w.made("/b/alt/u/f", CREATE) && w.made("/a/tu/f", CREATE));
    assert!(!w.made("/a/t/u/f", CREATE));
    assert_eq!(all(&mut w), [ev(4, CREATE, "f"), ev(5, CREATE, "f")]);
    w.renamed("/a/x", "/a/y", false);
    let told = read(&mut w, 64);
    assert!(told.iter().all(|e| e.cookie != 0 && e.cookie != first));
}

#[test]
fn what_moves_out_of_sight_is_watched_no_longer() {
    let mut w = watching(&["/zelle/d", "/zelle/d/e"], CHANGES);
    w.renamed("/zelle/d", "/draussen/d", true);
    let seen = |at: &str| at.starts_with("/zelle/");
    assert!(w.moved("/zelle/d", "/draussen/d", seen));
    let want = [ev(1, MOVE_SELF, ""), ev(1, IGNORED, ""), ev(2, IGNORED, "")];
    assert_eq!(all(&mut w), want);
    assert_eq!((w.count(), w.wanted()), (0, 0));
    assert!(!w.made("/draussen/d/geheim", CREATE));
    assert!(!w.made("/draussen/d/e/geheim", CREATE));
}

#[test]
fn a_removed_file_is_watched_until_its_last_close() {
    let mut w = watching(&["/a", "/a/x"], CHANGES);
    assert!(w.removed("/a/x", false, true));
    assert!(!w.moved("/a/x", KEY, |_| true));
    // a new file at the name is not that one
    assert!(w.made("/a/x", CREATE) && !w.has("/a/x"));
    assert!(w.tell_gone("/a/x", KEY, MODIFY));
    assert!(w.over(KEY) && !w.over(KEY));
    let want = [
        ev(2, ATTRIB, ""),
        ev(1, DELETE, "x"),
        ev(1, CREATE, "x"),
        ev(1, MODIFY, "x"),
        ev(2, MODIFY, ""),
        ev(2, DELETE_SELF, ""),
        ev(2, IGNORED, ""),
    ];
    assert_eq!(all(&mut w), want);
}

#[test]
fn a_removed_file_is_heard_whether_its_folder_is_watched_or_not() {
    const EXCL_UNLINK: u32 = 0x0400_0000;
    let mut w = watching(&["/a/x"], CHANGES);
    assert!(w.removed("/a/x", false, true));
    assert!(!w.moved("/a/x", KEY, |_| true));
    assert!(w.tell_gone("/a/x", KEY, MODIFY));
    // a folder that does not want to hear of files without a name
    assert_eq!(w.add("/a", CHANGES | EXCL_UNLINK), Ok(2));
    assert!(w.tell_gone("/a/x", KEY, CLOSE_WRITE) && w.over(KEY));
    let want = [ATTRIB, MODIFY, CLOSE_WRITE, DELETE_SELF, IGNORED];
    assert_eq!(all(&mut w), want.map(|m| ev(1, m, "")));
}

#[test]
fn nobody_has_it_open_and_its_end_is_told_at_once() {
    let mut w = watching(&["/a", "/a/d"], CHANGES);
    // (a folder has no count of names to tell of; its own folder hears last)
    assert!(w.removed("/a/d", true, false));
    let want = [
        ev(2, DELETE_SELF, ""),
        ev(2, IGNORED, ""),
        ev(1, DELETE | ISDIR, "d"),
    ];
    assert_eq!(all(&mut w), want);
}

#[test]
fn a_drive_that_goes_takes_its_watches_along() {
    let paths = ["/media/s", "/media/s/a", "/media/s2", "/media"];
    let mut w = watching(&paths, MODIFY);
    assert!(w.unmounted("/media/s") && !w.unmounted("/media/s"));
    let want = [
        ev(1, UNMOUNT, ""),
        ev(1, IGNORED, ""),
        ev(2, UNMOUNT, ""),
        ev(2, IGNORED, ""),
    ];
    assert_eq!(all(&mut w), want);
    assert_eq!(w.count(), 2);
}

#[test]
fn masks_change_add_and_end() {
    const ONESHOT: u32 = 0x8000_0000;
    let mut w = watching(&["/a"], CREATE | ONESHOT);
    assert!(w.made("/a/x", CREATE) && !w.made("/a/y", CREATE));
    assert_eq!(all(&mut w), [ev(1, CREATE, "x"), ev(1, IGNORED, "")]);
    // a number is not given twice; the same path is the same watch
    assert_eq!(w.add("/a", CREATE), Ok(2));
    assert_eq!(w.add("/a", DELETE), Ok(2));
    assert!(!w.made("/a/x", CREATE) && w.removed("/a/x", false, false));
    assert_eq!(w.add("/a", CREATE | MASK_ADD), Ok(2));
    assert_eq!(w.add("/a", CREATE | MASK_CREATE), Err(-17));
    assert!(w.made("/a/x", CREATE) && w.removed("/a/x", false, false));
    assert_eq!(all(&mut w).len(), 3);
    assert!(w.end(2) && !w.end(2) && !w.end(-1) && !w.forget(2));
    assert_eq!(all(&mut w), [ev(2, IGNORED, "")]);
}

#[test]
fn a_full_queue_says_once_that_events_were_lost() {
    let mut w = watching(&["/a"], CREATE);
    for i in 0..MOST_EVENTS + 5 {
        // (the first one too many becomes the mark)
        assert_eq!(w.made(&format!("/a/{i}"), CREATE), i <= MOST_EVENTS);
    }
    // three are read: there is room again, and the mark keeps its place
    let n = w.front(3 * 32).unwrap();
    w.take(n, &mut Vec::with_capacity(n));
    assert!(w.made("/a/spaeter", CREATE));
    let told = read(&mut w, 4096);
    assert_eq!(told.len(), MOST_EVENTS - 3 + 2);
    let mark = &told[MOST_EVENTS - 3];
    assert_eq!((mark.wd, mark.mask), (-1, Q_OVERFLOW));
    assert_eq!(told.last().unwrap().name, "spaeter");
    // and it can happen again
    for i in 0..=MOST_EVENTS {
        w.made(&format!("/a/{i}"), CREATE);
    }
    assert_eq!(read(&mut w, 65536).last().unwrap().mask, Q_OVERFLOW);
}

#[test]
fn a_buffer_gets_whole_events_or_is_too_small() {
    let mut w = watching(&["/a"], CREATE);
    assert_eq!(w.front(0), Ok(0));
    // 16 bytes, then the name with a zero behind it, filled up to the next 16
    w.made("/a/sechzehnzeichen!", CREATE);
    w.made("/a/x", CREATE);
    assert_eq!(w.waiting(), 48 + 32);
    assert_eq!((w.front(47), w.front(48)), (Err(-22), Ok(48)));
    assert_eq!((w.front(79), w.front(80)), (Ok(48), Ok(80)));
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    /// One to four names out of four: renames and watches meet.
    fn path(&mut self) -> String {
        let deep = 1 + self.below(4);
        let name = |r: &mut Rng| ["/a", "/ab", "/b", "/a.b"][r.below(4)];
        (0..deep).map(|_| name(self)).collect()
    }
}

/// The watches as a plain list.
struct Model(Vec<(i32, String)>);

fn within(path: &str, at: &str) -> bool {
    path.strip_prefix(at)
        .is_some_and(|r| r.is_empty() || r.starts_with('/'))
}

impl Model {
    fn at(&self, path: &str) -> Option<i32> {
        self.0.iter().find(|w| w.1 == path).map(|w| w.0)
    }

    /// What the watch at `path`, if there is one, must hear.
    fn hears(&self, path: &str, mask: u32, name: &str) -> Option<Event> {
        self.at(path).map(|wd| ev(wd, mask, name))
    }

    fn below(&self, at: &str) -> bool {
        self.0.iter().any(|w| w.1 != at && within(&w.1, at))
    }

    fn forget(&mut self, wd: i32) {
        self.0.retain(|w| w.0 != wd);
    }

    fn renamed(&mut self, old: &str, new: &str) {
        for w in self.0.iter_mut().filter(|w| within(&w.1, old)) {
            w.1 = format!("{new}{}", &w.1[old.len()..]);
        }
    }
}

/// One change at random, in the instance and in the model; what the model says must be heard.
fn step(w: &mut Watches, m: &mut Model, rng: &mut Rng) {
    let (path, other) = (rng.path(), rng.path());
    let (folder, name) = path.rsplit_once('/').unwrap();
    let mut want = Vec::new();
    match rng.below(6) {
        0 | 1 => {
            let wd = w.add(&path, CHANGES).unwrap();
            assert_eq!(m.at(&path).unwrap_or(wd), wd);
            m.forget(wd);
            m.0.push((wd, path));
        }
        2 => {
            w.tell(&path, MODIFY);
            want.extend(m.hears(folder, MODIFY, name));
            want.extend(m.hears(&path, MODIFY, ""));
        }
        3 if !m.below(&path) => {
            w.removed(&path, true, false);
            want.extend(m.hears(&path, DELETE_SELF, ""));
            want.extend(m.hears(&path, IGNORED, ""));
            want.extend(m.hears(folder, DELETE | ISDIR, name));
            m.forget(m.at(&path).unwrap_or(0));
        }
        // never into itself, and never over something that is watched
        4 if !within(&other, &path) && m.at(&other).is_none() && !m.below(&other) => {
            w.renamed(&path, &other, true);
            assert!(!w.over(&other) && !w.moved(&path, &other, |_| true));
            let (into, new) = other.rsplit_once('/').unwrap();
            want.extend(m.hears(folder, MOVED_FROM | ISDIR, name));
            want.extend(m.hears(into, MOVED_TO | ISDIR, new));
            want.extend(m.hears(&path, MOVE_SELF, ""));
            m.renamed(&path, &other);
        }
        5 => {
            let wd = m.0.get(rng.below(1 + m.0.len())).map_or(0, |e| e.0);
            assert_eq!(w.end(wd), wd != 0);
            want.extend((wd != 0).then(|| ev(wd, IGNORED, "")));
            m.forget(wd);
        }
        _ => {}
    }
    assert_eq!(all(w), want);
}

#[test]
fn thousands_of_changes_as_the_model_says() {
    let mut rng = Rng(0x3355_7799_1122_aabb);
    for _ in 0..200 {
        let (mut w, mut m) = (new(), Model(Vec::new()));
        for _ in 0..300 {
            step(&mut w, &mut m, &mut rng);
            assert_eq!(w.count(), m.0.len());
            assert!(m.0.iter().all(|e| w.has(&e.1)));
        }
    }
}
