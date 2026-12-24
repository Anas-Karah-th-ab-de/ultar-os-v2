//! A card with a clock of its own and a driver that puts silence in front of late sound (what the
//! nodes of the Ultar kernel are): the queue in front of the speaker stays as long as it should be,
//! and the echo of a long call stays out of its microphone – as long as the card says where it is.

use super::*;
use ultar_hal_linux::sound::node::Position;

/// What the kernel's drivers do: silence in front of a late writer, most a writer may be ahead.
const LEAD: u64 = 2400;
const AHEAD: u64 = 9600;

/// The card: a ring for the speaker, a microphone in the same room.
#[derive(Default)]
struct Room {
    /// Frames a second beside 48 000 (its clock against the system's).
    drift: f64,
    part: f64,
    /// Everything the speaker got, mono, by frame number; how far it played.
    ring: Vec<f32>,
    played: u64,
    /// Recorded and not yet read; frames read.
    mic: std::collections::VecDeque<i16>,
    read: u64,
    /// Times silence was put in front, and the longest the queue ever was.
    late: u32,
    longest: u64,
    /// It answers where it is.
    tells: bool,
}

impl Room {
    /// The card goes on for `ms`: the microphone hears the speaker 10 ms and 25 ms later.
    fn go_on(&mut self, ms: f64) {
        self.part += ms * (48_000.0 + self.drift) / 1000.0;
        while self.part >= 1.0 {
            self.part -= 1.0;
            let heard = |back: u64| {
                let at = self.played.checked_sub(back)?;
                self.ring.get(at as usize).copied()
            };
            let s = 0.30 * heard(480).unwrap_or(0.0) + 0.15 * heard(1200).unwrap_or(0.0);
            let s = (s * 32768.0) as i16;
            self.mic.extend([s, s]);
            self.played += 1;
        }
    }

    fn place(&self) -> Position {
        let end = self.ring.len() as u64;
        let recorded = self.read + self.mic.len() as u64 / 2;
        Position {
            written: if end < self.played {
                self.played + LEAD
            } else {
                end
            },
            played: self.played,
            recorded,
            read: self.read,
        }
    }
}

struct Speaker(Arc<Mutex<Room>>);

impl Device for Speaker {
    fn write(&mut self, samples: &[i16]) -> io::Result<usize> {
        let mut r = self.0.lock().unwrap();
        if (r.ring.len() as u64) < r.played {
            let start = (r.played + LEAD) as usize;
            r.ring.resize(start, 0.0);
            r.late += 1;
        }
        let queued = r.ring.len() as u64 - r.played;
        let n = (samples.len() / 2).min(AHEAD.saturating_sub(queued) as usize);
        let mono = |f: &[i16]| (f32::from(f[0]) + f32::from(f[1])) / 65536.0;
        r.ring.extend(samples[..n * 2].chunks_exact(2).map(mono));
        r.longest = r.longest.max(queued + n as u64);
        Ok(n * 2)
    }

    fn read(&mut self, out: &mut [i16]) -> io::Result<usize> {
        let mut r = self.0.lock().unwrap();
        let n = (out.len() / 2).min(r.mic.len() / 2);
        for (o, s) in out.iter_mut().zip(r.mic.drain(..n * 2)) {
            *o = s;
        }
        r.read += n as u64;
        Ok(n * 2)
    }

    fn position(&mut self) -> Option<Position> {
        let r = self.0.lock().unwrap();
        r.tells.then(|| r.place())
    }
}

/// A call of `seconds` with the speaker on; the engine stands still for `stall` ms halfway. Returns
/// how far the echo is down in the last second (dB), and the card.
fn call(tag: &str, room: Room, seconds: u64, stall: f64) -> (f32, Room) {
    let who = [
        ("system.calld", call_rights()),
        ("system.mesh", mic_rights()),
    ];
    let mut r = Rig::without_card(tag, &who);
    let card = Arc::new(Mutex::new(room));
    let mut there = Some(Speaker(card.clone()));
    r.eng.opener = Box::new(move |_| match there.take() {
        Some(s) => Ok(Box::new(s) as Box<dyn Device>),
        None => Err(io::Error::from(io::ErrorKind::NotFound)),
    });
    r.eng.reopen();
    let mut hello = Hello::new(Class::Call, Direction::Duplex, 16_000, 1);
    hello.echo_cancel = true;
    let mut call = r.connect("system.calld", hello).unwrap();
    let mut plain = r.connect("system.mesh", capture(16_000, 1)).unwrap();
    let (mut with, mut without) = (Vec::new(), Vec::new());
    let (mut seed, mut far) = (5u64, 0.0f32);
    for step in 0..seconds * 200 {
        call.push(&mic::far_chunk(&mut seed, &mut far)).unwrap();
        if step == seconds * 100 {
            r.now += Duration::from_secs_f64(stall / 1000.0);
            card.lock().unwrap().go_on(stall);
        }
        card.lock().unwrap().go_on(5.0);
        r.step();
        call.pull(&mut with).unwrap();
        plain.pull(&mut without).unwrap();
    }
    let last = |x: &[i16]| rms(&mic::volts(&x[x.len() - 16_000..]));
    let (left, echo) = (last(&with), last(&without));
    assert!(echo > 0.01, "there is an echo to remove");
    let down = 20.0 * (echo / left.max(1e-9)).log10();
    drop(r);
    let room = std::mem::take(&mut *card.lock().unwrap());
    (down, room)
}

#[test]
fn the_echo_stays_away_when_the_cards_clock_is_not_the_systems() {
    let slow = |tells| Room {
        drift: -960.0,
        tells,
        ..Room::default()
    };
    // two percent slow for 6 s: what 100 ppm do in 20 minutes
    let (down, room) = call("drift", slow(true), 6, 0.0);
    println!("slow card, says where it is: echo {down:.1} dB down");
    assert!(down > 20.0, "{down} dB");
    assert_eq!(room.late, 1, "only the first sound was late");
    assert!(
        room.longest <= QUEUE_SEEN + PERIOD as u64,
        "{} frames queued",
        room.longest
    );
    // by the clock of the system the queue grows until the echo comes later than the filter looks
    let (down, room) = call("drift-by-clock", slow(false), 6, 0.0);
    println!("the same by the clock: {down:.1} dB down, {} queued", room.longest);
    assert!(down < 10.0, "{down} dB without knowing the place");
}

#[test]
fn a_fast_card_never_runs_dry_and_the_queue_stays_at_its_length() {
    let fast = |tells| Room {
        drift: 960.0,
        tells,
        ..Room::default()
    };
    let (down, room) = call("fast", fast(true), 6, 0.0);
    println!("fast card, says where it is: {down:.1} dB down, late {}", room.late);
    assert!(down > 20.0 && room.late == 1, "{down} dB, late {}", room.late);
    let (_, room) = call("fast-by-clock", fast(false), 6, 0.0);
    assert!(room.late > 1, "by the clock it runs dry: {}", room.late);
}

#[test]
fn after_a_standstill_the_echo_is_found_again_where_it_is() {
    let tells = Room {
        tells: true,
        ..Room::default()
    };
    // 300 ms: the queue ran dry, the driver put silence in front
    let (down, room) = call("stall", tells, 6, 300.0);
    println!("after a standstill of 300 ms: {down:.1} dB down, late {}", room.late);
    assert!(room.late == 2 && down > 20.0, "{down} dB, late {}", room.late);
}
