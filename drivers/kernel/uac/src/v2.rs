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
//! Only PCM (format type I, 16-bit subslots, one or two channels) is taken, like 1.0.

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

/// What is known about the 2.0 alternate setting being read.
#[derive(Default)]
struct Reading {
    iface: u8,
    alt: u8,
    streaming: bool,
    terminal: Option<u8>,
    pcm: bool,
    channels: u8,
    bits_ok: bool,
    ep: Option<(u8, u16, u8)>,
}

/// Every usable 2.0 alternate setting of the configuration descriptor `cd`, with its clock.
/// 1.0 interfaces are left to [`crate::desc::alts`].
pub fn streams(cd: &[u8]) -> Vec<Stream> {
    // first pass: the clock entities of every 2.0 audio control interface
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
    // second pass: the streaming interfaces
    let mut out = Vec::new();
    let mut cur = Reading::default();
    let finish = |cur: &mut Reading, out: &mut Vec<Stream>| {
        let usable = cur.streaming && cur.pcm && cur.bits_ok && (1..=2).contains(&cur.channels);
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
                .find_map(|c| clock_of(&entities, *c, terminal));
            if let Some(clock) = clock {
                out.push(Stream {
                    iface: cur.iface,
                    alt: cur.alt,
                    ep,
                    mps,
                    interval,
                    channels: cur.channels,
                    clock,
                });
            }
        }
        *cur = Reading::default();
    };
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
                cur.bits_ok = d[4] == 2 && d[5] == 16;
            }
            _ => {}
        },
        // isochronous data endpoint (not a feedback endpoint)
        DT_ENDPOINT if cur.streaming && d.len() >= 7 && d[3] & 0x33 == 1 && cur.ep.is_none() => {
            cur.ep = Some((d[2], u16::from_le_bytes([d[4], d[5]]), d[6]));
        }
        _ => {}
    });
    finish(&mut cur, &mut out);
    out
}

