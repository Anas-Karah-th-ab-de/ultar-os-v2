//! The codec behind the HDMI and DisplayPort plugs (HDA specification 1.0a with its HDMI additions, 7.3): pins that
//! are plugs, converters that carry a stream to them.
//!
//! Every answer of the codec is bounded: the range of its nodes, the length of its lists, the size of its buffers. A
//! codec that does not answer ends the search with what was found so far.

use crate::eld::{Eld, Plug, MAX};
use alloc::vec::Vec;

/// A codec as the sound driver talks to it.
pub trait Codec {
    /// Sends `verb` (20 bits) to `node`; its answer, `None`: none came.
    fn ask(&mut self, node: u8, verb: u32) -> Option<u32>;

    /// Lets `ms` milliseconds pass.
    fn pause(&mut self, ms: u32) {
        let _ = ms;
    }
}

/// Most plugs looked at.
const PINS: usize = 16;
/// Vendor of the codecs that hide their plugs until asked ([`wake`]).
const INTEL: u32 = 0x8086;
/// The node of those codecs that takes their own words, and the words.
const INTEL_NODE: u8 = 2;
const INTEL_GET: u32 = 0xf_8100;
const INTEL_SET: u32 = 0x7_8100;
/// Bit 0: every plug and converter is there, not only the first; bit 1: DisplayPort 1.2. (Until
/// 26.12.2026 only bit 1 was set: the G1 showed one plug of nine, and its monitor had no node.)
const INTEL_ALL: u32 = 0b11;

/// Node kinds (parameter 9, bits 20 to 23) and the bit of a digital one.
const CONVERTER: u32 = 0;
const PIN: u32 = 4;
const DIGITAL: u32 = 1 << 9;
const OUT_AMPLIFIER: u32 = 1 << 2;

/// A plug and the converters that reach it: (place in its list, node).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    /// The pin's node.
    pub node: u8,
    /// Which plugs it can be.
    pub hdmi: bool,
    /// See `hdmi`.
    pub display_port: bool,
    /// Its converters.
    pub converters: Vec<(u8, u8)>,
}

/// What is at a plug.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sense {
    /// A monitor.
    pub present: bool,
    /// Its ELD can be read.
    pub eld: bool,
}

pub(crate) fn parameter(c: &mut impl Codec, node: u8, id: u32) -> Option<u32> {
    c.ask(node, 0xf_0000 | id)
}

/// Whose codec this is, vendor in the upper half.
pub fn vendor(c: &mut impl Codec) -> Option<u32> {
    parameter(c, 0, 0)
}

/// The audio group and its nodes (first, one after the last).
pub(crate) fn group(c: &mut impl Codec) -> Option<(u8, u16, u16)> {
    let range = |v: u32| ((v >> 16 & 0xff) as u16, (v & 0xff) as u16);
    let (first, n) = range(parameter(c, 0, 4)?);
    let audio = (first..(first + n).min(256))
        .find(|g| parameter(c, *g as u8, 5).is_some_and(|t| t & 0xff == 1))?;
    let (first, n) = range(parameter(c, audio as u8, 4)?);
    Some((audio as u8, first, (first + n).min(256)))
}

/// Intel's display codecs name only the plugs the firmware thought of; asked for all, they name all.
pub fn wake(c: &mut impl Codec) {
    if vendor(c).is_none_or(|v| v >> 16 != INTEL) {
        return;
    }
    if let Some(now) = c
        .ask(INTEL_NODE, INTEL_GET)
        .filter(|v| v & INTEL_ALL != INTEL_ALL)
    {
        c.ask(INTEL_NODE, INTEL_SET | (now | INTEL_ALL) & 0xff);
    }
}

/// The plugs of a codec; none: it is no display's codec.
pub fn pins(c: &mut impl Codec) -> Vec<Pin> {
    let mut found = Vec::new();
    let Some((audio, first, end)) = group(c) else {
        return found;
    };
    c.ask(audio, 0x7_0500);
    for node in (first..end).map(|n| n as u8) {
        let kind = parameter(c, node, 9).unwrap_or(0);
        if kind >> 20 & 0xf != PIN || kind & DIGITAL == 0 {
            continue;
        }
        let able = parameter(c, node, 0xc).unwrap_or(0);
        let (hdmi, display_port) = (able & 1 << 7 != 0, able & 1 << 24 != 0);
        if !(hdmi || display_port) {
            continue;
        }
        let converters = converters(c, node);
        if !converters.is_empty() {
            found.push(Pin {
                node,
                hdmi,
                display_port,
                converters,
            });
        }
        if found.len() == PINS {
            break;
        }
    }
    found
}

