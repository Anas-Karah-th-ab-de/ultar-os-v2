//! The ways through codecs made of memory: graphs written here after the HDA specification, in the arrangements that are
//! usual – one converter for both outputs, one for each, mixers between them and the pins, a microphone that wants a
//! bias voltage, loudspeakers with an amplifier of their own (EAPD), and one way each as in QEMU's codec. No notebook
//! has been here yet: what a real one does is still to be seen.

use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default)]
struct Node {
    able: u32,
    list: Vec<u8>,
    pin: u32,
    config: u32,
}

/// A codec: what it is made of, what is plugged in, and what it was told.
#[derive(Clone, Default)]
struct Memory {
    nodes: BTreeMap<u8, Node>,
    plugged: BTreeSet<u8>,
    /// (node, verb) → payload; the amplifiers: (node, output, input) → word.
    told: BTreeMap<(u8, u32), u32>,
    amplifiers: BTreeMap<(u8, bool, u32), u32>,
    asked: usize,
    patience: Option<usize>,
    /// Every answer is noise from here on.
    noise: Option<u32>,
}

const FIRST: u8 = 2;

impl Memory {
    /// `rows`: node, parameter 9, list, parameter 12, configuration.
    fn of(rows: &[(u8, u32, &[u8], u32, u32)]) -> Self {
        let node = |&(n, able, list, pin, config): &(u8, u32, &[u8], u32, u32)| {
            let list = list.to_vec();
            (
                n,
                Node {
                    able,
                    list,
                    pin,
                    config,
                },
            )
        };
        Self {
            nodes: rows.iter().map(node).collect(),
            ..Self::default()
        }
    }

    fn plug(&mut self, pins: &[u8]) {
        self.plugged = pins.iter().copied().collect();
    }

    fn payload(&self, node: u8, verb: u32) -> u32 {
        self.told.get(&(node, verb)).copied().unwrap_or(0)
    }

    fn kind(&self, node: u8) -> u32 {
        self.nodes[&node].able >> 20 & 0xf
    }

    /// Whether sound passes the amplifier of `node` (none there: it does).
    fn passes(&self, node: u8, output: bool, input: u32) -> bool {
        let bit = if output { OUT_AMPLIFIER } else { IN_AMPLIFIER };
        let there = self.nodes[&node].able & bit != 0 && (output || self.kind(node) != PIN);
        let word = self.amplifiers.get(&(node, output, input));
        // (0 dB is 0x57 at the output, 0x13 at the inputs)
        let even = if output { 0x57 } else { 0x13 };
        !there || word.is_some_and(|w| w & 0xff == even)
    }

    /// The nodes sound comes from into `node`.
    fn sources(&self, node: u8) -> Vec<u8> {
        let list = &self.nodes[&node].list;
        let open = |i: &usize| self.passes(node, false, *i as u32);
        if self.kind(node) == MIXER {
            return (0..list.len()).filter(open).map(|i| list[i]).collect();
        }
        let selected = self.payload(node, 0x701) as usize;
        list.get(selected)
            .filter(|_| open(&selected))
            .copied()
            .into_iter()
            .collect()
    }

    fn carries(&self, node: u8, stream: u32) -> bool {
        self.payload(node, 0x706) == stream << 4 && self.payload(node, 2) == 0x11
    }

    fn sounds(&self, node: u8, deep: usize) -> bool {
        if deep == 0 || !self.nodes.contains_key(&node) || !self.passes(node, true, 0) {
            return false;
        }
        match self.kind(node) {
            TO_SOUND => self.carries(node, 1),
            _ => self.sources(node).iter().any(|n| self.sounds(*n, deep - 1)),
        }
    }

    /// The pins that are heard now.
    fn heard(&self) -> Vec<u8> {
        let on = |n: &u8| {
            let outside =
                self.nodes[n].pin & OUTSIDE_AMPLIFIER == 0 || self.payload(*n, 0x70c) & 2 != 0;
            self.kind(*n) == PIN && self.payload(*n, 0x707) & 0x40 != 0 && outside
        };
        self.nodes
            .keys()
            .filter(|n| on(n) && self.sounds(**n, 6))
            .copied()
            .collect()
    }

