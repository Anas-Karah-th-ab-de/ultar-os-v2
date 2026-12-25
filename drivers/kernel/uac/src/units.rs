//! The units between a card's terminals (Audio 1.0 §4.3.2, 2.0 §4.7.2) and the controls on the way
//! of the sound.
//!
//! A card that is plugged in stands where its maker left it, and some start muted or at no volume
//! (most likely the microphones built into the G1, 1d6b:a4a7, too: on 25.12.2026 they recorded
//! nothing but zeros). Linux opens them from outside (`alsactl`); here the driver does it once,
//! when the card comes ([`open_ways`]). In every feature unit between a stream and the world
//! outside
//!
//! * mute goes off;
//! * recording, the volume goes to the middle of the gain the card offers, at most
//!   [`RECORD_MOST`] (a card that only turns down: as loud as it can);
//! * playing, the volume stays, unless it is the lowest there is: then it goes to 0 dB. The system
//!   has a volume of its own.
//!
//! Only once: a knob or a key at a headset moves the same controls, and what a person set there
//! stays. Automatic gain stays as the card has it, and so do units on other ways (the own voice in
//! the headset).

use crate::desc::{Choice, Layout, CLASS_AUDIO, SUB_STREAMING};
use crate::v2::{walk, Request, PROTOCOL_V2};
use alloc::vec::Vec;

/// The most a microphone is turned up (1/256 dB): 20 dB.
pub const RECORD_MOST: i16 = 20 * 256;

const SUB_CONTROL: u8 = 1;
const DT_INTERFACE: u8 = 4;
const DT_CS_INTERFACE: u8 = 0x24;
/// Subtype of the descriptor of a streaming interface that names its terminal.
const AS_GENERAL: u8 = 1;
/// The controls of a feature unit (Audio 1.0 A.10.2, 2.0 A.17.7).
const MUTE: u8 = 1;
const VOLUME: u8 = 2;
/// Requests of 1.0 (A.9) and 2.0 (A.14). "Set current" is the same in both.
const SET_CUR: u8 = 0x01;
const V1_GET: [u8; 4] = [0x81, 0x82, 0x83, 0x84]; // current, lowest, highest, step
const V2_CUR: u8 = 0x01;
const V2_RANGE: u8 = 0x02;
/// The descriptors are foreign input: at most this many units, pins of a unit, channels of a
/// feature unit and sub-ranges are looked at.
const MAX_UNITS: usize = 64;
const MAX_PINS: usize = 16;
const MAX_CHANNELS: usize = 16;
const MAX_SUBRANGES: usize = 8;
/// After so many refusals in a row, or requests in all, the card is left alone (a stereo headset
/// takes 17; a card that answers slowly must not hold up the others at its controller).
const REFUSALS: u32 = 3;
const REQUESTS: u32 = 64;

/// What was opened, for the log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Opened {
    /// Mute controls switched off.
    pub mutes: u32,
    /// The volume the output got (1/256 dB), if it was changed.
    pub play: Option<i16>,
    /// The volume the microphone got.
    pub record: Option<i16>,
}

