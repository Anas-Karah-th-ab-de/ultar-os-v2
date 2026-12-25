//! Several outputs at a time (OFFEN-PLAN 8.2c T2): a call in the headset while music plays in
//! the speakers, an app in the output it was given, and what happens when such a card goes.
//! Every card can be held once only, as the kernel's sound nodes.

use super::*;
use crate::mix::DUCK_CALL;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// A card and whether somebody holds it.
type Held = (Arc<Mutex<Card>>, Arc<AtomicBool>);

struct Holds(Fake, Arc<AtomicBool>);

impl Device for Holds {
    fn write(&mut self, samples: &[i16]) -> io::Result<usize> {
        self.0.write(samples)
    }
    fn read(&mut self, out: &mut [i16]) -> io::Result<usize> {
        self.0.read(out)
    }
    fn listen(&mut self, who: crate::device::Listen) -> io::Result<()> {
        self.0.listen(who)
    }
    fn rest(&mut self) {
        self.0.rest();
    }
    fn resting(&self) -> bool {
        self.0.resting()
    }
    fn there(&self) -> bool {
        self.0.there()
    }
}

impl Drop for Holds {
    fn drop(&mut self) {
        self.1.store(false, Ordering::Relaxed);
    }
}

fn hold((card, busy): &Held) -> io::Result<Box<dyn Device>> {
    if card.lock().unwrap().gone {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    if busy.swap(true, Ordering::Relaxed) {
        return Err(io::Error::from(io::ErrorKind::ResourceBusy));
    }
    Ok(Box::new(Holds(Fake(card.clone()), busy.clone())))
}

/// A rig with the default card and the cards `ids` beside it.
struct Many {
    r: Rig,
    cards: BTreeMap<String, Held>,
}

impl Many {
    fn new(tag: &str, who: &[(&str, Rights)], ids: &[&str]) -> Many {
        let mut r = Rig::without_card(tag, who);
        let mut cards: BTreeMap<String, Held> = BTreeMap::new();
        for id in ids {
            cards.insert((*id).to_owned(), Held::default());
        }
        let main: Held = (r.card.clone(), Arc::default());
        let all = cards.clone();
        let missing = || io::Error::from(io::ErrorKind::NotFound);
        r.eng.opener = Box::new(move |id| match id {
            None => hold(&main),
            Some(id) => hold(all.get(id).ok_or_else(missing)?),
        });
        let all = cards.clone();
        r.eng.set_call_mic(Box::new(move |id| {
            hold(all.get(id).ok_or_else(missing)?)
        }));
        r.step();
        assert!(r.eng.has_card());
        Many { r, cards }
    }

    fn route(&mut self, routes: Routes) {
        self.r.eng.set_routes(routes);
    }

    fn played(&self, id: &str) -> Vec<i16> {
        self.cards[id].0.lock().unwrap().played.clone()
    }

    fn mic(&self, id: &str, stereo: &[i16]) {
        let mut card = self.cards[id].0.lock().unwrap();
        card.mic.extend(stereo.iter().copied());
    }

    fn plug(&self, id: &str, there: bool) {
        self.cards[id].0.lock().unwrap().gone = !there;
    }
}

fn near(got: f32, want: f32) {
    assert!((got - want).abs() < 0.004, "{got} instead of {want}");
}

fn calls_to(id: &str) -> Routes {
    Routes {
        call: Some(id.into()),
        ..Routes::default()
    }
}

const TWO: [(&str, Rights); 2] = [
    (
        "system.web",
        Rights {
            play: true,
            ring: false,
            call: false,
            capture: true,
        },
    ),
    (
        "system.calld",
        Rights {
            play: false,
            ring: true,
            call: true,
            capture: true,
        },
    ),
];

#[test]
fn a_call_plays_in_its_own_output_and_ducks_the_music_in_the_other() {
    let mut m = Many::new("side-call", &TWO, &["usb0"]);
    m.route(calls_to("usb0"));
    let mut web = m.r.connect("system.web", media()).unwrap();
    let mut call = m.r.connect("system.calld", call_play()).unwrap();
    for _ in 0..150 {
        web.push(&level(240, 0.4)).unwrap();
        call.push(&level(240, 0.2)).unwrap();
        m.r.step();
    }
    assert_eq!(m.r.eng.sides_open(), ["usb0"]);
    near(tail_level(&m.played("usb0"), 400), 0.2);
    near(tail_level(&m.r.played(), 400), 0.4 * DUCK_CALL);
    // the call is over: the headset is let go, the music comes back
    drop(call);
    for _ in 0..300 {
        web.push(&level(240, 0.4)).unwrap();
        m.r.step();
    }
    assert!(m.r.eng.sides_open().is_empty());
    near(tail_level(&m.r.played(), 400), 0.4);
    let quiet = m.played("usb0");
    near(tail_level(&quiet, 400), 0.0);
}

#[test]
fn an_app_moves_to_the_output_it_was_given_while_it_plays() {
    let mut m = Many::new("side-app", &TWO, &["usb0"]);
    m.r.eng.listeners[0].app = Some("browser".into());
    let mut web = m.r.connect("system.web", media()).unwrap();
    let mut feed = |m: &mut Many, steps: usize| {
        for _ in 0..steps {
            web.push(&level(240, 0.3)).unwrap();
            m.r.step();
        }
    };
    feed(&mut m, 100);
    near(tail_level(&m.r.played(), 400), 0.3);
    let given = Routes {
        apps: vec![(Holder::App("browser".into()), "usb0".into())],
        ..Routes::default()
    };
    m.route(given);
    feed(&mut m, 150);
    near(tail_level(&m.played("usb0"), 400), 0.3);
    near(tail_level(&m.r.played(), 400), 0.0);
    // nothing was lost on the way: a gap would be silence in the middle
    let there = m.played("usb0");
    let first = there.iter().position(|s| *s != 0).unwrap();
    assert!(there[first + 400..].iter().all(|s| *s > 9_000));
    m.route(Routes::default());
    feed(&mut m, 150);
    near(tail_level(&m.r.played(), 400), 0.3);
    assert!(m.r.eng.sides_open().is_empty());
}

#[test]
fn a_card_that_goes_hands_its_streams_to_the_default_output_and_gets_them_back() {
    let mut m = Many::new("side-gone", &TWO, &["usb0"]);
    m.route(calls_to("usb0"));
    let mut call = m.r.connect("system.calld", call_play()).unwrap();
    let mut feed = |m: &mut Many, steps: usize| {
        for _ in 0..steps {
            call.push(&level(240, 0.2)).unwrap();
            m.r.step();
        }
    };
    feed(&mut m, 100);
    near(tail_level(&m.played("usb0"), 400), 0.2);
    m.plug("usb0", false);
    feed(&mut m, 100);
    near(tail_level(&m.r.played(), 400), 0.2);
    assert_eq!(m.r.eng.streams(), 1, "the call goes on");
    m.plug("usb0", true);
    // looked for every two seconds
    feed(&mut m, 500);
    near(tail_level(&m.played("usb0"), 400), 0.2);
    near(tail_level(&m.r.played(), 400), 0.0);
}

/// Runs a call and another recorder for a while; what each heard at its end (a level).
fn heard(m: &mut Many, mics: &[(&str, f32)]) -> (f32, f32) {
    let duplex = Hello::new(Class::Call, Direction::Duplex, 48_000, 2);
    let mut call = m.r.connect("system.calld", duplex).unwrap();
    let mut other = m.r.connect("system.web", capture(48_000, 2)).unwrap();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for _ in 0..150 {
        call.push(&level(240, 0.0)).unwrap();
        m.r.mic(&level(240, 0.1));
        for (id, v) in mics {
            m.mic(id, &level(240, *v));
        }
        m.r.step();
        call.pull(&mut a).unwrap();
        other.pull(&mut b).unwrap();
    }
    (tail_level(&a, 400), tail_level(&b, 400))
}

#[test]
fn a_call_hears_the_microphone_of_its_headset_and_nobody_else_does() {
    let mut m = Many::new("side-mic", &TWO, &["usb0"]);
    let mut routes = calls_to("usb0");
    routes.call_mic = Some("usb0".into());
    m.route(routes);
    let (call, other) = heard(&mut m, &[("usb0", 0.25)]);
    near(call, 0.25);
    near(other, 0.1);
}

#[test]
fn a_card_that_only_records_serves_calls_and_the_default_one_when_it_is_gone() {
    let mut m = Many::new("side-miconly", &TWO, &["mic1"]);
    m.route(Routes {
        call_mic: Some("mic1".into()),
        ..Routes::default()
    });
    let (call, other) = heard(&mut m, &[("mic1", 0.3)]);
    near(call, 0.3);
    near(other, 0.1);
    m.r.run(500);
    m.plug("mic1", false);
    let (call, _) = heard(&mut m, &[]);
    near(call, 0.1);
}

#[test]
fn each_output_has_its_own_volume_and_mono_reaches_all() {
    let mut m = Many::new("side-gain", &TWO, &["usb0"]);
    let mut routes = calls_to("usb0");
    routes.gains = vec![("usb0".into(), 250)];
    m.route(routes);
    m.r.eng.set_mono(true);
    let mut call = m.r.connect("system.calld", call_play()).unwrap();
    let left = |v: f32| -> Vec<i16> {
        let one = (v * 32768.0) as i16;
        (0..240).flat_map(|_| [one, 0]).collect()
    };
    for _ in 0..100 {
        call.push(&left(0.4)).unwrap();
        m.r.step();
    }
    // half of the left channel in each speaker, a quarter of the volume
    near(tail_level(&m.played("usb0"), 400), 0.05);
}

#[test]
fn an_output_that_becomes_the_default_one_is_opened_once_and_loses_no_stream() {
    let mut m = Many::new("side-default", &TWO, &["usb0"]);
    m.route(calls_to("usb0"));
    let mut call = m.r.connect("system.calld", call_play()).unwrap();
    let mut feed = |m: &mut Many, steps: usize| {
        for _ in 0..steps {
            call.push(&level(240, 0.2)).unwrap();
            m.r.step();
        }
    };
    feed(&mut m, 100);
    m.r.eng.set_output(Some("usb0".into()));
    m.route(Routes::default());
    feed(&mut m, 100);
    assert!(m.r.eng.has_card(), "not refused as busy");
    assert_eq!(m.r.eng.streams(), 1);
    near(tail_level(&m.played("usb0"), 400), 0.2);
}

/// A call that records from the headset: that microphone runs, the one of the other card does not,
/// and after the call none does.
#[test]
fn a_call_runs_the_microphone_it_uses_and_no_other() {
    use crate::device::Listen;
    let mut m = Many::new("side-mic-off", &TWO, &["usb0"]);
    m.route(Routes {
        call: Some("usb0".into()),
        call_mic: Some("usb0".into()),
        ..Routes::default()
    });
    let listens = |m: &Many| {
        let main = m.r.card.lock().unwrap().listens;
        (main, m.cards["usb0"].0.lock().unwrap().listens)
    };
    m.r.run(100);
    assert_eq!(listens(&m), (Listen::default(), Listen::default()));
    let hello = Hello::new(Class::Call, Direction::Duplex, 16_000, 1);
    let mut call = m.r.connect("system.calld", hello).unwrap();
    for _ in 0..100 {
        call.push(&[0; 80]).unwrap();
        m.r.step();
    }
    let own = Listen {
        main: false,
        own: true,
    };
    assert_eq!(listens(&m).1, own, "the headset's");
    drop(call);
    m.r.run(2_000);
    assert_eq!(listens(&m), (Listen::default(), Listen::default()));
}
