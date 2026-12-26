//! The ways of sound through the built-in codec, between its converters and its pins (HDA 1.0a, sections 7.1 and 7.3):
//! found by asking the nodes, switched on, and which of them is used. For the kernel's driver (`gen_hda`) and the driver
//! process (`ultar-tontreiber`).
//!
//! A notebook has loudspeakers and a socket for headphones, each behind pins of their own, and a microphone of its own
//! beside the one of a headset. What is in the socket decides: headphones silence the loudspeakers and a headset's
//! microphone takes the place of the built-in one, until it is pulled out – or until somebody chooses the other one
//! ([`Ways::choose`]); that holds until something is plugged in or pulled out again. A desktop computer has the same with
//! the green socket at its back and the headphones' at its front.
//!
//! Every answer of the codec is bounded: the range of its nodes, the length of its lists, the length of a way. A codec
//! that does not answer ends the search with what was found so far.

use crate::digital::{parameter, Codec};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

mod search;
pub use search::connections;
use search::{Candidate, Search};

/// Node kinds (parameter 9, bits 20 to 23).
const TO_SOUND: u32 = 0;
const FROM_SOUND: u32 = 1;
const MIXER: u32 = 2;
const PIN: u32 = 4;
/// Bits of parameter 9: an amplifier at the inputs, one at the output, values of its own for them, it reports by itself.
const IN_AMPLIFIER: u32 = 1 << 1;
const OUT_AMPLIFIER: u32 = 1 << 2;
const OWN_AMPLIFIER: u32 = 1 << 3;
const REPORTS: u32 = 1 << 7;
/// Bits of a pin's parameter 12: it measures only when told to, it knows whether something is plugged in, it has an
/// amplifier for headphones, it plays, it hears, it has a switch for an amplifier outside.
const TOLD_TO_SENSE: u32 = 1 << 1;
const SENSES: u32 = 1 << 2;
const DRIVES_PHONES: u32 = 1 << 3;
const PLAYS: u32 = 1 << 4;
const HEARS: u32 = 1 << 5;
const OUTSIDE_AMPLIFIER: u32 = 1 << 16;
/// Most nodes on a way.
const LONGEST: usize = 6;

/// What the driver's streams carry: the format word (section 3.7.1) and the numbers of the streams.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Streams {
    /// 48 kHz, 16 bit, two channels: `0x0011`.
    pub format: u16,
    /// The output's.
    pub out: u8,
    /// The input's; `None`: the controller has none.
    pub inn: Option<u8>,
}

/// Which way is wanted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wish {
    /// The socket when something is in it, else the other one.
    #[default]
    ByPlug,
    /// What is built in, whatever is plugged in.
    BuiltIn,
    /// The socket.
    Socket,
}

impl Wish {
    /// From the letter in which a program says it (`/dev/ultar/pcm-weg`); `Some(None)`: it leaves things as they are,
    /// `None`: not one of them.
    pub fn of_letter(letter: u8) -> Option<Option<Self>> {
        match letter {
            b'-' => Some(None),
            b'0' => Some(Some(Self::ByPlug)),
            b'1' => Some(Some(Self::BuiltIn)),
            b'2' => Some(Some(Self::Socket)),
            _ => None,
        }
    }

    /// From two bits, as [`Chosen::bits`] has them.
    fn of_bits(bits: u16) -> Self {
        match bits & 3 {
            1 => Self::BuiltIn,
            2 => Self::Socket,
            _ => Self::ByPlug,
        }
    }
}

/// What somebody chose, numbered, for a driver process: the same choice made again is another one, for something may have
/// been plugged in between.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    /// Where it is to play.
    pub out: Wish,
    /// What it is to hear.
    pub inn: Wish,
    /// Its number (1 to 255 round and round); 0: nobody chose anything.
    pub number: u8,
}

impl Chosen {
    /// The next choice (`None`: as it was).
    pub fn then(self, out: Option<Wish>, inn: Option<Wish>) -> Self {
        Self {
            out: out.unwrap_or(self.out),
            inn: inn.unwrap_or(self.inn),
            number: self.number.checked_add(1).unwrap_or(1),
        }
    }

    /// As twelve bits: the output, the input, the number.
    pub fn bits(self) -> u16 {
        self.out as u16 | (self.inn as u16) << 2 | u16::from(self.number) << 4
    }

    /// From [`Chosen::bits`].
    pub fn of_bits(bits: u16) -> Self {
        Self {
            out: Wish::of_bits(bits),
            inn: Wish::of_bits(bits >> 2),
            number: (bits >> 4) as u8,
        }
    }
}

