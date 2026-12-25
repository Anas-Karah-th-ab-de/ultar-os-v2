//! The real `ultar-voiced` on a bus with stand-ins for the audio service and the helper, and
//! stand-in programs for the speech recogniser and the speech output (see `common`). The
//! audio is synthetic: these tests prove the plumbing, the off-by-default rule, the locked
//! screen and the speaker check, not the recognition of real voices (that needs a microphone
//! and a person).

mod common;

use common::*;
use std::sync::atomic::Ordering;
use std::time::Duration;
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::messages::sysdialog::AuthResult;
use ultar_bus::messages::voice::{
    EnrollKind, Forget, Phase, SetEnabled, SetLanguage, SetLocked, SetModel, Test, TestResult,
    VoiceError, VoiceOutcome, VoiceState,
};
use ultar_bus::Text;
use ultar_svckit::testkit::{wait_until, WAIT};

const SETTLE: Duration = Duration::from_millis(800);

#[test]
fn it_is_off_and_deaf_until_the_person_switches_it_on_and_trains_the_word() {
    let b = bench("voice-off", true);
    let state = b.until("the first state", |_| true);
    assert!(!state.enabled && state.phase == Phase::Idle);
    assert!(state.ready.stt && state.ready.tts);
    assert!(!state.wake.enrolled && !state.secret.enrolled && !state.voice.enrolled);
    // switching it on without a trained word does not open the microphone
    assert_eq!(b.ask(&SetEnabled { on: true }).outcome, VoiceOutcome::Done);
    let state = b.until("it is on, but not trained", |s| s.enabled);
    assert_eq!(state.error, Some(VoiceError::NotEnrolled));
    std::thread::sleep(Duration::from_millis(2_500));
    let capture = b.seen.capture.lock().unwrap().clone();
    assert!(
        capture.is_empty(),
        "the microphone was asked for: {capture:?}"
    );
    // audio that nobody asked for is never looked at
    b.speak_unheard(&word_then_request(400.0, &word(300.0, 1.0, 1.0)));
    assert_eq!(b.asked(), 0);
}

#[test]
fn training_listens_only_for_the_takes_and_leaves_it_off() {
    let b = bench("voice-train", true);
    b.until("up", |_| true);
    b.enrol_word(EnrollKind::Wake, 400.0);
    let state = b.until("trained", |s| s.wake.enrolled);
    assert!(!state.enabled, "training does not switch it on");
    b.until("idle", |s| s.phase == Phase::Idle);
    assert!(wait_until(WAIT, || {
        b.seen.capture.lock().unwrap().last() == Some(&false)
    }));
}

#[test]
fn the_word_the_request_and_the_answer() {
    let b = listening("voice-flow");
    assert!(
        wait_until(WAIT, || b.seen.capture.lock().unwrap().last()
            == Some(&true)),
        "the microphone-in-use topic never said it is on"
    );
    b.set_text("open the settings");
    b.speak(&word_then_request(400.0, &word(500.0, 1.05, 2.0)));
    assert!(
        wait_until(WAIT, || b.asked() == 1),
        "the helper never heard the request"
    );
    assert_eq!(
        b.seen.asked.lock().unwrap()[0],
        ("open the settings".to_owned(), false)
    );
    assert!(b.log("started.log").contains("-l ar"));
    assert!(b.log("requests.log").contains("/inference"));
    assert!(
        b.log("requests.log").contains("True"),
        "the recording is a WAV"
    );
    // the tone first, then the answer, was played; the answer was spoken
    assert!(
        wait_until(WAIT, || b.tone_level(880.0) > 0.03
            && b.tone_level(440.0) > 0.03),
        "the tone ({:.3}) and the answer ({:.3}) did not both reach the card ({} bytes)",
        b.tone_level(880.0),
        b.tone_level(440.0),
        b.played_bytes()
    );
    assert!(!b.log("said.log").trim().is_empty());
    b.until("listening again", |s| s.phase == Phase::Listening);
    // another word wakes nothing
    b.speak(&word_then_request(3_500.0, &word(500.0, 1.0, 2.0)));
    std::thread::sleep(SETTLE);
    assert_eq!(b.asked(), 1);
}

/// SECURITY-AUDIT S-05: voice control learns from the lock screen (`lock.state`) whether the
/// session is locked – nobody has to call `voice.set_locked` for it.
#[test]
fn the_lock_screen_tells_voice_control_that_the_session_is_locked() {
    let b = bench("voice-lockstate", false);
    let lock = b.lock_screen();
    lock.publish(&LockStatus { locked: true }).unwrap();
    b.until("locked by the lock screen", |s| s.locked);
    lock.publish(&LockStatus { locked: false }).unwrap();
    b.until("unlocked by the lock screen", |s| !s.locked);
}

