//! USB Audio Class 2.0 (USB-IF, "Universal Serial Bus Device Class Definition for Audio Devices"
//! 2.0, public): the streaming interfaces of protocol 0x20, the clock that drives each of them and
//! the requests that read and set its rate.
//!
//! Unlike 1.0, a 2.0 card does not list its rates in the descriptors: every streaming interface
//! names a terminal (`bTerminalLink`), the terminal names a clock entity (`bCSourceID`), and the
//! rates of that clock come from a class request (RANGE of the sampling frequency control,
//! §5.2.1 and §5.2.3.3). So reading a card takes two steps:
//!
//! 1. [`streams`] reads the descriptors: per alternate setting the endpoint, channels, the bit
//!    resolution and the clock source it runs on (a selector is followed through its first input
//!    pin, a multiplier through its source);
//! 2. the caller asks each clock for its ranges ([`range_request`]) and [`with_rates`] turns the
//!    answer ([`parse_ranges`]) into the rates of an [`Alt`] – the same type 1.0 uses, so the
//!    choice of format and the driver after it stay the same.
//!
//! Only PCM (format type I, one or two channels) is taken, like 1.0, in subslots of 2 bytes (16
//! bit), 3 bytes (24 bit) or 4 bytes (24 or 32 bit). An asynchronous output names its feedback
//! endpoint, which tells how fast the card wants the frames (`pace::feedback_rate`).

use crate::desc::{Alt, CLASS_AUDIO, SUB_STREAMING};
use alloc::vec::Vec;

/// Protocol of Audio Class 2.0 interfaces ("IP_VERSION_02_00").
pub const PROTOCOL_V2: u8 = 0x20;
/// Subclass "audio control".
const SUB_CONTROL: u8 = 1;
const DT_INTERFACE: u8 = 4;
const DT_ENDPOINT: u8 = 5;
const DT_CS_INTERFACE: u8 = 0x24;
// audio control interface descriptor subtypes (A.9)
const AC_INPUT_TERMINAL: u8 = 0x02;
const AC_OUTPUT_TERMINAL: u8 = 0x03;
const AC_CLOCK_SOURCE: u8 = 0x0a;
const AC_CLOCK_SELECTOR: u8 = 0x0b;
const AC_CLOCK_MULTIPLIER: u8 = 0x0c;
// audio streaming interface descriptor subtypes (A.10)
const AS_GENERAL: u8 = 0x01;
const AS_FORMAT_TYPE: u8 = 0x02;
/// `bmFormats` bit of PCM for format type I (Formats 2.0 A.2.1).
const FORMAT_PCM_BIT: u32 = 1;
/// Class requests (A.14).
const REQ_CUR: u8 = 0x01;
const REQ_RANGE: u8 = 0x02;
/// Clock source control selector "sampling frequency" (A.17.1).
const CS_SAM_FREQ: u16 = 0x01;
/// Clock selector control selector "clock selector" (A.17.2).
const CX_CLOCK_SELECTOR: u16 = 0x01;
/// Most entities, alternate settings and sub-ranges looked at.
const MAX_ENTITIES: usize = 64;
const MAX_ALTS: usize = 32;
const MAX_SUBRANGES: usize = 32;
/// Most rates kept per alternate setting (like 1.0).
const MAX_RATES: usize = 16;
/// Most hops from a terminal to its clock source (a hostile descriptor may loop).
const MAX_HOPS: usize = 8;

/// The rates a continuous range or a range with a step is turned into: the ones programs ask for.
pub const COMMON_RATES: [u32; 11] = [
    8_000, 11_025, 16_000, 22_050, 32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000,
];

/// The clock an alternate setting runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    /// Interface number of the audio control interface (the requests go to it).
    pub ac_iface: u8,
    /// `bClockID` of the clock source.
    pub id: u8,
    /// The host may set the rate (`bmControls` of the sampling frequency control is 0b11).
    pub programmable: bool,
    /// A clock selector on the way and the pin that leads to the source: it is set to that pin
    /// before the rate (a selector may sit on another pin after power-up).
    pub selector: Option<(u8, u8)>,
}

/// An alternate setting of a 2.0 streaming interface before its clock was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    /// Interface number.
    pub iface: u8,
    /// Alternate setting.
    pub alt: u8,
    /// Endpoint address (bit 7: towards the host = recording).
    pub ep: u8,
    /// `wMaxPacketSize` (with the high-speed multiplier bits).
    pub mps: u16,
    /// `bInterval` of the endpoint.
    pub interval: u8,
    /// Channels (1 or 2).
    pub channels: u8,
    /// The clock it runs on.
    pub clock: Clock,
    /// Bytes of a sample (2, 3 or 4).
    pub subslot: u8,
    /// The feedback endpoint of an asynchronous output (address, packet size, interval).
    pub feedback: Option<(u8, u16, u8)>,
}