/// The digital converters in a pin's list (short form: four one-byte entries for each answer).
fn converters(c: &mut impl Codec, pin: u8) -> Vec<(u8, u8)> {
    let mut found = Vec::new();
    let length = parameter(c, pin, 0xe).unwrap_or(0);
    // (the long form is for nodes above 127; no display codec has them)
    let n = if length & 0x80 != 0 {
        0
    } else {
        (length & 0x7f).min(32)
    };
    for at in 0..n {
        let Some(four) = c.ask(pin, 0xf_0200 | at & !3) else {
            break;
        };
        let node = (four >> (at % 4 * 8) & 0x7f) as u8;
        let kind = parameter(c, node, 9).unwrap_or(u32::MAX);
        if node != 0 && kind >> 20 & 0xf == CONVERTER && kind & DIGITAL != 0 {
            found.push((at as u8, node));
        }
    }
    found
}

/// The node Intel's display codecs (since Tiger Lake) give to the output with port number `port` (A 0, B 1, …,
/// first Type-C port 3).
pub fn intel_pin(port: u8) -> Option<u8> {
    [4, 6, 8, 0xa, 0xb, 0xc, 0xd, 0xe, 0xf]
        .get(usize::from(port))
        .copied()
}

/// Whether a monitor is at the plug, as the codec sees it.
pub fn sense(c: &mut impl Codec, pin: u8) -> Sense {
    let v = c.ask(pin, 0xf_0900).unwrap_or(0);
    Sense {
        present: v & 1 << 31 != 0,
        eld: v & 1 << 30 != 0,
    }
}

/// The ELD of the monitor at the plug from the codec's buffer (a graphics driver of another maker filled it).
pub fn eld(c: &mut impl Codec, pin: u8) -> Option<Eld> {
    let size = (c.ask(pin, 0xf_2e08)? & 0xff) as usize;
    let mut b = Vec::new();
    for at in 0..size.min(MAX) {
        let v = c.ask(pin, 0xf_2f00 | at as u32)?;
        if v & 1 << 31 == 0 {
            return None;
        }
        b.push(v as u8);
    }
    Eld::read(&b)
}

/// The frame that tells the monitor what the sound is (CTA-861 audio infoframe): two channels, front left and right.
/// Everything else says "see the stream".
fn frame(plug: Plug) -> Vec<u8> {
    match plug {
        Plug::Hdmi => {
            let mut f = alloc::vec![0x84, 1, 10, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            f[3] = 0u8.wrapping_sub(f.iter().fold(0, |a: u8, b| a.wrapping_add(*b)));
            f
        }
        // the header of the DisplayPort packet, no checksum of its own
        Plug::DisplayPort => alloc::vec![0x84, 0x1b, 0x11 << 2, 1, 0, 0, 0, 0],
    }
}

/// The way of one stream to a plug.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Way {
    /// The plug's pin.
    pub pin: u8,
    /// The converter.
    pub converter: u8,
    /// Its place in the pin's list.
    place: u8,
}

/// Leads stream `tag` of `format` (stream format word of a controller) to the monitor at `pin`. Two channels.
/// `None`: the codec stopped answering.
pub fn play(c: &mut impl Codec, pin: &Pin, plug: Plug, tag: u8, format: u16) -> Option<Way> {
    let (place, converter) = *pin.converters.first()?;
    let way = Way {
        pin: pin.node,
        converter,
        place,
    };
    // both nodes awake
    c.ask(way.pin, 0x7_0500)?;
    c.ask(converter, 0x7_0500)?;
    if pin.converters.len() > 1 {
        c.ask(way.pin, 0x7_0100 | u32::from(place))?;
    }
    c.ask(converter, 0x2_0000 | u32::from(format))?;
    c.ask(converter, 0x7_2d00 | 1)?; // two channels
    c.ask(converter, 0x7_0600 | u32::from(tag) << 4)?;
    c.ask(converter, 0x7_0d00 | 1)?; // digital, plain samples
                                     // channel 0 and 1 in their places, the other places empty
    for slot in 0..8u32 {
        let channel = if slot < 2 { slot } else { 0xf };
        c.ask(way.pin, 0x7_3400 | channel << 4 | slot)?;
    }
    c.ask(way.pin, 0x7_3200)?;
    c.ask(way.pin, 0x7_3000)?;
    for b in frame(plug) {
        c.ask(way.pin, 0x7_3100 | u32::from(b))?;
    }
    c.ask(way.pin, 0x7_3200 | 0xc0)?; // sent with every picture
    if parameter(c, way.pin, 9)? & OUT_AMPLIFIER != 0 {
        c.ask(way.pin, 0x3_b000)?;
    }
    c.ask(way.pin, 0x7_0700 | 0x40)?;
    Some(way)
}

/// Lets go of a way: the monitor hears nothing, the converter carries no stream.
pub fn stop(c: &mut impl Codec, way: &Way) {
    c.ask(way.pin, 0x7_3200);
    c.ask(way.pin, 0x7_0700);
    c.ask(way.converter, 0x7_0600);
}

#[cfg(test)]
#[path = "digital_tests.rs"]
mod tests;