    /// The pins whose sound reaches a converter now.
    fn hears(&self) -> Vec<u8> {
        let adcs = self
            .nodes
            .keys()
            .filter(|n| self.kind(**n) == FROM_SOUND && self.carries(**n, 2));
        let (mut at, mut pins): (Vec<u8>, Vec<u8>) = (adcs.copied().collect(), Vec::new());
        while let Some(n) = at.pop() {
            for from in self.sources(n) {
                match self.kind(from) {
                    PIN if self.payload(from, 0x707) & 0x20 != 0 => pins.push(from),
                    PIN => {}
                    _ => at.push(from),
                }
            }
        }
        pins.sort_unstable();
        pins
    }
}

impl Codec for Memory {
    fn ask(&mut self, node: u8, verb: u32) -> Option<u32> {
        self.asked += 1;
        if self.patience.is_some_and(|n| self.asked > n) {
            return None;
        }
        if let Some(n) = &mut self.noise {
            *n = n.wrapping_mul(0x5851_f42d).wrapping_add(0x1405_7b7f);
            return Some(*n);
        }
        let last = self.nodes.keys().last().copied().unwrap_or(FIRST);
        let of = self.nodes.get(&node).cloned().unwrap_or_default();
        Some(match (verb >> 8, node) {
            (0xf00, 0) => [0x10ec_0256, 0, 0, 0, 1 << 16 | 1, 0][(verb & 7).min(5) as usize],
            (0xf00, 1) => match verb & 0xff {
                4 => u32::from(FIRST) << 16 | u32::from(last - FIRST + 1),
                5 => 1,
                0xd => 0x13,
                0x12 => 0x57,
                _ => 0,
            },
            (0xf00, _) => match verb & 0xff {
                9 if self.nodes.contains_key(&node) => of.able,
                9 => 0xf << 20,
                0xc => of.pin,
                0xd => 0x13,
                0xe => of.list.len() as u32,
                0x12 => 0x57,
                _ => 0,
            },
            (0xf02, _) => {
                let at = (verb & 0xff) as usize;
                let entry = |i: usize| of.list.get(at + i).copied().unwrap_or(0);
                u32::from_le_bytes([entry(0), entry(1), entry(2), entry(3)])
            }
            (0xf1c, _) => of.config,
            (0xf09, _) => u32::from(self.plugged.contains(&node)) << 31,
            _ if verb >> 16 == 3 => {
                let input = verb >> 8 & 0xf;
                self.amplifiers
                    .insert((node, verb & 0x8000 != 0, input), verb);
                0
            }
            _ if verb >> 16 == 2 => {
                self.told.insert((node, 2), verb & 0xffff);
                0
            }
            (v, _) => {
                self.told.insert((node, v), verb & 0xff);
                0
            }
        })
    }
}

const STREAMS: Streams = Streams {
    format: 0x11,
    out: 1,
    inn: Some(2),
};
/// Pins: loudspeakers and headphones with what is behind them.
const SPEAKER: u32 = 0x9017_0110;
const PHONES: u32 = 0x0421_1020;
const OWN_MIC: u32 = 0x90a6_0130;
const MIC_SOCKET: u32 = 0x04a1_1040;
const NOTHING: u32 = 0x4111_11f0;

/// Where the notebook's pins are.
const LOW: u8 = 0x17;
const HIGH: u8 = 0x14;
const HEAD: u8 = 0x21;
const OWN: u8 = 0x12;
const HEADSET: u8 = 0x19;

fn notebook() -> Memory {
    let (dac, mix, adc, pin, mic) = (0x41d, 0x20_010b, 0x10_011b, 0x40_058d, 0x40_048b);
    Memory::of(&[
        (0x02, dac, &[], 0, 0),
        (0x03, dac, &[], 0, 0),
        (0x06, 0x611, &[], 0, 0),
        (0x08, adc, &[0x23], 0, 0),
        (0x0b, mix, &[0x18, 0x19], 0, 0),
        (0x0c, mix, &[0x02, 0x0b], 0, 0),
        (0x0d, mix, &[0x03, 0x0b], 0, 0),
        (OWN, 0x40_040b, &[], 0x20, OWN_MIC),
        (HIGH, pin, &[0x0c, 0x0d], 0x1_0014, SPEAKER),
        (LOW, pin, &[0x0c, 0x0d], 0x1_0014, NOTHING),
        (0x18, mic, &[], 0x3724, NOTHING),
        (HEADSET, mic, &[], 0x3724, MIC_SOCKET),
        (0x1e, 0x40_0501, &[0x06], 0x10, NOTHING),
        (HEAD, pin, &[0x0c, 0x0d], 0x1_001c, PHONES),
        (0x23, mix, &[0x18, HEADSET, 0x0b, OWN], 0, 0),
    ])
}