#[test]
fn on_a_locked_screen_only_the_secret_word_wakes_and_the_helper_is_told() {
    let b = listening("voice-locked");
    assert_eq!(
        b.ask(&SetLocked { locked: true }).outcome,
        VoiceOutcome::Done
    );
    b.until("locked", |s| s.locked && s.phase == Phase::Listening);
    b.speak(&word_then_request(400.0, &word(500.0, 1.05, 2.0)));
    std::thread::sleep(SETTLE);
    assert_eq!(b.asked(), 0, "the wake word works on a locked screen");
    b.set_text("what time is it");
    b.speak(&word_then_request(1_500.0, &word(500.0, 1.05, 2.0)));
    assert!(wait_until(WAIT, || b.asked() == 1));
    assert_eq!(
        b.seen.asked.lock().unwrap()[0],
        ("what time is it".to_owned(), true)
    );
    b.until("listening again", |s| s.phase == Phase::Listening);
    // unlocked again: the wake word works
    assert_eq!(
        b.ask(&SetLocked { locked: false }).outcome,
        VoiceOutcome::Done
    );
    b.until("unlocked", |s| !s.locked && s.phase == Phase::Listening);
    b.set_text("open the settings");
    b.speak(&word_then_request(400.0, &word(500.0, 1.05, 2.0)));
    assert!(wait_until(WAIT, || b.asked() == 2));
    assert!(!b.seen.asked.lock().unwrap()[1].1);
}

/// What the service said so far contains the sentence `key` this often.
fn said(b: &Bench, key: &str) -> usize {
    let tr = ultar_voiced::speech::translator("ar");
    let sentence = ultar_voiced::speech::say(&tr, &Text::key(key));
    assert!(!sentence.is_empty() && sentence != key);
    b.log("said.log").matches(sentence.trim()).count()
}

/// OFFEN-PLAN 5.6: a stranger's request is refused aloud; the system dialog asks the person in
/// front once whether it was them, and with their PIN the next request passes once.
#[test]
fn another_voice_is_refused_aloud_until_the_person_typed_their_pin() {
    let b = listening("voice-stranger");
    let questions = || b.seen.questions.load(Ordering::SeqCst);
    let answer = |result| *b.seen.answer.lock().unwrap() = Some(result);
    let refused = |times: usize| {
        let heard = || said(&b, "voice.say.not_standard_user") == times;
        assert!(wait_until(WAIT, heard), "{}", b.log("said.log"));
        b.until("listening again", |s| s.phase == Phase::Listening);
    };
    let stranger = word_then_request(400.0, &word(2_600.0, 1.0, 2.0));
    b.speak(&stranger);
    b.until("the question is on the screen", |s| s.verify_needed);
    refused(1);
    assert_eq!(said(&b, "voice.say.confirm_owner"), 1);
    // while it is there no second one is put before the person
    b.speak(&stranger);
    refused(2);
    assert_eq!((questions(), b.asked()), (1, 0), "a stranger was heard");
    // the right PIN: the person hears it, the next request passes – once
    answer(AuthResult::Authorized);
    b.until("confirmed", |s| !s.verify_needed);
    assert!(wait_until(WAIT, || said(&b, "voice.say.owner_ok") == 1));
    b.until("listening again", |s| s.phase == Phase::Listening);
    b.set_text("call mum");
    b.speak(&stranger);
    assert!(wait_until(WAIT, || b.asked() == 1));
    assert_eq!(b.seen.asked.lock().unwrap()[0].0, "call mum");
    b.until("listening again", |s| s.phase == Phase::Listening);
    // cancelled: nothing passes, and the next stranger does not bring the question back at once
    b.speak(&stranger);
    b.until("asked again", |s| s.verify_needed);
    refused(3);
    answer(AuthResult::Cancelled);
    b.until("cancelled", |s| !s.verify_needed);
    b.speak(&stranger);
    refused(4);
    assert_eq!((questions(), b.asked()), (2, 1));
    assert_eq!(said(&b, "voice.say.owner_ok"), 1);
}

/// On a locked screen the PIN belongs to the lock screen: a refused voice opens no question.
#[test]
fn a_refused_voice_puts_no_question_over_a_locked_screen() {
    let b = listening("voice-stranger-locked");
    b.ask(&SetLocked { locked: true });
    b.until("locked", |s| s.locked && s.phase == Phase::Listening);
    b.speak(&word_then_request(1_500.0, &word(2_600.0, 1.0, 2.0)));
    let refused = || said(&b, "voice.say.not_standard_user") == 1;
    assert!(wait_until(WAIT, refused), "{}", b.log("said.log"));
    b.until("listening again", |s| s.phase == Phase::Listening);
    assert_eq!(said(&b, "voice.say.confirm_owner"), 0);
    assert_eq!(b.seen.questions.load(Ordering::SeqCst), 0);
    assert_eq!(b.asked(), 0);
}