/// One entity of the audio control interface that leads to a clock.
#[derive(Clone, Copy, Debug)]
enum Entity {
    /// A terminal and the clock entity it names.
    Terminal { id: u8, clock: u8 },
    /// A clock source and whether its rate can be set.
    Source { id: u8, programmable: bool },
    /// A clock selector and the entity behind its first pin.
    Selector { id: u8, first: u8 },
    /// A clock multiplier and its source.
    Multiplier { id: u8, source: u8 },
}

impl Entity {
    fn id(&self) -> u8 {
        match *self {
            Entity::Terminal { id, .. }
            | Entity::Source { id, .. }
            | Entity::Selector { id, .. }
            | Entity::Multiplier { id, .. } => id,
        }
    }

    fn read(d: &[u8]) -> Option<Entity> {
        match *d.get(2)? {
            AC_INPUT_TERMINAL if d.len() >= 17 => Some(Entity::Terminal {
                id: d[3],
                clock: d[7],
            }),
            AC_OUTPUT_TERMINAL if d.len() >= 12 => Some(Entity::Terminal {
                id: d[3],
                clock: d[8],
            }),
            AC_CLOCK_SOURCE if d.len() >= 8 => Some(Entity::Source {
                id: d[3],
                programmable: d[5] & 0b11 == 0b11,
            }),
            AC_CLOCK_SELECTOR if d.len() >= 7 && d[4] >= 1 && d.len() >= 7 + usize::from(d[4]) => {
                Some(Entity::Selector {
                    id: d[3],
                    first: d[5],
                })
            }
            AC_CLOCK_MULTIPLIER if d.len() >= 7 => Some(Entity::Multiplier {
                id: d[3],
                source: d[4],
            }),
            _ => None,
        }
    }
}

/// The clock source a terminal runs on, followed through selectors and multipliers.
fn clock_of(entities: &[(u8, Entity)], ac_iface: u8, terminal: u8) -> Option<Clock> {
    let find = |id: u8| {
        entities
            .iter()
            .filter(|(iface, _)| *iface == ac_iface)
            .map(|(_, e)| *e)
            .find(|e| e.id() == id)
    };
    let mut at = match find(terminal)? {
        Entity::Terminal { clock, .. } => clock,
        _ => return None,
    };
    let mut selector = None;
    for _ in 0..MAX_HOPS {
        match find(at)? {
            Entity::Source { id, programmable } => {
                return Some(Clock {
                    ac_iface,
                    id,
                    programmable,
                    selector,
                })
            }
            Entity::Selector { id, first } => {
                // the first selector on the way is set; one behind another keeps its pin
                selector.get_or_insert((id, 1));
                at = first;
            }
            Entity::Multiplier { source, .. } => at = source,
            Entity::Terminal { .. } => return None,
        }
    }
    None
}

/// The 2.0 audio control interfaces of `cd` and the clock entities of each (first pass).
fn control_entities(cd: &[u8]) -> (Vec<u8>, Vec<(u8, Entity)>) {
    let mut entities: Vec<(u8, Entity)> = Vec::new();
    let mut controls: Vec<u8> = Vec::new();
    let mut ac: Option<u8> = None;
    walk(cd, |d| match d[1] {
        DT_INTERFACE if d.len() >= 9 => {
            let is_ac = d[5] == CLASS_AUDIO && d[6] == SUB_CONTROL && d[7] == PROTOCOL_V2;
            ac = is_ac.then_some(d[2]);
            if is_ac && !controls.contains(&d[2]) && controls.len() < MAX_ENTITIES {
                controls.push(d[2]);
            }
        }
        DT_CS_INTERFACE => {
            if let (Some(iface), Some(e), true) =
                (ac, Entity::read(d), entities.len() < MAX_ENTITIES)
            {
                entities.push((iface, e));
            }
        }
        _ => {}
    });
    (controls, entities)
}

/// What is known about the 2.0 alternate setting being read.
#[derive(Default)]
struct Reading {
    iface: u8,
    alt: u8,
    streaming: bool,
    terminal: Option<u8>,
    pcm: bool,
    channels: u8,
    subslot: u8,
    ep: Option<(u8, u16, u8)>,
    feedback: Option<(u8, u16, u8)>,
}