#[test]
fn headphones_silence_the_speakers_until_they_are_pulled_out() {
    let mut c = notebook();
    let mut ways = Ways::find(&mut c, STREAMS).unwrap();
    assert_eq!((c.heard(), c.hears()), (vec![HIGH], vec![OWN]));
    assert_eq!((ways.out.pin(), ways.adc), (HIGH, Some(8)));
    let quiet = "ausgang=lautsprecher\nausgang-fest=lautsprecher\nausgang-buchse=kopfhoerer\nausgang-steckt=nein\n\
                 ausgang-nutzt=fest\neingang=mikrofon\neingang-fest=mikrofon\neingang-buchse=mikrofon-buchse\n\
                 eingang-steckt=nein\neingang-nutzt=fest\n";
    assert_eq!(ways.about(), quiet);
    // the socket and the microphone's report by themselves
    assert_eq!(
        (c.payload(HEAD, 0x708), c.payload(HEADSET, 0x708)),
        (0x81, 0x81)
    );
    assert!(!ways.look(&mut c), "nothing happened");

    c.plug(&[HEAD]);
    assert!(ways.look(&mut c));
    assert_eq!((c.heard(), c.hears()), (vec![HEAD], vec![OWN]));
    assert!(ways.about().starts_with("ausgang=kopfhoerer\n"));
    assert!(ways
        .about()
        .contains("\nausgang-steckt=ja\nausgang-nutzt=buchse\n"));
    assert!(ways
        .about()
        .ends_with("\neingang-steckt=nein\neingang-nutzt=fest\n"));
    // the microphone of a headset as well
    c.plug(&[HEAD, HEADSET]);
    assert!(ways.look(&mut c));
    assert_eq!((c.heard(), c.hears()), (vec![HEAD], vec![HEADSET]));
    c.plug(&[]);
    assert!(ways.look(&mut c));
    assert_eq!((c.heard(), c.hears()), (vec![HIGH], vec![OWN]));
    assert_eq!(ways.about(), quiet);
}

#[test]
fn what_somebody_chooses_holds_until_something_is_plugged_in_or_pulled_out() {
    let mut c = notebook();
    c.plug(&[HEAD, HEADSET]);
    let mut ways = Ways::find(&mut c, STREAMS).unwrap();
    assert_eq!(
        (c.heard(), c.hears()),
        (vec![HEAD], vec![HEADSET]),
        "it was in from the start"
    );
    assert!(ways.choose(&mut c, Some(Wish::BuiltIn), None));
    assert_eq!((c.heard(), c.hears()), (vec![HIGH], vec![HEADSET]));
    assert!(!ways.look(&mut c), "it stays");
    assert!(!ways.choose(&mut c, Some(Wish::BuiltIn), None), "no news");
    assert!(ways.choose(&mut c, None, Some(Wish::BuiltIn)));
    assert_eq!((c.heard(), c.hears()), (vec![HIGH], vec![OWN]));
    c.plug(&[HEADSET]);
    assert!(ways.look(&mut c));
    c.plug(&[HEAD, HEADSET]);
    assert!(ways.look(&mut c));
    assert_eq!(
        (c.heard(), c.hears()),
        (vec![HEAD], vec![OWN]),
        "plugged in anew: heard there; the microphone's was not touched"
    );
}

#[test]
fn after_a_reset_everything_is_as_it_was() {
    let mut c = notebook();
    c.plug(&[HEAD]);
    let mut ways = Ways::find(&mut c, STREAMS).unwrap();
    ways.choose(&mut c, Some(Wish::BuiltIn), None);
    let before = (c.told.clone(), c.amplifiers.clone());
    (c.told, c.amplifiers) = Default::default();
    assert!(c.heard().is_empty());
    ways.switch_on(&mut c, STREAMS);
    assert_eq!((c.told.clone(), c.amplifiers.clone()), before);
    assert_eq!((c.heard(), c.hears()), (vec![HIGH], vec![OWN]));
}

/// Low and high loudspeakers play together, each through a converter of its own where there is one; the headphones share.
#[test]
fn two_pairs_of_speakers_play_together() {
    let mut c = notebook();
    c.nodes.get_mut(&LOW).unwrap().config = 0x9017_0111;
    let mut ways = Ways::find(&mut c, STREAMS).unwrap();
    assert_eq!(c.heard(), [HIGH, LOW]);
    c.plug(&[HEAD]);
    assert!(ways.look(&mut c));
    assert_eq!(c.heard(), [HEAD]);
    assert!(ways.choose(&mut c, Some(Wish::BuiltIn), None));
    assert_eq!(c.heard(), [HIGH, LOW]);
}

