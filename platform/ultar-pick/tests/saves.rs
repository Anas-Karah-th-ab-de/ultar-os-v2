//! Saving on a thread of its own through a real broker: this test is the launcher, and a slow
//! one. The caller goes on at once, the file is whole or as it was, and what is asked for
//! while a save runs follows it.

use std::fs::{File, OpenOptions};
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{SaveBegin, SaveBeginReply, SaveEnd, SaveEndReply};
use ultar_bus::{Broker, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy};
use ultar_pick::{Ended, Kept, Next, Saves};

const POLICY: &str = r#"
[[rule]]
identity = "system.launcher"
register = ["launcher"]
pass_fd  = ["launcher.save_begin"]

[[rule]]
identity = "app.editor"
call     = ["launcher.save_begin", "launcher.save_end"]
pass_fd  = ["launcher.save_begin"]
"#;

/// How long the launcher takes for each answer.
const SLOW: Duration = Duration::from_millis(400);

struct World {
    dir: PathBuf,
    _launcher: Client,
    _broker: Broker,
    /// The launcher moves the copy but answers an error (as if the answer was lost).
    lose: Arc<AtomicBool>,
}

impl World {
    fn new(tag: &str) -> World {
        let dir = std::env::temp_dir().join(format!("ultar-saves-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("doc.txt"), b"old").unwrap();
        let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
        let broker = Broker::builder(Policy::from_toml_str(POLICY).unwrap())
            .listen(&dir.join("launcher.sock"), fixed("system.launcher"))
            .listen(&dir.join("editor.sock"), fixed("app.editor"))
            .start()
            .unwrap();
        let named = ClientOptions::named("launcher");
        let launcher = Client::connect(&dir.join("launcher.sock"), named).unwrap();
        let endpoint = launcher.register("launcher").unwrap();
        let lose = Arc::new(AtomicBool::new(false));
        let (files, lost, last) = (dir.clone(), lose.clone(), AtomicU64::new(0));
        std::thread::spawn(move || {
            endpoint.run(|request| {
                std::thread::sleep(SLOW);
                if request.method().ends_with("save_begin") {
                    let _ = request.decode::<SaveBegin>().unwrap();
                    let ticket = last.fetch_add(1, Ordering::Relaxed) + 1;
                    let copy = OpenOptions::new()
                        .read(true)
                        .write(true)
                        .create_new(true)
                        .open(files.join(format!(".{ticket}")))
                        .unwrap();
                    let _ = request.reply_with_fds(&SaveBeginReply { ticket }, &[copy.as_fd()]);
                    return;
                }
                let end = request.decode::<SaveEnd>().unwrap();
                let copy = files.join(format!(".{}", end.ticket));
                if end.keep {
                    std::fs::rename(copy, files.join("doc.txt")).unwrap();
                } else {
                    std::fs::remove_file(copy).unwrap();
                }
                if lost.load(Ordering::Relaxed) {
                    let _ = request.fail(ErrorCode::Service(1));
                } else {
                    let _ = request.reply(&SaveEndReply { saved: end.keep });
                }
            })
        });
        World {
            dir,
            _launcher: launcher,
            _broker: broker,
            lose,
        }
    }

    fn file(&self) -> PathBuf {
        self.dir.join("doc.txt")
    }

    fn kept(&self) -> Kept {
        let named = ClientOptions::named("org.ultar.editor");
        let bus = Client::connect(&self.dir.join("editor.sock"), named).unwrap();
        Kept::new(open(&self.file()), Some(bus))
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn open(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap()
}

fn to(kept: Kept, then: u8) -> Next<u8> {
    Next {
        kept,
        name: "doc.txt".into(),
        then,
    }
}

fn end(saves: &mut Saves<u8>) -> Ended<u8> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(ended) = saves.ended() {
            return ended;
        }
        assert!(Instant::now() < deadline, "the save did not end");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_slow_launcher_does_not_hold_the_caller() {
    let w = World::new("slow");
    let mut saves = Saves::default();
    let started = Instant::now();
    saves.start(to(w.kept(), 0), b"new".to_vec(), 7, false);
    assert!(started.elapsed() < SLOW, "the caller waited");
    assert!(saves.running() && saves.ended().is_none());
    assert_eq!(std::fs::read(w.file()).unwrap(), b"old", "not half written");
    // closing waits for it, but only once: then the person is asked after all
    assert!(!saves.covers(8, 1), "changed since: it does not hold everything");
    assert!(saves.covers(7, 1));
    assert!(!saves.covers(7, 1));
    assert!(saves.again(8, 0));
    let ended = end(&mut saves);
    assert!(ended.result.is_ok() && ended.again && !ended.new);
    assert_eq!((ended.revision, ended.then), (7, 1));
    assert_eq!(std::fs::read(w.file()).unwrap(), b"new");
    assert!(!saves.running() && !saves.again(8, 0));
    // the handle it gives back is the new file: the next save finds its place with it
    saves.start(to(ended.kept.unwrap(), 0), b"newer".to_vec(), 8, false);
    assert!(end(&mut saves).result.is_ok());
    assert_eq!(std::fs::read(w.file()).unwrap(), b"newer");
}

#[test]
fn a_lost_answer_fails_the_save_but_the_next_one_goes_into_the_same_file() {
    use std::os::unix::fs::MetadataExt;
    let w = World::new("lost");
    let mut kept = w.kept();
    w.lose.store(true, Ordering::Relaxed);
    assert!(kept.save(b"moved").is_err(), "nothing is claimed");
    let there = std::fs::metadata(w.file()).unwrap().ino();
    assert_eq!(kept.file().metadata().unwrap().ino(), there);
    w.lose.store(false, Ordering::Relaxed);
    assert!(kept.save(b"again").is_ok());
    assert_eq!(std::fs::read(w.file()).unwrap(), b"again");
}

#[test]
fn without_a_launcher_it_is_done_at_once_and_a_new_file_waits_its_turn() {
    let w = World::new("place");
    let mut saves = Saves::default();
    saves.start(to(Kept::from(open(&w.file())), 3), b"here".to_vec(), 1, true);
    let ended = saves.ended().expect("done at once");
    assert!(ended.result.is_ok() && ended.new && ended.then == 3);
    assert_eq!(std::fs::read(w.file()).unwrap(), b"here");
    saves.wait(to(Kept::from(open(&w.file())), 5));
    assert_eq!(saves.next().map(|n| n.then), Some(5));
    assert!(saves.next().is_none());
}