/// One node on a way and the input the way goes on through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Step {
    node: u8,
    input: u8,
}

/// Where a way begins: a pin and its way (from the pin to a converter, or from the converter to the pin).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Way {
    pin: u8,
    steps: Vec<Step>,
}

/// What is used together: the loudspeakers, or a socket.
#[derive(Clone, Debug, PartialEq, Eq)]
struct End {
    /// What it is ([`pins::out_word`], [`pins::in_word`]).
    word: &'static str,
    ways: Vec<Way>,
    /// Its first pin tells whether something is plugged in; with the pin's abilities.
    senses: Option<(u8, u32)>,
    /// It is a part of the computer, not a socket.
    built_in: bool,
}

impl End {
    fn new(
        ways: Vec<Way>,
        candidates: &[Candidate],
        word: fn(u32) -> &'static str,
    ) -> Option<Self> {
        let pin = ways.first()?.pin;
        let p = candidates.iter().find(|p| p.node == pin)?;
        Some(Self {
            word: word(p.config),
            ways,
            senses: p.senses().then_some((pin, p.able)),
            built_in: p.built_in(),
        })
    }
}

/// One direction of the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Side {
    /// Used while nothing is in the socket; the only one of most computers without a battery.
    first: End,
    socket: Option<End>,
    /// Whether something is in the socket; `None`: the codec cannot tell.
    plugged: Option<bool>,
    /// Where `first` is a socket as well: nothing is in it. `None`: it is none, or cannot tell.
    empty: Option<bool>,
    wish: Wish,
}

/// Which ends of a side are in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Used {
    first: bool,
    socket: bool,
}

impl Side {
    fn used(&self) -> Used {
        let socket = match (&self.socket, self.wish, self.plugged) {
            (None, _, _) | (_, Wish::BuiltIn, _) => false,
            (_, Wish::Socket, _) => true,
            // (nobody knows: both play, as long as nobody chooses)
            (_, Wish::ByPlug, None) => {
                return Used {
                    first: true,
                    socket: true,
                }
            }
            (_, Wish::ByPlug, Some(plugged)) => plugged,
        };
        Used {
            first: !socket,
            socket,
        }
    }

    /// Whether nobody hears the card: it has no loudspeakers of its own, and nothing is in any socket it plays to. `None`:
    /// it has some, or cannot tell.
    fn unheard(&self) -> Option<bool> {
        let beside = self.socket.is_some() && self.plugged != Some(false);
        self.empty.map(|empty| empty && !beside)
    }

    /// The pin of `first` where that is a socket that tells what is plugged in, with its abilities.
    fn first_socket(&self) -> Option<(u8, u32)> {
        self.first.senses.filter(|_| !self.first.built_in)
    }

    /// The word of what is in use.
    fn word(&self) -> &'static str {
        match &self.socket {
            Some(socket) if !self.used().first => socket.word,
            _ => self.first.word,
        }
    }

    /// The pin of what is in use.
    pub fn pin(&self) -> u8 {
        let end = match &self.socket {
            Some(socket) if !self.used().first => socket,
            _ => &self.first,
        };
        end.ways.first().map_or(0, |w| w.pin)
    }

    fn ends(&self) -> impl Iterator<Item = &End> {
        core::iter::once(&self.first).chain(&self.socket)
    }
}

/// The ways of a codec, switched on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ways {
    /// Vendor (upper half) and device of the codec.
    pub id: u32,
    group: u8,
    /// The converter the output ends at.
    pub dac: u8,
    /// The converter of the input; `None`: nothing to hear with.
    pub adc: Option<u8>,
    /// Where it plays.
    pub out: Side,
    /// What it hears.
    pub inn: Option<Side>,
}

/// Switches the nodes of a way on: power, every amplifier at 0 dB, of several inputs only the way's own. `group`: the
/// audio group, which has the values of the nodes that have none of their own.
fn open(c: &mut impl Codec, group: u8, way: &Way) {
    for s in &way.steps {
        c.ask(s.node, 0x7_0500);
        let able = parameter(c, s.node, 9).unwrap_or(0);
        let from = if able & OWN_AMPLIFIER != 0 {
            s.node
        } else {
            group
        };
        if able & OUT_AMPLIFIER != 0 {
            let even = parameter(c, from, 0x12).unwrap_or(0) & 0x7f;
            c.ask(s.node, 0x3_b000 | even);
        }
        let kind = able >> 20 & 0xf;
        let inputs = parameter(c, s.node, 0xe).unwrap_or(0) & 0x7f;
        if able & IN_AMPLIFIER != 0 && kind != PIN {
            let even = parameter(c, from, 0xd).unwrap_or(0) & 0x7f;
            for i in 0..inputs.clamp(1, 16) {
                let silent = if i == u32::from(s.input) { 0 } else { 0x80 };
                c.ask(s.node, 0x3_7000 | i << 8 | silent | even);
            }
        }
        if inputs > 1 && kind != MIXER {
            c.ask(s.node, 0x7_0100 | u32::from(s.input));
        }
    }
}

