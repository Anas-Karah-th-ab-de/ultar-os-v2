//! Where the ways of a codec are: its pins, its converters, and what connects them, found by asking the nodes.

use super::{
    power, End, Side, Step, Way, Wish, FROM_SOUND, HEARS, LONGEST, PIN, PLAYS, SENSES, TO_SOUND,
};
use crate::digital::{group, parameter, Codec};
use crate::pins;
use alloc::vec;
use alloc::vec::Vec;

/// Most loudspeakers side by side (low and high ones).
const SIDE_BY_SIDE: usize = 3;
/// Most entries of a connection list.
const ENTRIES: usize = 64;
/// Bits of a pin's parameter 12: a plug of the display, HDMI or DisplayPort. Its codec is no built-in card, also where it
/// is the only one ([`crate::digital`]).
const DISPLAY: u32 = 1 << 7 | 1 << 24;

/// The connection list of a node (section 7.3.3.3): `length` is its parameter 0x0e, `entry(i)` the answer to "get
/// connection list entry" at index `i`. Ranges are resolved; at most 64 entries.
pub fn connections(length: u32, mut entry: impl FnMut(u32) -> Option<u32>) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let long = length & 0x80 != 0;
    let n = (length & 0x7f) as usize;
    let (each, bits) = if long { (2, 16) } else { (4, 8) };
    let mut i = 0;
    while i < n && out.len() < ENTRIES {
        let Some(answer) = entry(i as u32) else { break };
        for k in 0..each.min(n - i) {
            let e = answer >> (bits * k) & if long { 0xffff } else { 0xff };
            let range = e >> (bits - 1) != 0;
            let node = (e & if long { 0x7fff } else { 0x7f }) as u8;
            match out.last().copied() {
                Some(last) if range && last < node => out.extend(last + 1..=node),
                _ => out.push(node),
            }
        }
        i += each;
    }
    out.truncate(ENTRIES);
    out
}

/// A pin with what the search needs to know of it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Candidate {
    pub(super) node: u8,
    pub(super) config: u32,
    pub(super) able: u32,
}

impl Candidate {
    /// A part of the computer itself, not a socket.
    pub(super) fn built_in(&self) -> bool {
        self.config >> 31 == 1
    }

    pub(super) fn senses(&self) -> bool {
        // (bit 8 of the configuration: the firmware says that it cannot after all)
        self.able & SENSES != 0 && self.config >> 8 & 1 == 0
    }

    fn device(&self) -> u32 {
        self.config >> 20 & 0xf
    }
}

/// The codec while its ways are looked for.
pub(super) struct Search<'a, C: Codec> {
    c: &'a mut C,
    pub(super) group: u8,
    pins: Vec<Candidate>,
    adcs: Vec<u8>,
}

impl<'a, C: Codec> Search<'a, C> {
    pub(super) fn new(c: &'a mut C) -> Option<Self> {
        let (audio, first, end) = group(c)?;
        power(c, audio);
        let (mut pins, mut adcs) = (Vec::new(), Vec::new());
        for node in (first..end).map(|n| n as u8) {
            match parameter(c, node, 9).map(|v| v >> 20 & 0xf) {
                Some(FROM_SOUND) => adcs.push(node),
                Some(PIN) => {
                    let config = c.ask(node, 0xf_1c00).unwrap_or(0);
                    // (01: nothing is behind it)
                    if config >> 30 != 1 {
                        let able = parameter(c, node, 0xc).unwrap_or(0);
                        if able & DISPLAY == 0 {
                            pins.push(Candidate { node, config, able });
                        }
                    }
                }
                _ => {}
            }
        }
        Some(Self {
            c,
            group: audio,
            pins,
            adcs,
        })
    }

    fn kind(&mut self, node: u8) -> u32 {
        parameter(self.c, node, 9).unwrap_or(0xf << 20)
    }

    fn inputs(&mut self, node: u8) -> Vec<u8> {
        let Some(length) = parameter(self.c, node, 0xe) else {
            return Vec::new();
        };
        connections(length, |i| self.c.ask(node, 0xf_0200 | i))
    }

    /// The way from `node` to one that `ends` it, around `shut`; it may run into `known`, a way that is in use, and goes
    /// on as that one does.
    fn way(
        &mut self,
        node: u8,
        (shut, known): (&[u8], &[Step]),
        ends: &dyn Fn(u8, u32) -> bool,
        steps: &mut Vec<Step>,
    ) -> bool {
        if let Some(at) = known.iter().position(|s| s.node == node) {
            steps.extend(&known[at..]);
            return true;
        }
        if shut.contains(&node) || steps.iter().any(|s| s.node == node) {
            return false;
        }
        let kind = self.kind(node) >> 20 & 0xf;
        steps.push(Step { node, input: 0 });
        if ends(node, kind) {
            return true;
        }
        // through a converter or another pin there is no way
        let through = !matches!(kind, TO_SOUND | FROM_SOUND | PIN) || steps.len() == 1;
        let here = steps.len() - 1;
        if through && steps.len() < LONGEST {
            for (i, next) in self.inputs(node).into_iter().enumerate() {
                steps[here].input = i as u8;
                if self.way(next, (shut, known), ends, steps) {
                    return true;
                }
            }
        }
        steps.truncate(here);
        false
    }

