//! The helper for the next file is started before anybody asks for it, and goes with the window.
//! (A test of its own: it looks at all children of its process.)
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_apart::{Readers, Rooms};

/// The processes started here that still run.
fn children() -> Vec<u32> {
    let threads = std::fs::read_dir("/proc/self/task").unwrap().flatten();
    let of = |t: std::fs::DirEntry| std::fs::read_to_string(t.path().join("children"));
    let all: String = threads.filter_map(|t| of(t).ok()).collect();
    all.split_whitespace().map(|c| c.parse().unwrap()).collect()
}

/// The only child, once there is one that is none of `not`.
fn only(not: &[u32]) -> u32 {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let mut new = children();
        new.retain(|c| !not.contains(c));
        if let [one] = new.as_slice() {
            return *one;
        }
        assert!(Instant::now() < end, "{new:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_next_helper_is_ready_and_none_is_left_over() {
    let rooms = Rooms {
        question: 1 << 20,
        answer: 1 << 20,
    };
    let program = PathBuf::from(env!("CARGO_BIN_EXE_ultar-apart-probe"));
    let readers = Readers::new(program, "--once", rooms);
    let ready = only(&[]);
    let first = readers.next().unwrap();
    assert_eq!(first.id(), ready, "nobody waited for it");
    let ready = only(&[first.id()]);
    let second = readers.next().unwrap();
    assert_eq!(second.id(), ready);
    let waits = only(&[first.id(), second.id()]);
    drop((first, second));
    assert_eq!(children(), [waits]);
    // it goes with the window
    drop(readers);
    let end = Instant::now() + Duration::from_secs(60);
    while !children().is_empty() {
        assert!(Instant::now() < end, "a helper outlives the window");
        std::thread::sleep(Duration::from_millis(5));
    }
}
