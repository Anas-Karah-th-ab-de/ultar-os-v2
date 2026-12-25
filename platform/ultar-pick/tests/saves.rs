//! Saving on a thread of its own through a real broker: this test is the launcher, and a slow
//! one. The caller goes on at once, the file is whole or as it was, and what is asked for
//! while a save runs follows it.

mod slow;

use slow::{open, World, SLOW};
use std::io::ErrorKind;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_pick::{Ended, Kept, Next, Saves, TELL_AFTER};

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

/// The window tells of a save that takes its time, and of any the person waits for – never of
/// one that is over in a moment.
#[test]
fn the_window_tells_of_a_save_that_takes_its_time() {
    let w = World::new("telling");
    w.hold.store(true, Ordering::Relaxed);
    let mut saves = Saves::default();
    let started = Instant::now();
    saves.start(to(w.kept(), 0), b"new".to_vec(), 7, false);
    while !saves.told() {
        assert!(started.elapsed() < TELL_AFTER * 20, "never told");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(started.elapsed() >= TELL_AFTER, "it only flashes up");
    assert_eq!(saves.telling(), Some(("doc.txt", &0)));
    assert!(!saves.told(), "told once");
    // closing now waits for it: the line says so
    assert!(saves.covers(7, 1) && saves.told());
    assert_eq!(saves.telling(), Some(("doc.txt", &1)));
    w.hold.store(false, Ordering::Relaxed);
    let ended = end(&mut saves);
    assert!(saves.telling().is_none() && !saves.told());
    // asked to save again at once: the person sees that it is under way
    saves.start(to(ended.kept.unwrap(), 0), b"newer".to_vec(), 8, false);
    assert!(saves.again(8, 0));
    assert_eq!(saves.telling(), Some(("doc.txt", &0)));
    end(&mut saves);
}

/// The bytes of a large document are made on the save's thread, and one that has a place of its own
/// is written there; what cannot be made leaves the file as it was.
#[test]
fn a_large_document_is_made_and_written_beside_the_caller() {
    let w = World::new("made");
    let mut saves = Saves::default();
    let caller = std::thread::current().id();
    let apart = move || assert_ne!(std::thread::current().id(), caller);
    let made = move || {
        apart();
        Ok(b"made".to_vec())
    };
    saves.start_made(to(w.kept(), 0), Box::new(made), 7, false);
    let ended = end(&mut saves);
    assert!(ended.result.is_ok());
    assert_eq!(std::fs::read(w.file()).unwrap(), b"made");
    let too_large = || Err(ErrorKind::FileTooLarge.into());
    saves.start_made(to(ended.kept.unwrap(), 0), Box::new(too_large), 8, false);
    let ended = end(&mut saves);
    assert_eq!(ended.result.unwrap_err().kind(), ErrorKind::FileTooLarge);
    assert!(ended.kept.is_some());
    assert_eq!(std::fs::read(w.file()).unwrap(), b"made");
    let place = w.file();
    let write = move || {
        apart();
        std::fs::write(place, "own")
    };
    saves.start_own(("doc.txt".into(), 0), 9, write);
    assert!(saves.covers(9, 4) && saves.telling().is_some());
    let ended = end(&mut saves);
    assert!(ended.result.is_ok() && ended.kept.is_none() && !ended.new);
    assert_eq!((ended.revision, ended.then), (9, 4));
    assert_eq!(std::fs::read(w.file()).unwrap(), b"own");
}