    /// The way of `pin` to a converter: to one of its own, else beside `known`.
    fn way_out(&mut self, pin: u8, known: &[Way]) -> Option<Way> {
        let taken: Vec<u8> = known
            .iter()
            .flat_map(|w| w.steps.iter().map(|s| s.node))
            .collect();
        let to_sound = |_: u8, kind: u32| kind == TO_SOUND;
        let mut steps = Vec::new();
        if self.way(pin, (&taken, &[]), &to_sound, &mut steps) {
            return Some(Way { pin, steps });
        }
        known.iter().find_map(|w| {
            let mut steps = Vec::new();
            let found = self.way(pin, (&[], &w.steps), &to_sound, &mut steps);
            found.then_some(Way { pin, steps })
        })
    }

    /// The end made of the first of `candidates` that have a way (at most `most`).
    fn end_out(&mut self, candidates: &[Candidate], most: usize, known: &[Way]) -> Option<End> {
        let mut ways: Vec<Way> = Vec::new();
        for p in candidates {
            if ways.len() == most {
                break;
            }
            let all = [known, &ways].concat();
            ways.extend(self.way_out(p.node, &all));
        }
        End::new(ways, candidates, pins::out_word)
    }

    pub(super) fn side_out(&mut self) -> Option<Side> {
        let plays = |p: &&Candidate| p.able & PLAYS != 0;
        let of = |s: &Self, device: u32| -> Vec<Candidate> {
            let all = s.pins.iter().filter(plays);
            all.filter(|p| p.device() == device).copied().collect()
        };
        let (line, speakers, phones) = (of(self, 0), of(self, 1), of(self, 2));
        // the socket that silences the rest: the headphones', else a line out beside loudspeakers
        let beside = |rest: &[Candidate], all: &[Candidate]| -> Vec<Candidate> {
            let sockets = all.iter().filter(|p| !p.built_in() && !rest.is_empty());
            sockets.copied().collect()
        };
        if let Some(first) = self.end_out(&speakers, SIDE_BY_SIDE, &[]) {
            let mut sockets = beside(&speakers, &phones);
            sockets.extend(
                beside(&speakers, &line)
                    .into_iter()
                    .filter(Candidate::senses),
            );
            return Some(self.with_socket(first, &sockets));
        }
        let front: Vec<Candidate> = phones.iter().filter(|p| p.senses()).copied().collect();
        if !front.is_empty() {
            if let Some(first) = self.end_out(&line, 1, &[]) {
                return Some(self.with_socket(first, &front));
            }
        }
        let others = self.pins.iter().filter(plays).filter(|p| p.device() > 2);
        let others: Vec<Candidate> = others.copied().collect();
        let first = self.end_out(&[phones, line, others].concat(), 1, &[])?;
        Some(self.with_socket(first, &[]))
    }

    fn with_socket(&mut self, first: End, sockets: &[Candidate]) -> Side {
        let socket = self.end_out(sockets, 1, &first.ways);
        Side {
            first,
            socket,
            plugged: None,
            empty: None,
            wish: Wish::ByPlug,
        }
    }

    /// The way from `adc` to one of `candidates`.
    fn end_in(&mut self, adc: u8, candidates: &[Candidate]) -> Option<End> {
        candidates.iter().find_map(|p| {
            let mut steps = Vec::new();
            let is_it = |node: u8, _: u32| node == p.node;
            let found = self.way(adc, (&[], &[]), &is_it, &mut steps);
            let ways = found.then(|| vec![Way { pin: p.node, steps }])?;
            End::new(ways, candidates, pins::in_word)
        })
    }

    /// The microphone, else line in, else anything that hears; beside a built-in microphone its socket.
    pub(super) fn side_in(&mut self) -> Option<(u8, Side)> {
        let hears: Vec<Candidate> = self
            .pins
            .iter()
            .filter(|p| p.able & HEARS != 0)
            .copied()
            .collect();
        let of = |f: &dyn Fn(&Candidate) -> bool| -> Vec<Candidate> {
            hears.iter().filter(|p| f(p)).copied().collect()
        };
        let own = of(&|p| p.device() == 0xa && p.built_in());
        let sockets = of(&|p| p.device() == 0xa && !p.built_in());
        let kinds = [
            own,
            sockets.clone(),
            of(&|p| p.device() == 8),
            hears.clone(),
        ];
        for (i, kind) in kinds.iter().enumerate() {
            // without its word which one is meant the built-in one stays
            let beside = sockets.iter().filter(|p| i == 0 && p.senses()).copied();
            let beside: Vec<Candidate> = beside.collect();
            let mut found = None;
            for adc in self.adcs.clone() {
                let Some(first) = self.end_in(adc, kind) else {
                    continue;
                };
                // a converter often reaches the built-in microphone alone, another one all of them: the first that
                // reaches the socket as well, else the first
                let socket = self.end_in(adc, &beside);
                let all = socket.is_some() || beside.is_empty();
                if all || found.is_none() {
                    let side = Side {
                        first,
                        socket,
                        plugged: None,
                        empty: None,
                        wish: Wish::ByPlug,
                    };
                    found = Some((adc, side));
                }
                if all {
                    break;
                }
            }
            if found.is_some() {
                return found;
            }
        }
        None
    }
}
