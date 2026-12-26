use super::*;
use crate::eld::tests::edid;
use std::collections::BTreeMap;

/// A display codec made of memory, laid out like Intel's: node 1 the audio group, 2 the maker's words, converters
/// 3, 5, 7, plugs 4, 6, 8, of which it names only the first until it is asked for all.
#[derive(Default)]
struct Memory {
    /// Bit 0 of the maker's word: all plugs; bit 1 (DisplayPort 1.2) names none.
    all: bool,
    dp12: bool,
    /// Answers after which it says nothing more.
    patience: Option<usize>,
    monitor: Option<(u8, Vec<u8>)>,
    /// What was set: (node, verb without its payload) → payload.
    set: BTreeMap<(u8, u32), u32>,
    /// The bytes of the infoframe.
    frame: Vec<u8>,
    asked: usize,
}

const PLUGS: [u8; 3] = [4, 6, 8];
const CONVERTERS: [u8; 3] = [3, 5, 7];

impl Memory {
    fn payload(&self, node: u8, verb: u32) -> Option<u32> {
        self.set.get(&(node, verb)).copied()
    }

    fn parameter(&self, node: u8, id: u32) -> u32 {
        let plug = PLUGS.contains(&node) && (self.all || node == 4);
        match (node, id) {
            (0, 0) => 0x8086_281d,
            (0, 4) => 1 << 16 | 1,
            (1, 5) => 1,
            (1, 4) => 2 << 16 | 8,
            (2, 9) => 0xf << 20,
            (_, 9) if CONVERTERS.contains(&node) => DIGITAL,
            (_, 9) if plug => PIN << 20 | DIGITAL | OUT_AMPLIFIER | 1 << 8,
            (_, 9) => 0xf << 20,
            (_, 0xc) if plug => 1 << 4 | 1 << 7 | 1 << 24,
            (_, 0xe) if plug => 3,
            _ => 0,
        }
    }
}

impl Codec for Memory {
    fn ask(&mut self, node: u8, verb: u32) -> Option<u32> {
        self.asked += 1;
        if self.patience.is_some_and(|n| self.asked > n) {
            return None;
        }
        let at_plug = self.monitor.as_ref().filter(|m| m.0 == node);
        Some(match verb >> 8 {
            0xf00 => self.parameter(node, verb & 0xff),
            0xf02 => u32::from_le_bytes([3, 5, 7, 0]),
            0xf09 => at_plug.map_or(0, |_| 3 << 30),
            0xf2e => at_plug.map_or(0, |m| m.1.len() as u32),
            0xf2f => at_plug.map_or(0, |m| 1 << 31 | u32::from(m.1[(verb & 0xff) as usize])),
            0xf81 => u32::from(self.dp12) << 1 | u32::from(self.all),
            0x781 => {
                (self.all, self.dp12) = (verb & 1 != 0, verb & 2 != 0);
                0
            }
            0x730 => {
                self.frame.clear();
                0
            }
            0x731 => {
                self.frame.push(verb as u8);
                0
            }
            _ if verb >> 16 == 2 || verb >> 16 == 3 => {
                self.set.insert((node, verb >> 16), verb & 0xffff);
                0
            }
            v => {
                self.set.insert((node, v), verb & 0xff);
                0
            }
        })
    }
}

#[test]
fn all_plugs_are_found_once_the_codec_is_asked_for_them() {
    let mut c = Memory::default();
    assert_eq!(pins(&mut c).len(), 1, "what the firmware thought of");
    // a firmware that switched on DisplayPort 1.2 alone still hides them
    c.dp12 = true;
    wake(&mut c);
    assert!(c.all && c.dp12);
    let found = pins(&mut c);
    assert_eq!(found.iter().map(|p| p.node).collect::<Vec<_>>(), PLUGS);
    assert!(found.iter().all(|p| p.hdmi && p.display_port));
    assert_eq!(found[1].converters, [(0, 3), (1, 5), (2, 7)]);
    assert_eq!(intel_pin(6), Some(0xd), "fourth Type-C port");
    assert_eq!(intel_pin(9), None);
}

