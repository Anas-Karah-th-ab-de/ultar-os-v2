//! One helper for many questions: it stays from one to the next, whoever asks, and there is a new
//! one after a question it did not survive.
#![allow(clippy::unwrap_used)]

use std::time::Duration;
use ultar_apart::{Lost, Origin, Warm};

fn ask(warm: &mut Warm, question: &[u8]) -> Result<Vec<u8>, Lost> {
    warm.ask(question, 1 << 20, Duration::from_secs(60), &|| false)
}

#[test]
fn one_helper_answers_until_a_question_ends_it() {
    static PROBE: Origin = Origin::new("--helper");
    let mut warm = PROBE.warm();
    assert_eq!(ask(&mut warm, b"bab"), Err(Lost::Start), "no program yet");
    PROBE.set(env!("CARGO_BIN_EXE_ultar-apart-probe").into());
    assert_eq!(warm.id(), None, "none before the first question");
    assert_eq!(ask(&mut warm, b"bab").unwrap(), b"ba");
    let first = warm.id().unwrap();
    assert_eq!(ask(&mut warm, b"bcd").unwrap(), b"dc");
    assert_eq!(warm.id(), Some(first));
    assert_eq!(ask(&mut warm, b"x"), Err(Lost::Broken));
    assert_eq!(warm.id(), None);
    assert_eq!(ask(&mut warm, b"bab").unwrap(), b"ba");
    assert_ne!(warm.id(), Some(first));
}

/// (A process ends with the thread that started it: the browser asks from threads that are gone
/// with the picture they fetched, and the next picture had no reader.)
#[test]
fn it_outlives_the_thread_that_asked() {
    static PROBE: Origin = Origin::new("--helper");
    PROBE.set(env!("CARGO_BIN_EXE_ultar-apart-probe").into());
    let mut warm = PROBE.warm();
    let mut ids = Vec::new();
    for _ in 0..3 {
        std::thread::scope(|s| {
            let asked = s.spawn(|| ask(&mut warm, b"bab")).join().unwrap();
            assert_eq!(asked.unwrap(), b"ba");
        });
        ids.push(warm.id().unwrap());
        // (time enough for its end)
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(ids.iter().all(|id| *id == ids[0]), "{ids:?}");
}