impl core::fmt::Display for Opened {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "mute off at {} controls", self.mutes)?;
        for (what, volume) in [("microphone", self.record), ("output", self.play)] {
            if let Some(v) = volume {
                write!(f, ", {what} set to {} dB", v / 256)?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
enum Kind {
    /// A terminal: of the USB stream, or to the world outside (a speaker, a microphone).
    Terminal { stream: bool },
    /// Which controls the host may set, per channel (the first: all of them): mute, volume.
    Feature(Vec<(bool, bool)>),
    /// It carries sound on.
    Other,
}

/// A unit or terminal of an audio control interface.
#[derive(Clone, Debug)]
struct Unit {
    /// The control interface, and whether it speaks 2.0.
    ac: (u8, bool),
    id: u8,
    kind: Kind,
    /// The units and terminals its sound comes from.
    from: Vec<u8>,
}

impl Unit {
    fn read(ac: (u8, bool), d: &[u8]) -> Option<Unit> {
        let at = |i: usize| d.get(i).copied();
        let pins = |n: usize| {
            let count = usize::from(at(n)?).min(MAX_PINS);
            d.get(n + 1..n + 1 + count).map(<[u8]>::to_vec)
        };
        // the high byte of the terminal's type: 1 is the USB stream
        let terminal = || {
            Some(Kind::Terminal {
                stream: at(5)? == 1,
            })
        };
        let (kind, from) = match (at(2)?, ac.1) {
            (2, _) => (terminal()?, Vec::new()),
            (3, _) => (terminal()?, alloc::vec![at(7)?]),
            // mixer and selector unit (whichever pin a selector is at: all are opened)
            (4 | 5, _) => (Kind::Other, pins(4)?),
            (6, two) => (Kind::Feature(controls(d, two)?), alloc::vec![at(4)?]),
            // effect unit of 2.0; processing and extension units
            (7, true) => (Kind::Other, alloc::vec![at(6)?]),
            (7 | 8, _) | (9, true) => (Kind::Other, pins(6)?),
            _ => return None,
        };
        let id = at(3)?;
        Some(Unit { ac, id, kind, from })
    }

    /// A request to control `what` of channel `ch`.
    fn request(&self, get: bool, request: u8, (what, ch): (u8, usize), len: u16) -> Request {
        (
            if get { 0xa1 } else { 0x21 },
            request,
            u16::from(what) << 8 | ch as u16,
            u16::from(self.id) << 8 | u16::from(self.ac.0),
            len,
        )
    }
}

/// The controls of a feature unit the host may set, per channel.
fn controls(d: &[u8], two: bool) -> Option<Vec<(bool, bool)>> {
    let (first, size) = match two {
        true => (5, 4),
        false => (6, usize::from(*d.get(5)?)),
    };
    // (the last byte is the unit's name)
    let maps = d.get(first..d.len().checked_sub(1)?)?;
    let settable = |m: &[u8]| match two {
        true => (m[0] & 0b11 == 0b11, m[0] & 0b1100 == 0b1100),
        false => (m[0] & 1 != 0, m[0] & 2 != 0),
    };
    let maps = (size > 0).then(|| maps.chunks_exact(size))?;
    Some(maps.take(1 + MAX_CHANNELS).map(settable).collect())
}

/// The terminal of a setting of a streaming interface.
struct Link {
    iface: u8,
    alt: u8,
    terminal: u8,
    /// The control interface it belongs to.
    ac: u8,
}

/// The units of every control interface of `cd`, and the terminals of its streams.
fn read(cd: &[u8]) -> (Vec<Unit>, Vec<Link>) {
    let (mut units, mut links) = (Vec::new(), Vec::new());
    // the control interface the descriptors belong to, or the setting of a streaming interface
    let (mut control, mut stream) = (None, None);
    let mut last = 0;
    walk(cd, |d| match d[1] {
        DT_INTERFACE if d.len() >= 9 => {
            let is = |sub: u8| d[5] == CLASS_AUDIO && d[6] == sub;
            control = is(SUB_CONTROL).then_some((d[2], d[7] == PROTOCOL_V2));
            stream = is(SUB_STREAMING).then_some((d[2], d[3]));
            last = control.map_or(last, |c| c.0);
        }
        DT_CS_INTERFACE if units.len() < MAX_UNITS && links.len() < MAX_UNITS => {
            if let Some(ac) = control {
                units.extend(Unit::read(ac, d));
            } else if let (Some((iface, alt)), [_, _, AS_GENERAL, terminal, ..]) = (stream, d) {
                let (terminal, ac) = (*terminal, last);
                links.push(Link {
                    iface,
                    alt,
                    terminal,
                    ac,
                });
            }
        }
        _ => {}
    });
    (units, links)
}

/// The feature units on the way between the terminal of a stream and the terminals outside.
fn way(units: &[Unit], ac: u8, terminal: u8, records: bool) -> Vec<&Unit> {
    let here: Vec<&Unit> = units.iter().filter(|u| u.ac.0 == ac).collect();
    // everything `set` is fed by (`up`), or everything it feeds
    let spread = |mut set: Vec<u8>, up: bool| loop {
        let more = here.iter().flat_map(|u| match up {
            true if set.contains(&u.id) => u.from.clone(),
            false if u.from.iter().any(|f| set.contains(f)) => alloc::vec![u.id],
            _ => Vec::new(),
        });
        let more: Vec<u8> = more.filter(|id| !set.contains(id)).collect();
        if more.is_empty() || set.len() > MAX_UNITS * MAX_PINS {
            return set;
        }
        set.extend(more);
    };
    let outside = |u: &&&Unit| matches!(u.kind, Kind::Terminal { stream: false });
    let outside = here.iter().filter(outside).map(|u| u.id).collect();
    let ends = (
        spread(alloc::vec![terminal], records),
        spread(outside, !records),
    );
    let between = |u: &&Unit| ends.0.contains(&u.id) && ends.1.contains(&u.id);
    here.into_iter().filter(between).collect()
}

/// Lowest, highest and step of a volume control, in 1/256 dB.
type Range = (i16, i16, i16);

/// The volume a control gets; `None`: it stays. `now`: what it stands at, if the card says so.
fn target((min, max, step): Range, now: Option<i16>, records: bool) -> Option<i16> {
    if min >= max || (!records && now.is_some_and(|v| v > min)) {
        return None;
    }
    let (min, max) = (i32::from(min), i32::from(max));
    let wish = match records {
        true => ((min.max(0) + max) / 2).min(i32::from(RECORD_MOST)),
        false => 0,
    };
    let above = wish.clamp(min, max) - min;
    i16::try_from(min + above - above % i32::from(step).max(1)).ok()
}

fn word(answer: &[u8], at: usize) -> Option<i16> {
    let b = answer.get(at..at + 2)?;
    Some(i16::from_le_bytes([b[0], b[1]]))
}

/// Speaks with the card, within [`REFUSALS`] and [`REQUESTS`].
struct Talk<F> {
    card: F,
    refused: u32,
    left: u32,
}

impl<F: FnMut(Request, &[u8]) -> Option<Vec<u8>>> Talk<F> {
    fn say(&mut self, request: Request, data: &[u8]) -> Option<Vec<u8>> {
        if self.refused >= REFUSALS || self.left == 0 {
            return None;
        }
        self.left -= 1;
        let answer = (self.card)(request, data);
        self.refused = if answer.is_some() {
            0
        } else {
            self.refused + 1
        };
        answer
    }

    fn volume(&mut self, u: &Unit, ch: usize) -> (Option<Range>, Option<i16>) {
        let mut ask = |request: u8, len: u16| {
            let answer = self.say(u.request(true, request, (VOLUME, ch), len), &[]);
            answer.unwrap_or_default()
        };
        if !u.ac.1 {
            let [now, min, max, step] = V1_GET.map(|request| word(&ask(request, 2), 0));
            let range = min.zip(max).map(|(min, max)| (min, max, step.unwrap_or(1)));
            return (range, now);
        }
        let all = ask(V2_RANGE, 2 + 6 * MAX_SUBRANGES as u16);
        let count = usize::from(word(&all, 0).unwrap_or(0) as u16).min(MAX_SUBRANGES);
        let parts: Vec<Range> = (0..count)
            .filter_map(|i| {
                let at = 2 + i * 6;
                Some((word(&all, at)?, word(&all, at + 2)?, word(&all, at + 4)?))
            })
            .collect();
        let (min, max) = (
            parts.iter().map(|p| p.0).min(),
            parts.iter().map(|p| p.1).max(),
        );
        let range = min.zip(max).map(|(min, max)| (min, max, parts[0].2));
        (range, word(&ask(V2_CUR, 2), 0))
    }

    /// Opens the way of one direction.
    fn open(&mut self, way: &[&Unit], records: bool, done: &mut Opened) {
        let of = |u: &&Unit| match &u.kind {
            Kind::Feature(c) => c.clone(),
            _ => Vec::new(),
        };
        // first what shuts it altogether
        for u in way {
            for (ch, _) in of(u).iter().enumerate().filter(|(_, c)| c.0) {
                let off = self.say(u.request(false, SET_CUR, (MUTE, ch), 1), &[0]);
                done.mutes += u32::from(off.is_some());
            }
        }
        for u in way {
            for (ch, _) in of(u).iter().enumerate().filter(|(_, c)| c.1) {
                let (range, now) = self.volume(u, ch);
                let Some(v) = range.and_then(|r| target(r, now, records)) else {
                    continue;
                };
                let request = u.request(false, SET_CUR, (VOLUME, ch), 2);
                if self.say(request, &v.to_le_bytes()).is_some() {
                    *if records {
                        &mut done.record
                    } else {
                        &mut done.play
                    } = Some(v);
                }
            }
        }
    }
}

/// Opens the ways of the streams of `layout` through the card with configuration descriptor `cd`:
/// called once, when it is plugged in and configured. `card` sends one class request with its data
/// and returns the answer (empty for data towards the card); `None`: refused.
pub fn open_ways(
    cd: &[u8],
    layout: &Layout,
    card: impl FnMut(Request, &[u8]) -> Option<Vec<u8>>,
) -> Opened {
    let (units, links) = read(cd);
    let mut talk = Talk {
        card,
        refused: 0,
        left: REQUESTS,
    };
    let mut done = Opened::default();
    for (choice, records) in [(&layout.record, true), (&layout.play, false)] {
        let of = |c: &Choice| {
            let mut links = links.iter();
            links.find(|l| (l.iface, l.alt) == (c.alt.iface, c.alt.alt))
        };
        if let Some(l) = choice.as_ref().and_then(of) {
            talk.open(&way(&units, l.ac, l.terminal, records), records, &mut done);
        }
    }
    done
}

#[cfg(test)]
#[path = "units_tests.rs"]
mod tests;