/// OFFEN-PLAN 1.6: voice control and the trained words belong to the person who switched it on
/// and spoke them. The first person in front gets what the device had; for the next one it is
/// off, knows no word and hears nothing.
#[test]
fn each_person_has_their_own_words_and_switch() {
    let b = listening("voice-people");
    let theirs = |s: &VoiceState| s.enabled && s.wake.enrolled;
    let nothing = |s: &VoiceState| !s.enabled && !s.wake.enrolled && s.phase == Phase::Idle;
    b.in_front(Some("amal"));
    std::thread::sleep(SETTLE);
    b.until("amal has what was there", theirs);
    b.in_front(None);
    b.until("nobody's at the sign-in screen", nothing);
    b.in_front(Some("omar"));
    std::thread::sleep(SETTLE);
    b.until("nothing of amal's for omar", nothing);
    assert!(wait_until(WAIT, || {
        b.seen.capture.lock().unwrap().last() == Some(&false)
    }));
    b.speak_unheard(&word_then_request(400.0, &word(500.0, 1.05, 2.0)));
    std::thread::sleep(SETTLE);
    assert_eq!(b.asked(), 0);
    // omar's own choice is not amal's
    let german = SetLanguage { tag: "de".into() };
    assert_eq!(b.ask(&german).outcome, VoiceOutcome::Done);
    b.until("omar's language", |s| s.language == "de");
    b.in_front(Some("amal"));
    b.until("amal's own again", |s| theirs(s) && s.language != "de");
    b.until("it listens again", |s| s.phase == Phase::Listening);
    // omar's account is removed: nothing of his stays, amal's does
    assert!(b.kept("omar").exists());
    b.removed("omar");
    assert!(wait_until(WAIT, || !b.kept("omar").exists()));
    assert!(b.kept("amal").exists());
}

#[test]
fn switching_it_off_stops_the_stream_and_nothing_is_heard() {
    let b = listening("voice-end");
    assert_eq!(b.ask(&SetEnabled { on: false }).outcome, VoiceOutcome::Done);
    b.until("off", |s| !s.enabled && s.phase == Phase::Idle);
    assert!(wait_until(WAIT, || {
        b.seen.capture.lock().unwrap().last() == Some(&false)
    }));
    b.speak_unheard(&word_then_request(400.0, &word(500.0, 1.05, 2.0)));
    std::thread::sleep(SETTLE);
    assert_eq!(b.asked(), 0);
}

#[test]
fn the_test_button_hears_the_word_and_forgetting_removes_it() {
    let b = bench("voice-test", true);
    b.until("up", |_| true);
    assert_eq!(b.ask(&Test {}).outcome, VoiceOutcome::NotEnrolled);
    b.enrol_word(EnrollKind::Wake, 400.0);
    assert_eq!(b.ask(&Test {}).outcome, VoiceOutcome::Done);
    b.until("waiting", |s| s.test == TestResult::Waiting);
    let mut audio = quiet(0.4);
    audio.extend(word(400.0, 1.0, 0.75));
    audio.extend(quiet(0.7));
    b.speak(&audio);
    b.until("heard", |s| s.test == TestResult::Heard);
    // forgetting the word removes it and the test cannot run any more
    let forget = Forget {
        kind: EnrollKind::Wake,
    };
    assert_eq!(b.ask(&forget).outcome, VoiceOutcome::Done);
    let state = b.until("forgotten", |s| !s.wake.enrolled);
    assert_eq!(state.wake.clips, 0);
    assert_eq!(b.ask(&Test {}).outcome, VoiceOutcome::NotEnrolled);
}

#[test]
fn choices_are_checked_and_a_missing_model_is_said() {
    let b = bench("voice-choices", false);
    let state = b.until("up", |_| true);
    assert!(!state.ready.stt, "no model installed");
    let language = |tag: &str| SetLanguage { tag: tag.into() };
    assert_eq!(b.ask(&language("xx")).outcome, VoiceOutcome::Invalid);
    assert_eq!(b.ask(&language("en")).outcome, VoiceOutcome::Done);
    b.until("language", |s| s.language == "en");
    let model = |name: &str| SetModel { name: name.into() };
    assert_eq!(b.ask(&model("huge")).outcome, VoiceOutcome::Invalid);
    assert_eq!(b.ask(&model("small")).outcome, VoiceOutcome::NotInstalled);
    assert_eq!(b.ask(&SetEnabled { on: true }).outcome, VoiceOutcome::Done);
    let state = b.until("on without a model", |s| s.enabled);
    assert_eq!(state.error, Some(VoiceError::NoStt));
    assert!(b.seen.capture.lock().unwrap().is_empty());
    // a model the model-pack service installs meanwhile is seen without a restart
    // (OFFEN-PLAN 5.14a), and one it removes is gone again
    let file = b.models().join("ggml-small.bin");
    std::fs::write(&file, b"model").unwrap();
    let installed = |s: &VoiceState| s.models.iter().any(|m| m.name == "small" && m.installed);
    b.until("installed while running", installed);
    assert_eq!(b.ask(&model("small")).outcome, VoiceOutcome::Done);
    std::fs::remove_file(&file).unwrap();
    b.until("removed while running", |s: &VoiceState| !installed(s));
}
