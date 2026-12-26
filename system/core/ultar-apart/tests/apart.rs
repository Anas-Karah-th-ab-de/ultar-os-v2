//! The helper process as an app uses it: answers go over whole, it has no rights left, and it
//! is gone at once when it is stopped, takes too long, breaks off or is not wanted any more.
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use ultar_apart::{Helper, Lost};

const LONG: Duration = Duration::from_secs(60);
const MOST: usize = 1 << 20;

fn start(flag: &str) -> Helper {
    let program = Path::new(env!("CARGO_BIN_EXE_ultar-apart-probe"));
    Helper::start(program, flag).unwrap()
}

/// The process is gone (nobody else gets its id so soon).
fn gone(id: u32) -> bool {
    !Path::new(&format!("/proc/{id}")).exists()
}

#[test]
fn questions_are_answered_one_after_the_other_whole() {
    let mut helper = start("--helper");
    let never = || false;
    let back = helper.ask(b"babc", MOST, LONG, &never).unwrap();
    assert_eq!(back, b"cba");
    // far more than the socket holds at once, both ways
    let mut large = vec![b'b'];
    large.extend((0..900_000u32).map(|i| (i % 251) as u8));
    let back = helper.ask(&large, MOST, LONG, &never).unwrap();
    assert!(back.iter().eq(large[1..].iter().rev()));
    let id = helper.id();
    assert!(!gone(id));
    drop(helper);
    assert!(gone(id));
}

#[test]
fn the_helper_can_do_nothing_but_answer() {
    let mut helper = start("--helper");
    let can = helper.ask(b"m", MOST, LONG, &|| false).unwrap();
    assert_eq!(
        String::from_utf8(can).unwrap(),
        "",
        "f file, s socket, p program, a memory, e environment"
    );
}

#[test]
fn it_is_gone_when_nobody_waits_any_more() {
    // the person goes on while it works
    let mut helper = start("--helper");
    let (id, began, on) = (helper.id(), Instant::now(), AtomicBool::new(false));
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(Duration::from_millis(300));
            on.store(true, Ordering::SeqCst);
        });
        let stop = || on.load(Ordering::SeqCst);
        assert_eq!(helper.ask(b"?", MOST, LONG, &stop), Err(Lost::Stopped));
    });
    assert!(gone(id) && began.elapsed() < Duration::from_secs(20));
    assert_eq!(helper.ask(b"b", MOST, LONG, &|| false), Err(Lost::Stopped));
    // it takes longer than it may
    let mut helper = start("--helper");
    let (id, short) = (helper.id(), Duration::from_millis(300));
    assert_eq!(helper.ask(b"?", MOST, short, &|| false), Err(Lost::Slow));
    assert!(gone(id));
}

#[test]
fn a_helper_that_breaks_off_or_says_too_much_costs_only_its_answer() {
    for (question, most) in [(b"x", MOST), (b"l", 99_999)] {
        let mut helper = start("--helper");
        let id = helper.id();
        assert_eq!(
            helper.ask(question, most, LONG, &|| false),
            Err(Lost::Broken)
        );
        assert!(gone(id));
    }
    // more than it takes: it reads nothing of it
    let mut helper = start("--helper");
    let question = vec![b'b'; (1 << 20) + 1];
    assert_eq!(
        helper.ask(&question, MOST, LONG, &|| false),
        Err(Lost::Broken)
    );
    let missing = Helper::start(Path::new("/nowhere/ultar-none"), "--helper");
    assert_eq!(missing.err(), Some(Lost::Start));
}

#[test]
fn it_ends_itself_when_a_question_takes_too_long() {
    // the app waits a minute, the helper allows itself less than a second
    let mut helper = start("--short");
    assert_eq!(helper.ask(b"b1", MOST, LONG, &|| false).unwrap(), b"1");
    let began = Instant::now();
    assert_eq!(helper.ask(b"?", MOST, LONG, &|| false), Err(Lost::Broken));
    assert!(began.elapsed() < Duration::from_secs(30));
}
