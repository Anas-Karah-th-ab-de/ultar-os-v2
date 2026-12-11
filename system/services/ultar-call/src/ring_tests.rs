use super::*;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::call::Way;

fn entry(number: &str, when_s: i64, direction: Direction) -> LogEntry {
    LogEntry {
        id: 1,
        way: Way::Ultar,
        direction,
        missed: true,
        number: number.to_owned(),
        name: None,
        when_s,
    }
}

#[test]
fn every_tone_but_silent_sounds_and_pauses_in_its_pattern() {
    for tone in [RingTone::Classic, RingTone::Soft, RingTone::Digital] {
        let first: Vec<i16> = (0..RATE as u64 / 10).map(|n| sample(tone, n)).collect();
        assert!(
            first.iter().any(|s| s.unsigned_abs() > 1000),
            "{tone:?} is silent"
        );
        // the start fades in: no click
        assert!(sample(tone, 0).unsigned_abs() < 100);
        // never louder than the level
        assert!(first
            .iter()
            .all(|s| f32::from(s.unsigned_abs()) <= LEVEL * f32::from(i16::MAX) + 1.0));
    }
    // classic: the pause after two seconds
    assert_eq!(sample(RingTone::Classic, u64::from(RATE) * 3), 0);
    assert!((0..1000).all(|n| sample(RingTone::Silent, n) == 0));
}

#[test]
fn a_call_rings_unless_silent_or_quiet_says_no() {
    let mut p = PhonePrefs::default();
    assert!(rings(&p, false, false));
    // do not disturb: the default lets only a repeated call ring
    assert!(!rings(&p, true, false));
    assert!(rings(&p, true, true));
    p.quiet = QuietCalls::Nobody;
    assert!(!rings(&p, true, true));
    p.quiet = QuietCalls::Everyone;
    assert!(rings(&p, true, false));
    p.tone = RingTone::Silent;
    assert!(!rings(&p, false, true));
}

#[test]
fn a_number_is_repeated_only_within_fifteen_minutes_and_incoming() {
    let now = 1_000_000;
    let log = vec![
        entry("+963 11-555", now - 600, Direction::Incoming),
        entry("0999", now - 3600, Direction::Incoming),
        entry("0888", now - 60, Direction::Outgoing),
    ];
    assert!(repeated(&log, "+96311555", now));
    assert!(!repeated(&log, "0999", now));
    assert!(!repeated(&log, "0888", now));
    assert!(!repeated(&log, "", now));
}

struct Buf(Arc<Mutex<Vec<i16>>>);

impl RingSink for Buf {
    fn push(&mut self, samples: &[i16]) -> bool {
        self.0
            .lock()
            .map(|mut b| b.extend_from_slice(samples))
            .is_ok()
    }
}

#[test]
fn the_ringer_keeps_a_little_ahead_and_a_test_ends_by_itself() {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let h = heard.clone();
    let open: OpenSink = Box::new(move || Ok(Box::new(Buf(h.clone())) as Box<dyn RingSink>));
    let mut r = Ringer::new(Some(open));
    let t0 = Instant::now();
    r.start(RingTone::Classic, t0, Some(TEST_LENGTH));
    assert!(r.playing() && r.testing());
    r.pump(t0);
    let lead = heard.lock().unwrap().len();
    assert_eq!(lead as u64, u64::from(RATE) * 120 / 1000);
    r.pump(t0 + Duration::from_millis(50));
    assert_eq!(
        heard.lock().unwrap().len() as u64,
        u64::from(RATE) * 170 / 1000
    );
    // a very late step does not make seconds of backlog
    r.pump(t0 + Duration::from_millis(2900));
    let after = heard.lock().unwrap().len() as u64;
    assert!(after <= u64::from(RATE) * 170 / 1000 + MAX_CHUNK);
    r.pump(t0 + TEST_LENGTH);
    assert!(!r.playing());
    // silent: nothing starts
    r.start(RingTone::Silent, t0, None);
    assert!(!r.playing());
}

#[test]
fn without_a_sound_server_the_ringer_runs_quietly() {
    let open: OpenSink = Box::new(|| Err(io::Error::from(io::ErrorKind::NotFound)));
    let mut r = Ringer::new(Some(open));
    let t0 = Instant::now();
    r.start(RingTone::Soft, t0, None);
    r.pump(t0 + Duration::from_millis(100));
    assert!(r.playing());
    r.stop();
    assert!(!r.playing());
}

#[test]
fn preferences_survive_a_restart_and_a_bad_file_gives_the_defaults() {
    let dir = std::env::temp_dir().join(format!("ultar-callprefs-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("prefs");
    assert_eq!(load(&path), PhonePrefs::default());
    let p = PhonePrefs {
        tone: RingTone::Digital,
        quiet: QuietCalls::Nobody,
        other_devices: false,
        vibrate: false,
    };
    save(&path, &p).unwrap();
    assert_eq!(load(&path), p);
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::write(&path, "garbage\ntone=silent\n").unwrap();
    assert_eq!(load(&path), PhonePrefs::default());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn vibration_follows_the_wish_and_do_not_disturb_but_not_the_tone() {
    let silent = PhonePrefs {
        tone: RingTone::Silent,
        ..PhonePrefs::default()
    };
    assert!(!rings(&silent, false, false));
    assert!(
        vibrates(&silent, false, false),
        "silent tone still vibrates"
    );
    let off = PhonePrefs {
        vibrate: false,
        ..PhonePrefs::default()
    };
    assert!(!vibrates(&off, false, false));
    let nobody = PhonePrefs {
        quiet: QuietCalls::Nobody,
        ..PhonePrefs::default()
    };
    assert!(
        !vibrates(&nobody, true, true),
        "do not disturb holds it back"
    );
    let repeated = PhonePrefs::default();
    assert!(!vibrates(&repeated, true, false));
    assert!(vibrates(&repeated, true, true));
}
