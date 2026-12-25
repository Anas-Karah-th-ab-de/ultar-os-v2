//! What nobody uses is off (found on the device 25.12.2026: a USB microphone recorded from the
//! second second after the start, for nobody): a microphone runs only while somebody hears it, the
//! output of a card stops after ten seconds of silence and loses nothing of the next sound.

use super::*;
use crate::device::Listen;

const MAIN: Listen = Listen {
    main: true,
    own: false,
};

const WHO: [(&str, Rights); 2] = [
    (
        "system.web",
        Rights {
            play: true,
            ring: false,
            call: false,
            capture: false,
        },
    ),
    (
        "system.mesh",
        Rights {
            play: false,
            ring: false,
            call: false,
            capture: true,
        },
    ),
];

fn listens(r: &Rig) -> Listen {
    r.card.lock().unwrap().listens
}

#[test]
fn the_microphone_runs_only_while_somebody_hears_it() {
    let mut r = Rig::new("mic-off", &WHO);
    let mut web = r.connect("system.web", media()).unwrap();
    for _ in 0..400 {
        web.push(&level(240, 0.3)).unwrap();
        r.step();
    }
    assert_eq!(
        r.card.lock().unwrap().listened,
        0,
        "it plays, nobody records"
    );
    // a recorder comes and goes
    let rec = r.connect("system.mesh", capture(16_000, 1)).unwrap();
    r.run(20);
    assert_eq!(listens(&r), MAIN);
    drop(rec);
    r.run(900);
    assert_eq!(listens(&r), MAIN, "whoever listens in pieces finds it on");
    r.run(1_000);
    assert_eq!(listens(&r), Listen::default(), "off within two seconds");
    // the words spoken to the helper, and the level in the settings
    r.eng.set_bus_capture(vec!["system.voiced".into()]);
    r.run(10);
    assert_eq!(listens(&r), MAIN);
    r.eng.set_bus_capture(Vec::new());
    r.run(2_000);
    assert_eq!(listens(&r), Listen::default());
    r.eng.set_level_watch(vec!["app.settings".into()]);
    r.run(10);
    assert_eq!(listens(&r), MAIN);
    assert_eq!(r.card.lock().unwrap().listened, 3);
}

#[test]
fn the_master_switch_turns_the_microphone_off_at_once() {
    let mut r = Rig::new("mic-master", &WHO);
    r.eng.set_bus_capture(vec!["system.voiced".into()]);
    r.run(10);
    assert_eq!(listens(&r), MAIN);
    r.eng.set_mic_on(false);
    r.step();
    assert_eq!(listens(&r), Listen::default(), "not unread: off");
    r.eng.set_bus_capture(vec!["system.voiced".into()]);
    r.run(100);
    assert_eq!(listens(&r), Listen::default(), "whoever asks meanwhile");
    r.eng.set_mic_on(true);
    r.run(10);
    assert_eq!(listens(&r), MAIN);
}

#[test]
fn the_output_stops_after_ten_seconds_of_silence_and_loses_nothing_of_the_next_sound() {
    let mut r = Rig::new("out-rest", &WHO);
    let mut web = r.connect("system.web", media()).unwrap();
    for _ in 0..40 {
        web.push(&level(240, 0.3)).unwrap();
        r.step();
    }
    // the stream stays open (a film on pause) and sends nothing
    r.run(9_500);
    assert_eq!(r.card.lock().unwrap().rested, 0);
    r.run(2_000);
    assert_eq!(r.card.lock().unwrap().rested, 1, "once, not at every look");
    r.run(20_000);
    assert_eq!(r.card.lock().unwrap().rested, 1);
    let before = r.played().len();
    r.run(1_000);
    assert_eq!(
        r.played().len(),
        before,
        "nothing is written while it rests"
    );
    // the next sound: 100 ms, every frame another value
    let ramp: Vec<i16> = (1..=4_800i16).flat_map(|i| [i, i]).collect();
    for piece in ramp.chunks(480) {
        web.push(piece).unwrap();
        r.step();
    }
    r.run(200);
    assert!(!r.card.lock().unwrap().rests);
    // laid over its last frame; a sound fades in over its first milliseconds
    let played = r.played().split_off(before);
    let end = played
        .iter()
        .position(|s| *s >= 4_800)
        .expect("the last frame is played");
    let start = end
        .checked_sub(ramp.len() - 2)
        .expect("as many frames as were sent");
    let sound = || played[start..].iter().zip(&ramp);
    assert!(
        sound().take(2 * 480).all(|(a, b)| (0..=*b).contains(a)),
        "the fade"
    );
    let near = |a: i16, b: i16| (i32::from(a) - i32::from(b)).abs() <= 1;
    let same = sound()
        .skip(2 * 480)
        .filter(|(a, b)| near(**a, **b))
        .count();
    assert_eq!(
        same,
        ramp.len() - 2 * 480,
        "from the first frame to the last"
    );
}

/// No write tells that a resting card was pulled out: the engine looks, and whoever waits with an
/// open stream plays on in the next card.
#[test]
fn a_card_pulled_out_while_it_rests_is_noticed_and_the_streams_stay() {
    let mut r = Rig::new("rest-gone", &WHO);
    let mut web = r.connect("system.web", media()).unwrap();
    web.push(&level(2_400, 0.3)).unwrap();
    r.run(12_000);
    assert_eq!(r.card.lock().unwrap().rested, 1);
    r.events.clear();
    r.card.lock().unwrap().gone = true;
    r.run(2_100);
    assert!(r.events.contains(&Event::Card(false)));
    assert_eq!((r.eng.has_card(), r.eng.streams()), (false, 1));
    r.plug();
    r.run(2_100);
    assert!(r.eng.has_card());
    let before = r.played().len();
    for _ in 0..40 {
        web.push(&level(240, 0.3)).unwrap();
        r.step();
    }
    assert!(r.played().len() > before + 9_600, "the same stream sounds");
}

/// The headset is pulled out in the middle of the music: it goes on in the next card, for the same
/// stream. (The player ran on in silence, also after the headset was back; test device in a VM,
/// 25.12.2026.) A card that fails all the time is not opened anew at every step.
#[test]
fn a_card_pulled_out_while_it_plays_hands_its_streams_to_the_next_one() {
    let mut r = Rig::new("play-gone", &WHO);
    let mut web = r.connect("system.web", media()).unwrap();
    let mut feed = |r: &mut Rig| {
        for _ in 0..40 {
            web.push(&level(240, 0.3)).unwrap();
            r.step();
        }
    };
    feed(&mut r);
    let (next, speakers) = Fake::new();
    *r.slot.lock().unwrap() = Some(next);
    r.card.lock().unwrap().gone = true;
    feed(&mut r);
    assert_eq!((r.eng.has_card(), r.eng.streams()), (true, 1));
    let heard = tail_level(&speakers.lock().unwrap().played, 400);
    assert!((heard - 0.3).abs() < 0.01, "{heard}");

    // the next one fails, too, and so does everything that is opened after it
    speakers.lock().unwrap().gone = true;
    let broken = Fake(r.card.clone());
    *r.slot.lock().unwrap() = Some(broken);
    let before = r.asked.lock().unwrap().len();
    let _ = web.push(&level(240, 0.3));
    r.run(1_500);
    assert_eq!(r.asked.lock().unwrap().len(), before, "it waits");
    assert_eq!(r.eng.streams(), 0, "and the client is told");
}