#[test]
fn a_stream_reaches_the_monitor_and_is_let_go_of() {
    let mut c = Memory {
        all: true,
        ..Memory::default()
    };
    let pin = pins(&mut c)[2].clone();
    let way = play(&mut c, &pin, Plug::Hdmi, 3, 0x0011).unwrap();
    assert_eq!((way.pin, way.converter), (8, 3));
    assert_eq!(
        c.payload(3, 2),
        Some(0x0011),
        "48 kHz, 16 bit, two channels"
    );
    assert_eq!(c.payload(3, 0x706), Some(3 << 4));
    assert_eq!(c.payload(3, 0x72d), Some(1));
    assert_eq!(c.payload(3, 0x70d), Some(1));
    assert_eq!(c.payload(8, 0x701), Some(0));
    assert_eq!(c.payload(8, 3), Some(0xb000), "not muted");
    assert_eq!(c.payload(8, 0x707), Some(0x40));
    assert_eq!(c.payload(8, 0x732), Some(0xc0));
    assert_eq!(&c.frame[..3], [0x84, 1, 10]);
    assert_eq!(
        c.frame.iter().fold(0u8, |a, b| a.wrapping_add(*b)),
        0,
        "sum of an HDMI frame"
    );
    stop(&mut c, &way);
    assert_eq!(c.payload(8, 0x707), Some(0));
    assert_eq!(c.payload(8, 0x732), Some(0));
    assert_eq!(c.payload(3, 0x706), Some(0));
}

#[test]
fn displayport_gets_its_own_frame() {
    let mut c = Memory {
        all: true,
        ..Memory::default()
    };
    let pin = pins(&mut c)[0].clone();
    play(&mut c, &pin, Plug::DisplayPort, 1, 0x0011).unwrap();
    assert_eq!(c.frame, [0x84, 0x1b, 0x44, 1, 0, 0, 0, 0]);
}

#[test]
fn the_monitors_data_come_from_the_codecs_buffer() {
    let eld_bytes = Eld::of_edid(&edid("LG TV", true, &[]), Plug::Hdmi)
        .unwrap()
        .bytes();
    let mut c = Memory {
        all: true,
        monitor: Some((6, eld_bytes)),
        ..Memory::default()
    };
    assert_eq!(sense(&mut c, 4), Sense::default());
    assert_eq!(
        sense(&mut c, 6),
        Sense {
            present: true,
            eld: true
        }
    );
    assert_eq!(eld(&mut c, 6).unwrap().name, "LG TV");
    assert_eq!(eld(&mut c, 4), None);
}

/// A codec that stops answering at any point ends every step at once.
#[test]
fn a_codec_that_falls_silent_stops_nothing() {
    let whole = {
        let mut c = Memory {
            all: true,
            ..Memory::default()
        };
        let pin = pins(&mut c)[0].clone();
        play(&mut c, &pin, Plug::Hdmi, 1, 0x0011).unwrap();
        c.asked
    };
    let known = Pin {
        node: 4,
        hdmi: true,
        display_port: true,
        converters: vec![(0, 3), (1, 5)],
    };
    for patience in 0..whole {
        let mut c = Memory {
            all: true,
            patience: Some(patience),
            ..Memory::default()
        };
        wake(&mut c);
        let _ = pins(&mut c);
        assert!(
            play(&mut c, &known, Plug::Hdmi, 1, 0x0011).is_none(),
            "{patience}"
        );
        assert!(c.asked <= patience + 600, "{patience}: {}", c.asked);
    }
}

/// Another maker's codec has no words of its own that must be said.
#[test]
fn a_codec_with_analogue_pins_only_is_no_displays() {
    struct Analogue;
    impl Codec for Analogue {
        fn ask(&mut self, node: u8, verb: u32) -> Option<u32> {
            Some(match (node, verb) {
                (0, 0xf_0000) => 0x10ec_0256,
                (0, 0xf_0004) => 1 << 16 | 1,
                (1, 0xf_0005) => 1,
                (1, 0xf_0004) => 2 << 16 | 0xfe,
                (_, 0xf_0009) => PIN << 20,
                (_, 0xf_000c) => 1 << 4,
                (2, v) if v >> 8 == 0x781 => panic!("not Intel's"),
                _ => 0,
            })
        }
    }
    wake(&mut Analogue);
    assert!(pins(&mut Analogue).is_empty());
}