/// Asks `pin` whether something is plugged in (section 7.3.3.15).
fn sense(c: &mut impl Codec, pin: u8, able: u32) -> Option<bool> {
    if able & TOLD_TO_SENSE != 0 {
        c.ask(pin, 0x7_0900)?;
    }
    c.ask(pin, 0xf_0900).map(|v| v >> 31 != 0)
}

/// The same, and from now on it says by itself when that changes.
fn watch(c: &mut impl Codec, (pin, able): (u8, u32)) -> Option<bool> {
    if parameter(c, pin, 9).unwrap_or(0) & REPORTS != 0 {
        c.ask(pin, 0x7_0880 | REPORT);
    }
    sense(c, pin, able)
}

impl Ways {
    /// Finds the ways of the codec and switches them on for `streams`; `None`: it has no way to play.
    pub fn find(c: &mut impl Codec, streams: Streams) -> Option<Self> {
        let id = parameter(c, 0, 0)?;
        let mut search = Search::new(c)?;
        let out = search.side_out()?;
        let inn = streams.inn.and_then(|_| search.side_in());
        let mut ways = Self {
            id,
            group: search.group,
            dac: out.first.ways.first()?.steps.last()?.node,
            adc: inn.as_ref().map(|(adc, _)| *adc),
            out,
            inn: inn.map(|(_, side)| side),
        };
        ways.switch_on(c, streams);
        Some(ways)
    }

    /// Switches the ways on, also after the controller was reset: the codec forgot everything then.
    pub fn switch_on(&mut self, c: &mut impl Codec, streams: Streams) {
        power(c, self.group);
        for way in self.out.ends().flat_map(|e| &e.ways) {
            open(c, self.group, way);
            if parameter(c, way.pin, 0xc).unwrap_or(0) & OUTSIDE_AMPLIFIER != 0 {
                c.ask(way.pin, 0x7_0c02);
            }
        }
        self.carry(c, streams);
        for side in core::iter::once(&mut self.out).chain(&mut self.inn) {
            let socket = side.socket.as_ref().and_then(|s| s.senses);
            side.plugged = socket.and_then(|s| watch(c, s));
        }
        self.out.empty = self
            .out
            .first_socket()
            .and_then(|s| watch(c, s))
            .map(|plugged| !plugged);
        self.play(c);
        self.hear(c);
    }

    /// The converters carry the driver's streams (sections 7.3.3.8 and 7.3.3.11): said again before a stream starts.
    pub fn carry(&self, c: &mut impl Codec, streams: Streams) {
        let outs = self.out.ends().flat_map(|e| &e.ways);
        let outs = outs.filter_map(|w| w.steps.last().map(|s| (s.node, streams.out)));
        for (node, stream) in outs.chain(self.adc.zip(streams.inn)) {
            // (one that does not answer is not asked on: every silence takes its time)
            if c.ask(node, 0x2_0000 | u32::from(streams.format)).is_none() {
                return;
            }
            c.ask(node, 0x7_0600 | u32::from(stream) << 4);
        }
    }

    /// Asks the sockets whether something was plugged in or pulled out, and follows. `true`: [`Ways::about`] says something
    /// else than before. Without an answer everything is as it was.
    pub fn look(&mut self, c: &mut impl Codec) -> bool {
        let mut changed = [false; 2];
        let sides = core::iter::once(&mut self.out).chain(&mut self.inn);
        for (side, changed) in sides.zip(&mut changed) {
            let Some((pin, able)) = side.socket.as_ref().and_then(|s| s.senses) else {
                continue;
            };
            let Some(now) = sense(c, pin, able) else {
                break;
            };
            if side.plugged != Some(now) {
                (side.plugged, side.wish) = (Some(now), Wish::ByPlug);
                *changed = true;
            }
        }
        let before = self.out.unheard();
        if let Some(plugged) = self
            .out
            .first_socket()
            .and_then(|(pin, able)| sense(c, pin, able))
        {
            self.out.empty = Some(!plugged);
        }
        self.follow(c, changed) | (self.out.unheard() != before)
    }