/// One converter for both: what plays is decided at the pins, and at the amplifier of the loudspeakers.
#[test]
fn one_converter_serves_the_speakers_and_the_socket() {
    for mixer in [false, true] {
        let from: &[u8] = if mixer { &[0x0c] } else { &[0x02] };
        let mut rows = vec![
            (0x02, 0x41d, &[][..], 0, 0),
            (HIGH, 0x40_058d, from, 0x1_0014, SPEAKER),
            (HEAD, 0x40_058d, from, 0x1c, PHONES),
        ];
        if mixer {
            rows.push((0x0c, 0x20_010b, &[0x02], 0, 0));
        }
        let mut c = Memory::of(&rows);
        let mut ways = Ways::find(&mut c, STREAMS).unwrap();
        assert_eq!((c.heard(), ways.dac), (vec![HIGH], 2));
        assert_eq!(c.payload(HIGH, 0x70c) & 2, 2, "its amplifier is on");
        assert_eq!(c.payload(HIGH, 0x707), 0x40, "not the one for headphones");
        for _ in 0..3 {
            c.plug(&[HEAD]);
            assert!(ways.look(&mut c));
            assert_eq!(c.heard(), [HEAD]);
            assert_eq!(c.payload(HIGH, 0x707), 0, "the pin is shut");
            assert_eq!(c.payload(HEAD, 0x707), 0xc0, "with its amplifier");
            c.plug(&[]);
            assert!(ways.look(&mut c));
            assert_eq!(c.heard(), [HIGH]);
        }
    }
}

/// Each output at a converter of its own; the loudspeakers' pin knows no other.
#[test]
fn a_converter_of_its_own_for_each_without_mixers() {
    let mut c = Memory::of(&[
        (0x02, 0x41d, &[], 0, 0),
        (0x03, 0x41d, &[], 0, 0),
        (HIGH, 0x40_058d, &[0x02], 0x1_0014, SPEAKER),
        (HEAD, 0x40_058d, &[0x02, 0x03], 0x1_001c, PHONES),
    ]);
    let mut ways = Ways::find(&mut c, STREAMS).unwrap();
    assert_eq!(c.heard(), [HIGH]);
    let list = c.payload(HEAD, 0x701);
    assert_eq!(list, 1, "the headphones take the free one");
    c.plug(&[HEAD]);
    assert!(ways.look(&mut c));
    assert_eq!(c.heard(), [HEAD]);
}

/// The first converter reaches the microphone of its own alone, the second one the socket too; the headset's microphone
/// gets the voltage it wants, as much as the pin can give.
#[test]
fn the_microphone_of_a_headset_is_found_behind_another_converter() {
    let (selector, mixer) = (0x30_0101, 0x20_010b);
    // what the pin can give: 80, 100 and 50 per cent; 50 alone; 100 alone; nothing
    for (able, control) in [(0x3724, 0x24), (0x0224, 0x21), (0x2024, 0x25), (0x24, 0x20)] {
        let mut c = Memory::of(&[
            (0x02, 0x41d, &[], 0, 0),
            (0x07, 0x10_051b, &[0x24], 0, 0),
            (0x08, 0x10_051b, &[0x23], 0, 0),
            (OWN, 0x40_040b, &[], 0x20, OWN_MIC),
            (0x13, 0x40_040b, &[], 0x20, NOTHING),
            (HIGH, 0x40_058d, &[0x02], 0x1_0014, SPEAKER),
            (0x18, 0x40_048b, &[], 0x3724, NOTHING),
            (HEADSET, 0x40_048b, &[], able, MIC_SOCKET),
            (HEAD, 0x40_058d, &[0x02], 0x1_001c, PHONES),
            (0x23, mixer, &[0x18, HEADSET, OWN], 0, 0),
            (0x24, selector, &[OWN, 0x13], 0, 0),
        ]);
        let mut ways = Ways::find(&mut c, STREAMS).unwrap();
        assert_eq!((ways.adc, c.hears()), (Some(8), vec![OWN]));
        c.plug(&[HEADSET]);
        assert!(ways.look(&mut c));
        assert_eq!(c.hears(), [HEADSET]);
        assert_eq!(c.payload(HEADSET, 0x707), control, "{able:#x}");
        c.plug(&[]);
        assert!(ways.look(&mut c));
        assert_eq!(c.hears(), [OWN]);
    }
    // no socket, or one that neither of them reaches: the first
    for socket in [NOTHING, MIC_SOCKET] {
        let mut c = Memory::of(&[
            (0x02, 0x41d, &[], 0, 0),
            (0x07, 0x10_051b, &[0x24], 0, 0),
            (0x08, 0x10_051b, &[0x24], 0, 0),
            (OWN, 0x40_040b, &[], 0x20, OWN_MIC),
            (HIGH, 0x40_058d, &[0x02], 0x1_0014, SPEAKER),
            (HEADSET, 0x40_048b, &[], 0x24, socket),
            (0x24, selector, &[OWN], 0, 0),
        ]);
        let ways = Ways::find(&mut c, STREAMS).unwrap();
        assert_eq!((ways.adc, c.hears()), (Some(7), vec![OWN]));
    }
}

