//! Saving on a thread of its own through a real broker: this test is the launcher, and a slow
//! one. The caller goes on at once, the file is whole or as it was, and what is asked for
//! while a save runs follows it.

mod slow;

use slow::{open, World, SLOW};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_pick::{Ended, Kept, Next, Saves};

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
    assert!(
        !saves.covers(8, 1),
        "changed since: it does not hold everything"
    );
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
    saves.start(
        to(Kept::from(open(&w.file())), 3),
        b"here".to_vec(),
        1,
        true,
    );
    let ended = saves.ended().expect("done at once");
    assert!(ended.result.is_ok() && ended.new && ended.then == 3);
    assert_eq!(std::fs::read(w.file()).unwrap(), b"here");
    saves.wait(to(Kept::from(open(&w.file())), 5));
    assert_eq!(saves.waited().map(|n| n.then), Some(5));
    assert!(saves.waited().is_none());
}