/// Subslot and bit resolution of PCM that is taken: 16 in 2 bytes, 24 in 3 or 4, 32 in 4.
fn subslot_ok(subslot: u8, bits: u8) -> bool {
    matches!((subslot, bits), (2, 16) | (3, 24) | (4, 24) | (4, 32))
}

/// Every usable 2.0 alternate setting of the configuration descriptor `cd`, with its clock.
/// 1.0 interfaces are left to [`crate::desc::alts`].
pub fn streams(cd: &[u8]) -> Vec<Stream> {
    let (controls, entities) = control_entities(cd);
    // second pass: the streaming interfaces
    let mut out = Vec::new();
    let mut cur = Reading::default();
    let finish = |cur: &mut Reading, out: &mut Vec<Stream>| finish(cur, out, &controls, &entities);
    walk(cd, |d| match d[1] {
        DT_INTERFACE if d.len() >= 9 => {
            finish(&mut cur, &mut out);
            cur.iface = d[2];
            cur.alt = d[3];
            cur.streaming = d[5] == CLASS_AUDIO && d[6] == SUB_STREAMING && d[7] == PROTOCOL_V2;
        }
        DT_CS_INTERFACE if cur.streaming && d.len() >= 3 => match d[2] {
            // bTerminalLink, bmControls, bFormatType, bmFormats, bNrChannels, ...
            AS_GENERAL if d.len() >= 16 => {
                cur.terminal = Some(d[3]);
                let formats = u32::from_le_bytes([d[6], d[7], d[8], d[9]]);
                cur.pcm = d[5] == 1 && formats & FORMAT_PCM_BIT != 0;
                cur.channels = d[10];
            }
            // bFormatType 1, bSubslotSize, bBitResolution
            AS_FORMAT_TYPE if d.len() >= 6 && d[3] == 1 => {
                cur.subslot = if subslot_ok(d[4], d[5]) { d[4] } else { 0 };
            }
            _ => {}
        },
        // isochronous data endpoint (not a feedback endpoint)
        DT_ENDPOINT if cur.streaming && d.len() >= 7 && d[3] & 0x33 == 1 && cur.ep.is_none() => {
            cur.ep = Some((d[2], u16::from_le_bytes([d[4], d[5]]), d[6]));
        }
        // isochronous feedback endpoint (usage bits 5:4 = 01), towards the host
        DT_ENDPOINT if cur.streaming && d.len() >= 7 && d[3] & 0x33 == 0x11 && d[2] & 0x80 != 0 => {
            cur.feedback = cur
                .feedback
                .or(Some((d[2], u16::from_le_bytes([d[4], d[5]]), d[6])));
        }
        _ => {}
    });
    finish(&mut cur, &mut out);
    out
}

/// Ends the alternate setting being read: kept if it is usable PCM with an endpoint and a clock.
fn finish(cur: &mut Reading, out: &mut Vec<Stream>, controls: &[u8], entities: &[(u8, Entity)]) {
    let usable = cur.streaming && cur.pcm && cur.subslot != 0 && (1..=2).contains(&cur.channels);
    if let (true, Some((ep, mps, interval)), Some(terminal), true) =
        (usable, cur.ep, cur.terminal, out.len() < MAX_ALTS)
    {
        // the control interface of a streaming interface is the one of its function:
        // the last 2.0 control interface before it (one function per card in practice)
        let clock = controls
            .iter()
            .rev()
            .filter(|c| **c < cur.iface)
            .chain(controls.iter())
            .find_map(|c| clock_of(entities, *c, terminal));
        if let Some(clock) = clock {
            out.push(Stream {
                iface: cur.iface,
                alt: cur.alt,
                ep,
                mps,
                interval,
                channels: cur.channels,
                clock,
                subslot: cur.subslot,
                // only an output follows a feedback endpoint
                feedback: cur.feedback.filter(|_| ep & 0x80 == 0),
            });
        }
    }
    *cur = Reading::default();
}

/// Calls `f` with every descriptor of `cd` (each at least two bytes long; stops at a broken one).
pub(crate) fn walk(cd: &[u8], mut f: impl FnMut(&[u8])) {
    let mut at = 0;
    while at + 2 <= cd.len() {
        let len = usize::from(cd[at]);
        if len < 2 || at + len > cd.len() {
            break;
        }
        f(&cd[at..at + len]);
        at += len;
    }
}

/// A class request to the audio control interface: `(bmRequestType, bRequest, wValue, wIndex,
/// wLength)` as the setup packet carries them.
pub type Request = (u8, u8, u16, u16, u16);

