//! Music that plays moves to another card (N-166, G1 on 25 December 2026: at the headset two thirds
//! of it were silence). The cards are USB sound cards as the kernel's driver runs them: packets of a
//! millisecond, long on their way before they are played, silence in those that nothing is there
//! for, each card by its own clock. The player is the media player's: it keeps its sound a fixed
//! time ahead of its own clock, not of the card's.

use super::*;
use std::collections::VecDeque;
use ultar_hal_linux::sound::node::Position;

/// Packets on their way, and the frames of one.
const COMING: usize = 48;
const PACKET: usize = 48;
/// Most frames that wait for a packet.
const WAITING: usize = 9600;

#[derive(Default)]
struct Usb {
    /// Its clock is so much faster than the system's (parts in a million).
    ppm: f64,
    /// Sound that waits for a packet, the packets on their way, the frames put into packets so far.
    waiting: VecDeque<i16>,
    coming: VecDeque<Vec<i16>>,
    moved: u64,
    played: Vec<i16>,
    /// Milliseconds that did not make a packet yet.
    part: f64,
}

impl Usb {
    fn arm(&mut self) {
        let packet = (0..PACKET).map(|_| self.waiting.pop_front().unwrap_or(0));
        let packet: Vec<i16> = packet.collect();
        self.moved += PACKET as u64;
        self.coming.push_back(packet);
    }

    fn go_on(&mut self, ms: f64) {
        self.part += ms * (1.0 + self.ppm / 1e6);
        while self.part >= 1.0 {
            self.part -= 1.0;
            if let Some(p) = self.coming.pop_front() {
                self.played.extend(p);
                self.arm();
            }
        }
    }
}

/// The open node of such a card.
struct Plug(Arc<Mutex<Usb>>);

impl Plug {
    fn new(card: &Arc<Mutex<Usb>>) -> Plug {
        let mut c = card.lock().unwrap();
        c.waiting.clear();
        c.moved = 0;
        (0..COMING).for_each(|_| c.arm());
        Plug(card.clone())
    }
}

impl Drop for Plug {
    fn drop(&mut self) {
        self.0.lock().unwrap().coming.clear();
    }
}

impl Device for Plug {
    fn write(&mut self, samples: &[i16]) -> io::Result<usize> {
        let mut c = self.0.lock().unwrap();
        let n = (samples.len() / 2).min(WAITING - c.waiting.len());
        let left = samples[..n * 2].chunks_exact(2).map(|f| f[0]);
        c.waiting.extend(left);
        Ok(n * 2)
    }

    fn read(&mut self, _: &mut [i16]) -> io::Result<usize> {
        Ok(0)
    }

    fn position(&mut self) -> Option<Position> {
        let c = self.0.lock().unwrap();
        Some(Position {
            written: c.moved + c.waiting.len() as u64,
            played: c.moved - (c.coming.len() * PACKET) as u64,
            ..Position::default()
        })
    }

    fn committed(&self) -> u64 {
        (COMING * PACKET) as u64
    }
}

/// The media player: 150 ms ahead of its clock, in pieces of 1152 frames.
struct Player {
    stream: Stream,
    clock: f64,
    written: u64,
    rest: Vec<i16>,
}

impl Player {
    fn go_on(&mut self, ms: f64) {
        self.clock += ms;
        loop {
            let took = self.stream.push(&self.rest).unwrap();
            self.rest.drain(..took);
            if !self.rest.is_empty() || self.written as f64 / 48.0 > self.clock + 150.0 {
                return;
            }
            self.rest = vec![9_000; 1152 * 2];
            self.written += 1152;
        }
    }
}

/// Milliseconds without sound in what a card played, and in how many pieces of a millisecond or
/// more: what the measuring headset counts.
fn gaps(played: &[i16]) -> (usize, usize) {
    let (mut still, mut pieces, mut run) = (0, 0, 0);
    for s in played {
        run = if s.abs() <= 64 { run + 1 } else { 0 };
        still += match run {
            0..48 => 0,
            48 => 48,
            _ => 1,
        };
        pieces += usize::from(run == 48);
    }
    (still / 48, pieces)
}

/// Music in one card for five seconds, then in the other one for twenty. The engine gets its turn
/// after `turns()` ms. What was still in the first card, and in the second one: in its first second
/// and after that.
fn moved(tag: &str, mut turns: impl FnMut() -> f64) -> [(usize, usize); 3] {
    let mut r = Rig::without_card(tag, &[("system.web", play_rights())]);
    let card = |ppm| {
        let usb = Usb {
            ppm,
            ..Usb::default()
        };
        Arc::new(Mutex::new(usb))
    };
    let (first, second) = (card(120.0), card(-250.0));
    let (a, b) = (first.clone(), second.clone());
    r.eng.opener = Box::new(move |id| {
        let card = if id.is_some() { &b } else { &a };
        Ok(Box::new(Plug::new(card)) as Box<dyn Device>)
    });
    r.eng.reopen();
    let mut music = Player {
        stream: r.connect("system.web", media()).unwrap(),
        clock: 0.0,
        written: 0,
        rest: Vec::new(),
    };
    let mut play = |r: &mut Rig, seconds: f64| {
        let mut left = seconds * 1000.0;
        while left > 0.0 {
            let ms = turns();
            left -= ms;
            first.lock().unwrap().go_on(ms);
            second.lock().unwrap().go_on(ms);
            music.go_on(ms);
            r.now = r.now - STEP + Duration::from_secs_f64(ms / 1000.0);
            r.step();
        }
    };
    play(&mut r, 5.0);
    r.eng.set_output(Some("usb0".into()));
    play(&mut r, 20.0);
    let (first, second) = (first.lock().unwrap(), second.lock().unwrap());
    [
        gaps(&first.played[48_000..]),
        gaps(&second.played[..48_000]),
        gaps(&second.played[48_000..]),
    ]
}

/// A number below 1, always the same ones.
fn chance(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
    (*seed >> 40) as f64 / (1u64 << 24) as f64
}

/// The engine wants its turn every 5 ms; a kernel that looks for sleepers at its tick, and the
/// service's own work, make it up to 25.
#[test]
fn music_goes_on_in_another_card_without_a_gap() {
    let (mut seed, mut n) = (7u64, 0u32);
    let turns = || {
        n += 1;
        // (every five seconds the service looks at the cards)
        5.0 + chance(&mut seed) * if n.is_multiple_of(500) { 20.0 } else { 8.0 }
    };
    let [first, begin, rest] = moved("move", turns);
    println!("first card {first:?}, the second one at first {begin:?}, then {rest:?}");
    // (48 ms: the packets that were on their way before the first sound)
    assert_eq!((first, rest), ((0, 0), (0, 0)));
    assert!(begin.0 <= COMING + 1 && begin.1 == 1, "{begin:?}");
}

/// A machine that lets the engine in 20 times a second only (G1, with the page of the settings open
/// that asked the service all the time): the card runs dry a few times, then the engine keeps more
/// in front of it – as much as the longest wait so far needs, so one that is longer still may be
/// heard once.
#[test]
fn a_card_that_ran_dry_gets_more_in_front_of_it() {
    let mut seed = 3u64;
    let [_, begin, rest] = moved("move-slow", || 40.0 + chance(&mut seed) * 20.0);
    println!("the second card at first {begin:?}, then {rest:?}");
    assert!(begin.0 < 200, "{begin:?}");
    assert!(rest.1 <= 1, "{rest:?}");
}