/// The green socket at the back and the headphones' at the front; no microphone of its own.
#[test]
fn a_desktop_computer_plays_at_the_back_until_headphones_are_at_the_front() {
    let (dac, mix, adc, pin, mic) = (0x41d, 0x20_010b, 0x10_011b, 0x40_058d, 0x40_058f);
    let outs: &[u8] = &[0x0c, 0x0d, 0x0e, 0x0f];
    let mut c = Memory::of(&[
        (0x02, dac, &[], 0, 0),
        (0x03, dac, &[], 0, 0),
        (0x04, dac, &[], 0, 0),
        (0x05, dac, &[], 0, 0),
        (0x08, adc, &[0x23], 0, 0),
        (0x0b, mix, &[0x18, 0x19, 0x1a, 0x1b], 0, 0),
        (0x0c, mix, &[0x02, 0x0b], 0, 0),
        (0x0d, mix, &[0x03, 0x0b], 0, 0),
        (0x0e, mix, &[0x04, 0x0b], 0, 0),
        (0x0f, mix, &[0x05, 0x0b], 0, 0),
        (0x14, pin, outs, 0x1_003e, 0x0101_4010),
        (0x15, pin, outs, 0x36, 0x0101_1012),
        (0x18, mic, outs, 0x373e, 0x01a1_9040),
        (0x19, mic, outs, 0x373e, 0x02a1_9050),
        (0x1a, mic, outs, 0x373e, 0x0181_304f),
        (0x1b, mic, outs, 0x1_373e, 0x0221_4020),
        (0x23, mix, &[0x18, 0x19, 0x1a, 0x1b, 0x0b], 0, 0),
    ]);
    let mut ways = Ways::find(&mut c, STREAMS).unwrap();
    assert_eq!((c.heard(), c.hears()), (vec![0x14], vec![0x18]));
    assert!(ways
        .about()
        .starts_with("ausgang=line-out\nausgang-fest=line-out\nausgang-buchse=kopfhoerer\n"));
    assert!(ways.about().ends_with("eingang=mikrofon-buchse\n"));
    c.plug(&[0x1b, 0x14]);
    assert!(ways.look(&mut c));
    assert_eq!(c.heard(), [0x1b]);
}

#[test]
fn a_card_with_one_way_each_is_as_before() {
    let mut c = Memory::of(&[
        (2, 0x1d, &[], 0, 0),
        (3, 0x40_0101, &[2], 0x10, 0x0101_4010),
        (4, 0x10_011b, &[5], 0, 0),
        (5, 0x40_0001, &[], 0x20, 0x0181_3020),
    ]);
    let mut ways = Ways::find(&mut c, STREAMS).unwrap();
    assert_eq!((c.heard(), c.hears()), (vec![3], vec![5]));
    assert_eq!((ways.dac, ways.adc), (2, Some(4)));
    assert_eq!(ways.about(), "ausgang=line-out\neingang=line-in\n");
    assert!(!ways.look(&mut c) && !ways.choose(&mut c, Some(Wish::Socket), Some(Wish::Socket)));
    assert_eq!(
        (c.heard(), c.hears()),
        (vec![3], vec![5]),
        "there is no socket beside it"
    );
    // without an input stream nothing is heard with
    let ways = Ways::find(
        &mut c,
        Streams {
            inn: None,
            ..STREAMS
        },
    )
    .unwrap();
    assert_eq!(
        (ways.adc, ways.about().as_str()),
        (None, "ausgang=line-out\neingang=\n")
    );
}

