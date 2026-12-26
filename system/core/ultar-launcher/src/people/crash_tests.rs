//! A crash at every step of an exchange, and again at every step of what the next start does
//! about it: at each moment what lies in place has one owner, and in the end one person's
//! things lie there whole and nothing of anybody is lost. (A panic stands for the crash here;
//! `tests/people_kill.rs` ends real processes with `SIGKILL`.)

use super::*;
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};

const A: u32 = 1000;
const B: u32 = 1002;
/// More steps than any exchange here has.
const MANY: usize = 200;

struct World {
    dir: PathBuf,
    config: Config,
}

fn person(uid: u32) -> Person {
    let name = if uid == A { "anas" } else { "leila" };
    Person {
        uid,
        name: name.into(),
    }
}

/// What a person has: every file says whose it is.
fn things(uid: u32) -> BTreeSet<String> {
    let files = [
        "areas/documents/brief.txt",
        "areas/desktop/deep/er/note.txt",
        "areas/.hidden",
        "appdata/browser/profile",
        "appdata/mail/box/1",
    ];
    files.iter().map(|at| format!("{uid} {at}")).collect()
}

fn found(root: &Path, below: &Path, all: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(below).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found(root, &path, all);
        } else {
            let at = path.strip_prefix(root).unwrap().display().to_string();
            all.insert(format!("{} {at}", std::fs::read_to_string(&path).unwrap()));
        }
    }
}

impl World {
    /// `A` is in front, `B` was here before.
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ulaunch-crash-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d = dir.display();
        let config = Config::parse(&format!(
            "uid_first = 20000\nuid_last = 20063\nsystem_view = [\"/usr\"]\nshares = []\n\
             accept_missing = []\nmax_running = 8\nstop_grace_ms = 500\n[paths]\n\
             state_dir = \"{d}/state\"\ndata_root = \"{d}/appdata\"\ncell_root = \"{d}/cells\"\n\
             system_keys = \"{d}/keys/system\"\nstore_keys = \"{d}/keys\"\n\
             areas_root = \"{d}/areas\"\npeople_root = \"{d}/people\"\n"
        ))
        .unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        for own in [dir.join("people"), dir.join("appdata"), dir.join("areas")] {
            crate::datadir::ensure_private_dir(&own).unwrap();
        }
        let world = Self { dir, config };
        world.put(&world.dir, A);
        let home = swap::home(&world.dir.join("people"), B).unwrap();
        for own in ["areas", "appdata"] {
            crate::datadir::ensure_private_dir(&home.join(own)).unwrap();
        }
        world.put(&home, B);
        journal::write(&world.dir.join("people"), &Phase::Front(person(A))).unwrap();
        world
    }

    fn put(&self, root: &Path, uid: u32) {
        for thing in things(uid) {
            let at = root.join(thing.split_once(' ').unwrap().1);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, uid.to_string()).unwrap();
        }
    }

    fn store(&self) -> Store {
        Store::open(&self.config.paths.state_dir, self.config.uids).unwrap()
    }

    fn below(&self, root: &Path) -> BTreeSet<String> {
        let mut all = BTreeSet::new();
        for own in ["areas", "appdata"] {
            found(root, &root.join(own), &mut all);
        }
        all
    }

    /// Whoever looks in place now sees nothing of two people – and what they see is that of the
    /// person the file names.
    fn one_owner(&self) {
        let phase = journal::read(&self.dir.join("people")).unwrap().unwrap();
        let owner = match &phase {
            Phase::Front(p) | Phase::Out(p, _) | Phase::In(p) => p.uid,
        };
        let in_place = self.below(&self.dir);
        assert!(in_place.is_subset(&things(owner)), "{phase:?} {in_place:?}");
    }

    /// `uid`'s things lie in place, the other's are put away, each whole.
    fn whole(&self, uid: u32) {
        let other = A + B - uid;
        assert_eq!(self.below(&self.dir), things(uid));
        let home = |uid: u32| self.dir.join("people").join(uid.to_string());
        assert_eq!(self.below(&home(other)), things(other));
        assert!(self.below(&home(uid)).is_empty());
        for uid in [A, B] {
            assert!(!home(uid).join("aside").exists(), "nothing was in the way");
        }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Runs `work` and ends it before its change number `at`; whether it came to an end first.
fn crash_at(at: usize, work: impl FnOnce(Step<'_>)) -> bool {
    let mut step = 0;
    let done = catch_unwind(AssertUnwindSafe(|| {
        work(&mut || {
            assert!(step < at, "crash");
            step += 1;
        });
    }));
    done.is_ok()
}

/// A start of the launcher: what it finds in place, and that it is whole.
fn start(world: &World) -> u32 {
    let people = People::open(&world.config, &mut world.store(), &Logger::discard());
    assert_eq!(
        people.gate,
        Gate::Closed,
        "nobody is in front after a start"
    );
    let front = people.front.unwrap().uid;
    world.whole(front);
    front
}

fn change(world: &World, at: usize) -> bool {
    let mut store = world.store();
    let mut people = People::open(&world.config, &mut store, &Logger::discard());
    let state = world.config.paths.state_dir.clone();
    crash_at(at, |step| {
        let to = (&person(B), A);
        people.hand_over(&mut store, &state, to, step).unwrap();
    })
}

/// (Quiet: every crash would print its panic.)
fn quiet() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if info.payload().downcast_ref::<&str>() != Some(&"crash") {
                before(info);
            }
        }));
    });
}

#[test]
fn a_crash_at_any_step_leaves_one_person_whole() {
    quiet();
    let mut fronts = Vec::new();
    for at in 0..MANY {
        let world = World::new("one");
        let done = change(&world, at);
        world.one_owner();
        fronts.push(start(&world));
        // a second start finds the same
        assert_eq!(start(&world), fronts[at]);
        // and the change goes through afterwards
        assert!(change(&world, MANY));
        world.whole(B);
        if done {
            break;
        }
    }
    // taken back until nothing of A lay in place, finished from there on
    let turn = fronts.iter().position(|uid| *uid == B).unwrap();
    assert!(turn > 5 && fronts.len() > turn + 5, "{fronts:?}");
    assert!(fronts[turn..].iter().all(|uid| *uid == B), "{fronts:?}");
}

#[test]
fn a_crash_while_the_next_start_repairs_changes_nothing() {
    quiet();
    let mut pairs = 0;
    for first in 0..MANY {
        let mut changed = false;
        for second in 0..MANY {
            let world = World::new("two");
            changed = change(&world, first);
            let mut people = People::unread(&world.config);
            let mut store = world.store();
            let repaired = crash_at(second, |step| people.recover(&mut store, step).unwrap());
            world.one_owner();
            start(&world);
            pairs += 1;
            if repaired {
                break;
            }
        }
        if changed {
            break;
        }
    }
    assert!(pairs > 80, "{pairs}");
}
