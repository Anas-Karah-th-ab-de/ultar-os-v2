//! The ringtone of incoming calls and how calls ring (`call.prefs`, `call.set_prefs`,
//! `call.ring_test`): the tones are made here (no sound files), played through the sound
//! server as a stream of class `ring` (right `audio.ring`; it goes over music and pauses for a
//! call's voice), and the preferences are kept in a small file beside the call log.
//!
//! Whether a call rings: never with [`RingTone::Silent`]; while "Do not disturb" is on only as
//! [`QuietCalls`] says (a call always shows). The decision is [`rings`], the "same number again
//! within 15 minutes" test is [`repeated`]; whether it vibrates is [`vibrates`] (the pulses are
//! `crate::buzz`).
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_bus::messages::call::{
    Direction, LogEntry, PhonePrefs, QuietCalls, RingTone, REPEATED_WITHIN_S,
};

/// Sample rate of the tones (mono); the sound server converts.
pub const RATE: u32 = 16_000;
/// How far the tone is made ahead of the clock (the sound server's buffer covers the steps).
const LEAD: Duration = Duration::from_millis(120);
/// Most samples made in one step (a late step does not build a long backlog).
const MAX_CHUNK: u64 = RATE as u64 / 2;
/// Fade at both ends of a beep, in samples (8 ms): no click.
const FADE: u64 = RATE as u64 / 125;
/// Loudness of a tone (part of full scale).
const LEVEL: f32 = 0.28;
/// How long `call.ring_test` plays.
pub const TEST_LENGTH: Duration = Duration::from_secs(3);

/// One part of a pattern: its length in milliseconds and the frequencies sounding (none: a
/// pause).
type Part = (u32, &'static [f32]);

const CLASSIC: &[Part] = &[(2000, &[440.0, 480.0]), (2000, &[])];
const SOFT: &[Part] = &[(300, &[523.25]), (150, &[]), (300, &[659.25]), (1250, &[])];
const DIGITAL: &[Part] = &[
    (90, &[1318.5]),
    (60, &[]),
    (90, &[1318.5]),
    (60, &[]),
    (90, &[1318.5]),
    (60, &[]),
    (90, &[1318.5]),
    (1500, &[]),
];

fn pattern(tone: RingTone) -> &'static [Part] {
    match tone {
        RingTone::Classic => CLASSIC,
        RingTone::Soft => SOFT,
        RingTone::Digital => DIGITAL,
        RingTone::Silent => &[],
    }
}

/// Sample `n` (counted from the start of the ringing) of `tone`.
pub fn sample(tone: RingTone, n: u64) -> i16 {
    let parts = pattern(tone);
    let cycle: u64 = parts
        .iter()
        .map(|(ms, _)| u64::from(*ms) * u64::from(RATE) / 1000)
        .sum();
    if cycle == 0 {
        return 0;
    }
    let mut at = n % cycle;
    for (ms, freqs) in parts {
        let len = u64::from(*ms) * u64::from(RATE) / 1000;
        if at < len {
            if freqs.is_empty() {
                return 0;
            }
            let fade = (at.min(len - 1 - at) as f32 / FADE as f32).min(1.0);
            let t = n as f32 / RATE as f32;
            let sum: f32 = freqs
                .iter()
                .map(|f| (std::f32::consts::TAU * f * t).sin())
                .sum();
            let v = sum / freqs.len() as f32 * LEVEL * fade;
            return (v * f32::from(i16::MAX)) as i16;
        }
        at -= len;
    }
    0
}

/// Whether a ringing call may make itself felt at all: always, while "Do not disturb" is on
/// only as `prefs.quiet` says (`repeated`: the same number called within 15 minutes).
pub fn rings_through(prefs: &PhonePrefs, do_not_disturb: bool, repeated: bool) -> bool {
    if !do_not_disturb {
        return true;
    }
    match prefs.quiet {
        QuietCalls::Nobody => false,
        QuietCalls::Repeated => repeated,
        QuietCalls::Everyone => true,
    }
}

/// Whether a ringing call makes a sound: never with the silent tone, else [`rings_through`].
pub fn rings(prefs: &PhonePrefs, do_not_disturb: bool, repeated: bool) -> bool {
    prefs.tone != RingTone::Silent && rings_through(prefs, do_not_disturb, repeated)
}

/// Whether a ringing call vibrates (on a device with a motor): when the person wants it, with
/// every tone (the silent one too), and [`rings_through`].
pub fn vibrates(prefs: &PhonePrefs, do_not_disturb: bool, repeated: bool) -> bool {
    prefs.vibrate && rings_through(prefs, do_not_disturb, repeated)
}

/// Digits of a number (and a leading `+`): how two numbers are compared here.
fn plain(number: &str) -> String {
    number
        .chars()
        .enumerate()
        .filter(|(i, c)| c.is_ascii_digit() || (*i == 0 && *c == '+'))
        .map(|(_, c)| c)
        .collect()
}

/// True when `number` called (an incoming entry of the log) within the last 15 minutes before
/// `now_s` (seconds since the epoch).
pub fn repeated(log: &[LogEntry], number: &str, now_s: i64) -> bool {
    let want = plain(number);
    !want.is_empty()
        && log.iter().any(|e| {
            e.direction == Direction::Incoming
                && plain(&e.number) == want
                && now_s.saturating_sub(e.when_s) <= REPEATED_WITHIN_S as i64
                && e.when_s <= now_s
        })
}