    /// Somebody chooses where it plays and what it hears (`None`: as it is). It holds until something is plugged in or
    /// pulled out. `true`: something else is in use now.
    pub fn choose(&mut self, c: &mut impl Codec, out: Option<Wish>, inn: Option<Wish>) -> bool {
        let mut changed = [false; 2];
        let sides = core::iter::once(&mut self.out).chain(&mut self.inn);
        for ((side, wish), changed) in sides.zip([out, inn]).zip(&mut changed) {
            let before = side.used();
            side.wish = wish.unwrap_or(side.wish);
            *changed = side.used() != before;
        }
        self.follow(c, changed)
    }

    fn follow(&mut self, c: &mut impl Codec, [out, inn]: [bool; 2]) -> bool {
        if out {
            self.play(c);
        }
        if inn {
            self.hear(c);
        }
        out || inn
    }

    /// The pins in use play, the others are silent (section 7.3.3.13). A socket gets its amplifier for headphones;
    /// loudspeakers have one of their own.
    fn play(&self, c: &mut impl Codec) {
        let used = self.out.used();
        for (end, on) in self.out.ends().zip([used.first, used.socket]) {
            for way in &end.ways {
                let able = parameter(c, way.pin, 0xc).unwrap_or(0);
                let control = match end.word {
                    _ if !on => 0,
                    "lautsprecher" => 0x40,
                    _ if able & DRIVES_PHONES != 0 => 0xc0,
                    _ => 0x40,
                };
                c.ask(way.pin, 0x7_0700 | control);
            }
        }
    }

    /// The converter hears the pin in use; a microphone gets its voltage.
    fn hear(&self, c: &mut impl Codec) {
        let Some(side) = &self.inn else { return };
        let used = side.used();
        for (end, on) in side.ends().zip([used.first, used.socket]) {
            for way in end.ways.iter().filter(|_| on) {
                let voltage = match end.word {
                    "line-in" => 0,
                    _ => voltage(parameter(c, way.pin, 0xc).unwrap_or(0)),
                };
                c.ask(way.pin, 0x7_0720 | voltage);
                open(c, self.group, way);
            }
        }
    }

    /// What `/proc/ultar/ton` says of the card: where it plays and what it hears now; where there is a socket beside
    /// that, both ends of the side, whether something is plugged in, and which of them is in use. `ausgang-leer=ja`: nobody
    /// hears the card (a monitor may play in its place), `nein`: something is plugged in; not there: it has loudspeakers, or
    /// cannot tell.
    pub fn about(&self) -> String {
        let mut out = String::new();
        for (what, side) in [("ausgang", Some(&self.out)), ("eingang", self.inn.as_ref())] {
            out += &format!("{what}={}\n", side.map_or("", Side::word));
            let Some((side, socket)) = side.and_then(|s| Some((s, s.socket.as_ref()?))) else {
                continue;
            };
            let plugged = match side.plugged {
                Some(true) => "ja",
                Some(false) => "nein",
                None => "unbekannt",
            };
            let used = match side.used() {
                Used { socket: false, .. } => "fest",
                Used { first: false, .. } => "buchse",
                _ => "beide",
            };
            let (first, socket) = (side.first.word, socket.word);
            out += &format!("{what}-fest={first}\n{what}-buchse={socket}\n");
            out += &format!("{what}-steckt={plugged}\n{what}-nutzt={used}\n");
        }
        if let Some(unheard) = self.out.unheard() {
            out += if unheard {
                "ausgang-leer=ja\n"
            } else {
                "ausgang-leer=nein\n"
            };
        }
        out
    }
}

/// The bias voltage for a microphone, of those the pin can give (`able`: its parameter 12): 80 per cent, else 50, else
/// 100, else none (section 7.3.3.13).
fn voltage(able: u32) -> u32 {
    let given = [(12, 4), (9, 1), (13, 5)];
    let first = given.iter().find(|(bit, _)| able >> bit & 1 != 0);
    first.map_or(0, |(_, value)| *value)
}

/// The audio group gets power; its nodes take up to 10 ms to answer after that (section 5.4.5.2).
fn power(c: &mut impl Codec, group: u8) {
    c.ask(group, 0x7_0500);
    c.pause(10);
}

/// The number a codec's own reports carry; there is one kind only.
const REPORT: u32 = 1;

#[cfg(test)]
#[path = "ways_tests.rs"]
mod tests;