/// Pins straight at one converter, a selector before the input; the headphones' pin cannot tell what is plugged in: both
/// play until somebody chooses.
#[test]
fn a_socket_that_cannot_tell_plays_along_and_can_be_chosen() {
    let mut c = Memory::of(&[
        (0x0a, 0x40_0101, &[0x13], 0x1c & !4, PHONES),
        (0x0d, 0x40_0101, &[0x13], 0x1_0010, SPEAKER),
        (0x0e, 0x40_0001, &[], 0x20, OWN_MIC),
        (0x0f, 0x40_0001, &[], 0x24, MIC_SOCKET),
        (0x13, 0x405, &[], 0, 0),
        (0x15, 0x10_0101, &[0x17], 0, 0),
        (0x17, 0x30_010d, &[0x0f, 0x0e], 0, 0),
    ]);
    let mut ways = Ways::find(&mut c, STREAMS).unwrap();
    assert_eq!((c.heard(), c.hears()), (vec![0x0a, 0x0d], vec![0x0e]));
    assert!(
        ways.about().starts_with("ausgang=lautsprecher\n")
            && ways
                .about()
                .contains("ausgang-steckt=unbekannt\nausgang-nutzt=beide\n")
    );
    assert!(ways.choose(&mut c, Some(Wish::Socket), None));
    assert_eq!(c.heard(), [0x0a]);
    assert!(ways.choose(&mut c, Some(Wish::BuiltIn), None));
    assert_eq!(c.heard(), [0x0d]);
    c.plug(&[0x0f]);
    assert!(ways.look(&mut c));
    assert_eq!(
        (c.heard(), c.hears()),
        (vec![0x0d], vec![0x0f]),
        "one socket says nothing of the other"
    );
}

#[test]
fn a_codec_that_falls_silent_or_talks_nonsense_ends_the_search() {
    let mut whole = notebook();
    let mut ways = Ways::find(&mut whole, STREAMS).unwrap();
    for patience in 0..whole.asked {
        let mut c = notebook();
        c.patience = Some(patience);
        if let Some(mut ways) = Ways::find(&mut c, STREAMS) {
            ways.look(&mut c);
        }
    }
    // no answer to a look: as it was
    whole.plug(&[HEAD]);
    whole.patience = Some(0);
    assert!(!ways.look(&mut whole));
    for seed in 0..400 {
        let mut c = Memory {
            noise: Some(seed),
            ..Memory::default()
        };
        if let Some(mut ways) = Ways::find(&mut c, STREAMS) {
            ways.choose(&mut c, Some(Wish::Socket), Some(Wish::Socket));
            assert!(ways.about().lines().count() <= 10);
        }
        assert!(c.asked < 3_000_000, "{} questions", c.asked);
    }
}

#[test]
fn a_choice_goes_to_a_driver_process_with_its_number() {
    let wishes = [
        (b'0', Wish::ByPlug),
        (b'1', Wish::BuiltIn),
        (b'2', Wish::Socket),
    ];
    for (letter, wish) in wishes {
        assert_eq!(Wish::of_letter(letter), Some(Some(wish)));
    }
    let nothing = (Wish::of_letter(b'-'), Wish::of_letter(b'3'));
    assert_eq!(nothing, (Some(None), None));
    let first = Chosen::default().then(Some(Wish::BuiltIn), None);
    assert_eq!((first.out, first.inn), (Wish::BuiltIn, Wish::ByPlug));
    let second = first.then(None, Some(Wish::Socket));
    assert_eq!((second.out, second.inn), (Wish::BuiltIn, Wish::Socket));
    assert_eq!((first.number, second.number), (1, 2));
    // the same again is news, however often
    let mut now = second;
    for _ in 0..600 {
        let next = now.then(None, Some(Wish::Socket));
        assert!(next.number != now.number && next.number != 0);
        assert_eq!(Chosen::of_bits(next.bits()), next);
        assert!(next.bits() < 1 << 12);
        now = next;
    }
    assert_eq!(Chosen::of_bits(0), Chosen::default());
}

#[test]
fn connection_lists_are_read_in_both_forms() {
    assert_eq!(connections(3, |_| Some(0x0004_0302)), [2, 3, 4]);
    // the second entry with its top bit: a range from the first
    assert_eq!(connections(2, |_| Some(0x8502)), [2, 3, 4, 5]);
    assert_eq!(connections(0x82, |_| Some(0x8005_0002)), [2, 3, 4, 5]);
    assert_eq!(connections(0x7f, |_| Some(0x7f01)).len(), 64);
    assert_eq!(
        connections(6, |i| (i == 0).then_some(0x0504_0302)),
        [2, 3, 4, 5],
        "it stopped answering"
    );
}