/// Where a ringtone goes: the sound server's stream (or a test's buffer).
pub trait RingSink: Send {
    /// Plays `samples` (mono, [`RATE`]); `false` when the sink is gone.
    fn push(&mut self, samples: &[i16]) -> bool;
}

/// Opens a sink for one ringing (the sound server's stream of class `ring`).
pub type OpenSink = Box<dyn FnMut() -> io::Result<Box<dyn RingSink>> + Send>;

/// A stream of the sound server as a sink.
struct StreamSink(ultar_audio_stream::Stream);

impl RingSink for StreamSink {
    fn push(&mut self, samples: &[i16]) -> bool {
        self.0.push(samples).is_ok()
    }
}

/// The sound server's stream of class `ring` at `socket`, opened for each ringing.
pub fn stream_sink(socket: PathBuf) -> OpenSink {
    use ultar_audio_stream::{Class, Direction as Dir, Hello};
    Box::new(move || {
        let hello = Hello::new(Class::Ring, Dir::Play, RATE, 1);
        let stream = crate::pcm::open_stream(&socket, hello)?;
        Ok(Box::new(StreamSink(stream)) as Box<dyn RingSink>)
    })
}

/// Plays a ringtone while it is wanted.
pub struct Ringer {
    open: Option<OpenSink>,
    sink: Option<Box<dyn RingSink>>,
    tone: RingTone,
    started: Option<Instant>,
    sent: u64,
    /// The end of a `call.ring_test`.
    until: Option<Instant>,
}

impl Ringer {
    /// A ringer that plays through `open` (`None`: no sound server, nothing plays).
    pub fn new(open: Option<OpenSink>) -> Ringer {
        Ringer {
            open,
            sink: None,
            tone: RingTone::Silent,
            started: None,
            sent: 0,
            until: None,
        }
    }

    /// True while a tone plays (or should: the sound server may be missing).
    pub fn playing(&self) -> bool {
        self.started.is_some()
    }

    /// True while a `call.ring_test` plays.
    pub fn testing(&self) -> bool {
        self.until.is_some()
    }

    /// Starts `tone` at `now`; `length` ends it by itself (a test). Silent stops.
    pub fn start(&mut self, tone: RingTone, now: Instant, length: Option<Duration>) {
        self.stop();
        if tone == RingTone::Silent {
            return;
        }
        // without the sound server the call still shows: nothing to do here
        self.sink = self.open.as_mut().and_then(|o| o().ok());
        self.tone = tone;
        self.started = Some(now);
        self.sent = 0;
        self.until = length.map(|l| now + l);
    }

    /// Stops the tone (closing the stream ends it at the sound server).
    pub fn stop(&mut self) {
        self.sink = None;
        self.started = None;
        self.until = None;
    }

    /// Makes the tone up to a little ahead of `now`.
    pub fn pump(&mut self, now: Instant) {
        let Some(start) = self.started else {
            return;
        };
        if self.until.is_some_and(|u| now >= u) {
            self.stop();
            return;
        }
        let due = (now.saturating_duration_since(start) + LEAD).as_micros() as u64
            * u64::from(RATE)
            / 1_000_000;
        // a step that came very late skips what is long past
        if due > self.sent + MAX_CHUNK {
            self.sent = due - MAX_CHUNK;
        }
        if due <= self.sent {
            return;
        }
        let chunk: Vec<i16> = (self.sent..due).map(|n| sample(self.tone, n)).collect();
        self.sent = due;
        if let Some(sink) = self.sink.as_mut() {
            if !sink.push(&chunk) {
                self.sink = None;
            }
        }
    }
}

/// First line of the preferences file.
const HEADER: &str = "ULTAR-CALLPREFS 1";

fn word(tone: RingTone) -> &'static str {
    match tone {
        RingTone::Classic => "classic",
        RingTone::Soft => "soft",
        RingTone::Digital => "digital",
        RingTone::Silent => "silent",
    }
}

fn quiet_word(q: QuietCalls) -> &'static str {
    match q {
        QuietCalls::Nobody => "nobody",
        QuietCalls::Repeated => "repeated",
        QuietCalls::Everyone => "everyone",
    }
}

/// The preferences in `path` (the defaults when the file is missing or unreadable).
pub fn load(path: &Path) -> PhonePrefs {
    let mut p = PhonePrefs::default();
    let Ok(text) = fs::read_to_string(path) else {
        return p;
    };
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return p;
    }
    for line in lines.take(8) {
        match line.split_once('=') {
            Some(("tone", v)) => {
                if let Some(t) = RingTone::ALL.into_iter().find(|t| word(*t) == v) {
                    p.tone = t;
                }
            }
            Some(("quiet", v)) => {
                if let Some(q) = QuietCalls::ALL.into_iter().find(|q| quiet_word(*q) == v) {
                    p.quiet = q;
                }
            }
            Some(("others", v)) => p.other_devices = v != "0",
            Some(("vibrate", v)) => p.vibrate = v != "0",
            _ => {}
        }
    }
    p
}

/// Keeps `prefs` in `path` (mode 0600, written beside it and renamed).
pub fn save(path: &Path, prefs: &PhonePrefs) -> io::Result<()> {
    let text = format!(
        "{HEADER}\ntone={}\nquiet={}\nothers={}\nvibrate={}\n",
        word(prefs.tone),
        quiet_word(prefs.quiet),
        u8::from(prefs.other_devices),
        u8::from(prefs.vibrate)
    );
    let tmp = path.with_extension("tmp");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(&tmp, path)?;
    if let Some(dir) = path.parent() {
        File::open(dir)?.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "ring_tests.rs"]
mod tests;
