//! The codec's way out (pin ← … ← DAC) and in (ADC ← … ← pin), found by asking its nodes
//! (section 7.3): the same choice the kernel driver `gen-hda` makes – speaker before headphones
//! before line out; microphone before line in. Every answer of the codec is bounded here: depth
//! of the search, length of a connection list, the node range of a function group.

use crate::hda::{Controller, TAG_IN, TAG_OUT};
use std::io;
use ultar_hda::pins;
use ultar_tontreiber::{connections, output_rank, FORMAT};

/// Node types (parameter 0x09, bits 20..24).
const OUTPUT: u32 = 0;
const INPUT: u32 = 1;
const MIXER: u32 = 2;
const PIN: u32 = 4;
/// Deepest way searched.
const DEPTH: u8 = 5;

/// The ways the codec plays and records through.
pub struct Ways {
    pub pin: u8,
    pub dac: u8,
    pub adc: Option<u8>,
    pub way_in: Option<u8>,
    /// Vendor and device id of the codec.
    pub id: u32,
    /// What is behind the two pins, as the kernel's report on the sound nodes says it.
    pub about: String,
}

impl Controller<'_> {
    fn param(&mut self, nid: u8, id: u8) -> io::Result<u32> {
        self.cmd(nid, 0xF_0000 | id as u32)
    }

    fn kind(&mut self, nid: u8) -> u32 {
        (self.param(nid, 0x09).unwrap_or(0xf0_0000) >> 20) & 0xf
    }

    fn links(&mut self, nid: u8) -> Vec<u8> {
        let Ok(len) = self.param(nid, 0x0e) else {
            return Vec::new();
        };
        connections(len, |i| self.cmd(nid, 0xF_0200 | i).ok())
    }

    /// The audio function group of the codec and its node range.
    fn audio_group(&mut self) -> io::Result<(u8, u8, u8)> {
        let groups = self.param(0, 0x04)?;
        let first = (groups >> 16) as u8;
        for fg in first..first.saturating_add(groups as u8) {
            if self.param(fg, 0x05)? & 0xff == 1 {
                let _ = self.cmd(fg, 0x7_0500);
                std::thread::sleep(std::time::Duration::from_millis(10));
                let nodes = self.param(fg, 0x04)?;
                return Ok((fg, (nodes >> 16) as u8, nodes as u8));
            }
        }
        Err(io::Error::other("kein audio-funktionsblock"))
    }

    /// Depth search from `nid` towards a node of type `want`, choosing the inputs on the way.
    fn search(
        &mut self,
        nid: u8,
        depth: u8,
        want: &dyn Fn(&mut Self, u8, u32) -> bool,
        way: &mut Vec<u8>,
    ) -> bool {
        let kind = self.kind(nid);
        way.push(nid);
        if want(self, nid, kind) {
            return true;
        }
        let through = kind != OUTPUT && kind != INPUT && kind != PIN || way.len() == 1;
        if depth > 0 && through {
            let c = self.links(nid);
            for (i, &n) in c.iter().enumerate() {
                if way.contains(&n) {
                    continue;
                }
                if self.search(n, depth - 1, want, way) {
                    if c.len() > 1 && kind != MIXER {
                        let _ = self.cmd(nid, 0x7_0100 | i as u32);
                    }
                    return true;
                }
            }
        }
        way.pop();
        false
    }

    /// Power on, amplifiers at 0 dB and not muted.
    fn loud(&mut self, nid: u8, fg: u8) {
        let _ = self.cmd(nid, 0x7_0500);
        let caps = self.param(nid, 0x09).unwrap_or(0);
        let kind = (caps >> 20) & 0xf;
        let own = caps & (1 << 3) != 0;
        if caps & (1 << 2) != 0 {
            let a = self.param(if own { nid } else { fg }, 0x12).unwrap_or(0);
            let _ = self.cmd(nid, 0x3_0000 | 0xb000 | (a & 0x7f));
        }
        if caps & (1 << 1) != 0 && matches!(kind, MIXER | 3 | INPUT) {
            let a = self.param(if own { nid } else { fg }, 0x0d).unwrap_or(0);
            let n = self.links(nid).len().clamp(1, 16) as u32;
            for i in 0..n {
                let _ = self.cmd(nid, 0x3_0000 | 0x7000 | i << 8 | (a & 0x7f));
            }
        }
    }

    /// Output pins of the group in the order they are tried.
    fn output_pins(&mut self, first: u8, n: u8) -> Vec<u8> {
        let mut pins: Vec<(u8, u8)> = Vec::new();
        for nid in first..first.saturating_add(n) {
            if self.kind(nid) != PIN || self.param(nid, 0x0c).unwrap_or(0) & (1 << 4) == 0 {
                continue;
            }
            if let Some(rank) = output_rank(self.cmd(nid, 0xF_1C00).unwrap_or(0)) {
                pins.push((rank, nid));
            }
        }
        pins.sort();
        pins.into_iter().map(|(_, p)| p).collect()
    }

    /// Finds and switches on the way out: (pin, DAC).
    fn way_out(&mut self, fg: u8, first: u8, n: u8) -> Option<(u8, u8)> {
        for pin in self.output_pins(first, n) {
            let mut way = Vec::new();
            if !self.search(pin, DEPTH, &|_, _, kind| kind == OUTPUT, &mut way) {
                continue;
            }
            let dac = *way.last()?;
            for &node in &way {
                self.loud(node, fg);
            }
            // pin: output on (with the headphone amplifier), external amplifier where there is one
            let _ = self.cmd(pin, 0x7_0700 | 0xc0);
            if self.param(pin, 0x0c).unwrap_or(0) & (1 << 16) != 0 {
                let _ = self.cmd(pin, 0x7_0c00 | 0x02);
            }
            let _ = self.cmd(dac, 0x2_0000 | FORMAT as u32);
            let _ = self.cmd(dac, 0x7_0600 | (TAG_OUT as u32) << 4);
            return Some((pin, dac));
        }
        None
    }

    /// Finds and switches on the way in: (ADC, pin) – microphone, then line in, then any.
    fn way_in(&mut self, fg: u8, first: u8, n: u8) -> Option<(u8, u8)> {
        let adcs: Vec<u8> = (first..first.saturating_add(n))
            .filter(|&x| self.kind(x) == INPUT)
            .collect();
        for want in [0xa, 0x8, 0xff] {
            let is_pin = move |c: &mut Self, nid: u8, kind: u32| {
                if kind != PIN || c.param(nid, 0x0c).unwrap_or(0) & (1 << 5) == 0 {
                    return false;
                }
                let cfg = c.cmd(nid, 0xF_1C00).unwrap_or(0);
                cfg >> 30 != 1 && (want == 0xff || (cfg >> 20) & 0xf == want)
            };
            for &adc in &adcs {
                let mut way = Vec::new();
                if self.search(adc, DEPTH, &is_pin, &mut way) {
                    let pin = *way.last()?;
                    for &node in &way {
                        self.loud(node, fg);
                    }
                    let vref = if want == 0xa { 0x04 } else { 0 };
                    let _ = self.cmd(pin, 0x7_0700 | 0x20 | vref);
                    let _ = self.cmd(adc, 0x2_0000 | FORMAT as u32);
                    let _ = self.cmd(adc, 0x7_0600 | (TAG_IN as u32) << 4);
                    return Some((adc, pin));
                }
            }
        }
        None
    }

    /// The first codec with a way out; its way in where the controller has an input stream.
    pub fn ways(&mut self) -> io::Result<Ways> {
        let mut why = io::Error::other("kein codec mit ausgabeweg");
        let codecs = self.codecs;
        for c in (0..15u8).filter(|c| codecs & 1 << c != 0) {
            self.codec = c;
            let (fg, first, n) = match self.audio_group() {
                Ok(g) => g,
                Err(e) => {
                    why = e;
                    continue;
                }
            };
            let id = self.param(0, 0x00).unwrap_or(0);
            let Some((pin, dac)) = self.way_out(fg, first, n) else {
                continue;
            };
            let inn = if self.inn.is_some() {
                self.way_in(fg, first, n)
            } else {
                None
            };
            let mut config = |pin: u8| self.cmd(pin, 0xF_1C00).unwrap_or(u32::MAX);
            let plays = pins::out_word(config(pin));
            let hears = inn.map_or("", |(_, pin)| pins::in_word(config(pin)));
            return Ok(Ways {
                pin,
                dac,
                adc: inn.map(|x| x.0),
                way_in: inn.map(|x| x.1),
                id,
                about: format!("ausgang={plays}\neingang={hears}\n"),
            });
        }
        Err(why)
    }
}