/// Calls `f` with every descriptor of `cd` (each at least two bytes long; stops at a broken one).
fn walk(cd: &[u8], mut f: impl FnMut(&[u8])) {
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
pub(crate) mod tests {
    use super::*;
    use crate::desc::layout_with;

    fn iface(n: u8, alt: u8, eps: u8, sub: u8) -> Vec<u8> {
        vec![
            9,
            DT_INTERFACE,
            n,
            alt,
            eps,
            CLASS_AUDIO,
            sub,
            PROTOCOL_V2,
            0,
        ]
    }

    fn clock_source(id: u8, controls: u8) -> Vec<u8> {
        vec![
            8,
            DT_CS_INTERFACE,
            AC_CLOCK_SOURCE,
            id,
            0x03,
            controls,
            0,
            0,
        ]
    }

    fn input_terminal(id: u8, clock: u8) -> Vec<u8> {
        let mut d = vec![
            17,
            DT_CS_INTERFACE,
            AC_INPUT_TERMINAL,
            id,
            0x01,
            0x02,
            0,
            clock,
        ];
        d.resize(17, 0);
        d
    }

    fn output_terminal(id: u8, clock: u8) -> Vec<u8> {
        let mut d = vec![
            12,
            DT_CS_INTERFACE,
            AC_OUTPUT_TERMINAL,
            id,
            0x01,
            0x03,
            0,
            9,
            clock,
        ];
        d.resize(12, 0);
        d
    }

    fn general(terminal: u8, formats: u32, channels: u8) -> Vec<u8> {
        let f = formats.to_le_bytes();
        let mut d = vec![
            16,
            DT_CS_INTERFACE,
            AS_GENERAL,
            terminal,
            0,
            1,
            f[0],
            f[1],
            f[2],
            f[3],
            channels,
        ];
        d.resize(16, 0);
        d
    }

    fn format(subslot: u8, bits: u8) -> Vec<u8> {
        vec![6, DT_CS_INTERFACE, AS_FORMAT_TYPE, 1, subslot, bits]
    }

    fn endpoint(addr: u8, attrs: u8, mps: u16, interval: u8) -> Vec<u8> {
        let m = mps.to_le_bytes();
        let mut d = vec![7, DT_ENDPOINT, addr, attrs, m[0], m[1], interval];
        // class-specific endpoint (2.0: no rate bit)
        d.extend_from_slice(&[8, 0x25, 1, 0, 0, 0, 0, 0]);
        d
    }

    fn setting(n: u8, alt: u8, terminal: u8, ep: u8, ch: u8, subslot: u8, bits: u8) -> Vec<u8> {
        let mut d = iface(n, alt, 1, SUB_STREAMING);
        d.extend(general(terminal, FORMAT_PCM_BIT, ch));
        d.extend(format(subslot, bits));
        d.extend(endpoint(ep, 0x05, 196, 1));
        d
    }

    /// A 2.0 headset (as many USB-C headsets and DACs describe themselves): one programmable
    /// clock (id 0x29); playing: USB-streaming input terminal 1 at alt 1 (16 bit) and alt 2
    /// (24 bit); recording: output terminal 6 (to USB) at alt 1, mono 16 bit.
    pub(crate) fn headset2() -> Vec<u8> {
        let mut cd = vec![9, 2, 0, 0, 3, 1, 0, 0x80, 50];
        // interface association, then the control interface with its entities
        cd.extend_from_slice(&[8, 0x0b, 0, 3, CLASS_AUDIO, 0, PROTOCOL_V2, 0]);
        cd.extend(iface(0, 0, 0, SUB_CONTROL));
        cd.extend_from_slice(&[9, DT_CS_INTERFACE, 0x01, 0, 2, 8, 0, 0, 0]);
        cd.extend(clock_source(0x29, 0b0000_0111));
        cd.extend(input_terminal(1, 0x29));
        cd.extend(output_terminal(6, 0x29));
        cd.extend(iface(1, 0, 0, SUB_STREAMING));
        cd.extend(setting(1, 1, 1, 0x01, 2, 2, 16));
        cd.extend(setting(1, 2, 1, 0x01, 2, 3, 24));
        cd.extend(iface(2, 0, 0, SUB_STREAMING));
        cd.extend(setting(2, 1, 6, 0x81, 1, 2, 16));
        cd
    }

    /// RANGE answer: `(min, max, res)` per sub-range.
    pub(crate) fn ranges(list: &[(u32, u32, u32)]) -> Vec<u8> {
        let mut a = (list.len() as u16).to_le_bytes().to_vec();
        for (min, max, res) in list {
            a.extend_from_slice(&min.to_le_bytes());
            a.extend_from_slice(&max.to_le_bytes());
            a.extend_from_slice(&res.to_le_bytes());
        }
        a
    }

    #[test]
    fn a_class_two_headset_is_read_with_its_clock() {
        let s = streams(&headset2());
        // the 24-bit setting is left out like in 1.0
        assert_eq!(s.len(), 2);
        let clock = Clock {
            ac_iface: 0,
            id: 0x29,
            programmable: true,
            selector: None,
        };
        assert_eq!(
            (s[0].iface, s[0].alt, s[0].ep, s[0].channels, s[0].clock),
            (1, 1, 0x01, 2, clock)
        );
        assert_eq!((s[1].iface, s[1].ep, s[1].channels), (2, 0x81, 1));
        // 1.0 does not see it (as before)
        assert!(crate::desc::alts(&headset2()).is_empty());
    }

    #[test]
    fn the_rates_come_from_the_clock_and_the_system_rate_wins() {
        let mut asked = 0;
        let l = layout_with(&headset2(), |c| {
            asked += 1;
            assert_eq!(c.id, 0x29);
            Some(ranges(&[
                (44_100, 44_100, 0),
                (48_000, 48_000, 0),
                (96_000, 96_000, 0),
            ]))
        })
        .unwrap();
        // one clock, asked once
        assert_eq!(asked, 1);
        let (play, record) = (l.play.unwrap(), l.record.unwrap());
        assert_eq!((play.alt.iface, play.alt.alt, play.rate), (1, 1, 48_000));
        assert_eq!(
            (record.alt.iface, record.rate, record.alt.frame()),
            (2, 48_000, 2)
        );
        assert!(play.alt.rate_control);
        assert_eq!(play.alt.clock.map(|c| c.id), Some(0x29));
        assert_eq!(play.alt.rates, vec![44_100, 48_000, 96_000]);
    }

    #[test]
    fn a_card_that_does_not_answer_is_not_bound() {
        // gegenprobe: the same card with an answer is bound
        assert!(layout_with(&headset2(), |_| None).is_none());
        assert!(layout_with(&headset2(), |_| Some(ranges(&[]))).is_none());
        assert!(layout_with(&headset2(), |_| Some(ranges(&[(48_000, 48_000, 0)]))).is_some());
    }

    #[test]
    fn ranges_with_steps_give_the_common_rates_on_them() {
        assert_eq!(
            parse_ranges(&ranges(&[(8_000, 48_000, 8_000)])),
            vec![8_000, 16_000, 32_000, 48_000]
        );
        assert_eq!(
            parse_ranges(&ranges(&[(44_100, 192_000, 0)])),
            vec![44_100, 48_000, 88_200, 96_000, 176_400, 192_000]
        );
        // repeats, a reversed sub-range and zero are dropped
        assert_eq!(
            parse_ranges(&ranges(&[
                (48_000, 48_000, 0),
                (48_000, 48_000, 0),
                (96_000, 8_000, 0),
                (0, 0, 0)
            ])),
            vec![48_000]
        );
        // a cut answer gives what it holds
        let mut cut = ranges(&[(32_000, 32_000, 0), (48_000, 48_000, 0)]);
        cut.truncate(2 + 12 + 6);
        assert_eq!(parse_ranges(&cut), vec![32_000]);
        assert!(parse_ranges(&[1]).is_empty());
    }

    #[test]
    fn requests_name_the_clock_and_the_control_interface() {
        let clock = Clock {
            ac_iface: 3,
            id: 0x10,
            programmable: true,
            selector: Some((0x28, 1)),
        };
        assert_eq!(
            range_request(&clock),
            (0xa1, 0x02, 0x0100, 0x1003, 2 + 12 * 32)
        );
        assert_eq!(set_rate_request(&clock), (0x21, 0x01, 0x0100, 0x1003, 4));
        assert_eq!(
            selector_request(&clock),
            Some(((0x21, 0x01, 0x0100, 0x2803, 1), 1))
        );
        assert_eq!(rate_bytes(48_000), [0x80, 0xbb, 0, 0]);
        let plain = Clock {
            selector: None,
            ..clock
        };
        assert_eq!(selector_request(&plain), None);
    }

    #[test]
    fn selectors_and_multipliers_lead_to_the_source() {
        let mut cd = iface(0, 0, 0, SUB_CONTROL);
        // terminal 1 -> selector 0x28 (pins 0x20, 0x29) -> multiplier 0x20 -> source 0x11 (fixed)
        cd.extend(input_terminal(1, 0x28));
        cd.extend_from_slice(&[
            9,
            DT_CS_INTERFACE,
            AC_CLOCK_SELECTOR,
            0x28,
            2,
            0x20,
            0x29,
            3,
            0,
        ]);
        cd.extend_from_slice(&[7, DT_CS_INTERFACE, AC_CLOCK_MULTIPLIER, 0x20, 0x11, 0, 0]);
        cd.extend(clock_source(0x11, 0b01));
        cd.extend(clock_source(0x29, 0b11));
        cd.extend(iface(1, 0, 0, SUB_STREAMING));
        cd.extend(setting(1, 1, 1, 0x01, 2, 2, 16));
        let s = streams(&cd);
        assert_eq!(
            s[0].clock,
            Clock {
                ac_iface: 0,
                id: 0x11,
                programmable: false,
                selector: Some((0x28, 1))
            }
        );
        // a loop between selectors ends without a clock
        let mut looped = iface(0, 0, 0, SUB_CONTROL);
        looped.extend(input_terminal(1, 0x28));
        looped.extend_from_slice(&[8, DT_CS_INTERFACE, AC_CLOCK_SELECTOR, 0x28, 1, 0x30, 3, 0]);
        looped.extend_from_slice(&[8, DT_CS_INTERFACE, AC_CLOCK_SELECTOR, 0x30, 1, 0x28, 3, 0]);
        looped.extend(iface(1, 0, 0, SUB_STREAMING));
        looped.extend(setting(1, 1, 1, 0x01, 2, 2, 16));
        assert!(streams(&looped).is_empty());
    }

    #[test]
    fn what_is_not_pcm_has_no_terminal_or_is_one_point_zero_is_left_alone() {
        // not PCM (bmFormats without bit 0)
        let mut cd = iface(0, 0, 0, SUB_CONTROL);
        cd.extend(clock_source(0x29, 0b11));
        cd.extend(input_terminal(1, 0x29));
        let mut not_pcm = cd.clone();
        not_pcm.extend(iface(1, 1, 1, SUB_STREAMING));
        not_pcm.extend(general(1, 0b10, 2));
        not_pcm.extend(format(2, 16));
        not_pcm.extend(endpoint(0x01, 0x05, 196, 1));
        assert!(streams(&not_pcm).is_empty());
        // a terminal that does not exist
        let mut no_terminal = cd.clone();
        no_terminal.extend(setting(1, 1, 7, 0x01, 2, 2, 16));
        assert!(streams(&no_terminal).is_empty());
        // six channels
        let mut six = cd.clone();
        six.extend(setting(1, 1, 1, 0x01, 6, 2, 16));
        assert!(streams(&six).is_empty());
        // a 1.0 card is not read here (desc does it), a 2.0 card not there
        assert!(streams(&crate::desc::tests::headset()).is_empty());
    }

    #[test]
    fn broken_descriptors_never_panic() {
        let good = headset2();
        let answer = ranges(&[(48_000, 48_000, 0)]);
        for cut in 0..good.len() {
            let _ = layout_with(&good[..cut], |_| Some(answer.clone()));
        }
        for i in 0..good.len() {
            for v in [0u8, 1, 2, 0x20, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[i] = v;
                let _ = layout_with(&bad, |_| Some(answer.clone()));
            }
        }
        // a huge count of sub-ranges is cut
        let mut many = vec![0xff, 0xff];
        for i in 0..100u32 {
            many.extend_from_slice(&(8_000 + i).to_le_bytes());
            many.extend_from_slice(&(8_000 + i).to_le_bytes());
            many.extend_from_slice(&0u32.to_le_bytes());
        }
        assert!(parse_ranges(&many).len() <= MAX_RATES);
    }
}