/// RANGE of the sampling frequency control of `clock` (answer: [`parse_ranges`]). Asks for room
/// for [`MAX_SUBRANGES`] sub-ranges; a card with fewer sends fewer bytes.
pub fn range_request(clock: &Clock) -> Request {
    let len = 2 + 12 * MAX_SUBRANGES as u16;
    (
        0xa1,
        REQ_RANGE,
        CS_SAM_FREQ << 8,
        u16::from(clock.id) << 8 | u16::from(clock.ac_iface),
        len,
    )
}

/// CUR of the sampling frequency control of `clock` (data: [`rate_bytes`]).
pub fn set_rate_request(clock: &Clock) -> Request {
    (
        0x21,
        REQ_CUR,
        CS_SAM_FREQ << 8,
        u16::from(clock.id) << 8 | u16::from(clock.ac_iface),
        4,
    )
}

/// CUR of the clock selector on the way (data: one byte, the pin), if there is one.
pub fn selector_request(clock: &Clock) -> Option<(Request, u8)> {
    let (id, pin) = clock.selector?;
    Some((
        (
            0x21,
            REQ_CUR,
            CX_CLOCK_SELECTOR << 8,
            u16::from(id) << 8 | u16::from(clock.ac_iface),
            1,
        ),
        pin,
    ))
}

/// The four bytes of a rate (layout 3 parameter block, §5.2.3.3).
pub fn rate_bytes(rate: u32) -> [u8; 4] {
    rate.to_le_bytes()
}

/// The rates of a RANGE answer (`wNumSubRanges`, then `dMIN`, `dMAX`, `dRES` per sub-range): a
/// sub-range of one rate is that rate; a wider one gives the [`COMMON_RATES`] inside it that lie
/// on its steps. Sorted, without repeats, at most [`MAX_RATES`]. A cut answer gives what it holds.
pub fn parse_ranges(answer: &[u8]) -> Vec<u32> {
    let Some(head) = answer.get(..2) else {
        return Vec::new();
    };
    let count = usize::from(u16::from_le_bytes([head[0], head[1]])).min(MAX_SUBRANGES);
    let word = |at: usize| {
        answer
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let mut rates: Vec<u32> = Vec::new();
    for i in 0..count {
        let at = 2 + i * 12;
        let (Some(min), Some(max), Some(res)) = (word(at), word(at + 4), word(at + 8)) else {
            break;
        };
        if min == 0 || min > max {
            continue;
        }
        if min == max {
            rates.push(min);
            continue;
        }
        rates.extend(
            COMMON_RATES
                .iter()
                .copied()
                .filter(|r| (min..=max).contains(r) && (res == 0 || (r - min) % res == 0)),
        );
    }
    rates.sort_unstable();
    rates.dedup();
    rates.truncate(MAX_RATES);
    rates
}

/// The alternate setting of `stream` with the rates its clock answered; `None`: no rate.
pub fn with_rates(stream: &Stream, rates: Vec<u32>) -> Option<Alt> {
    if rates.is_empty() {
        return None;
    }
    Some(Alt {
        iface: stream.iface,
        alt: stream.alt,
        ep: stream.ep,
        mps: stream.mps,
        interval: stream.interval,
        channels: stream.channels,
        rates,
        continuous: false,
        rate_control: stream.clock.programmable,
        clock: Some(stream.clock),
        subslot: stream.subslot,
        feedback: stream.feedback,
    })
}

/// Every usable alternate setting of `cd`, both versions: the 2.0 ones with the rates `ask`
/// returns for their clock (the raw RANGE answer; `None`: the card did not answer). Each clock is
/// asked once.
pub fn alts_with(cd: &[u8], mut ask: impl FnMut(&Clock) -> Option<Vec<u8>>) -> Vec<Alt> {
    let mut out = crate::desc::alts(cd);
    let mut asked: Vec<(Clock, Vec<u32>)> = Vec::new();
    for s in streams(cd) {
        let rates = match asked.iter().find(|(c, _)| *c == s.clock) {
            Some((_, r)) => r.clone(),
            None => {
                let r = ask(&s.clock).map(|a| parse_ranges(&a)).unwrap_or_default();
                asked.push((s.clock, r.clone()));
                r
            }
        };
        if let Some(alt) = with_rates(&s, rates) {
            if out.len() < MAX_ALTS * 2 {
                out.push(alt);
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "v2_tests.rs"]
pub(crate) mod tests;
