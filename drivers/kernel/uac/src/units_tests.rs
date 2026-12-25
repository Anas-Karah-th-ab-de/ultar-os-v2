//! Tests of the units: cards that start shut, ways that are not the stream's, and descriptors and
//! answers no honest card sends.
use super::*;
use crate::desc::{layout_with, tests::setting};
use crate::v2::tests::{headset2, ranges};
use std::collections::BTreeMap;

const MIC: u16 = 0x0201;
const SPEAKER: u16 = 0x0301;
const STREAM: u16 = 0x0101;

fn unit(rest: &[u8]) -> Vec<u8> {
    [&[rest.len() as u8 + 2, DT_CS_INTERFACE][..], rest].concat()
}

fn input(id: u8, kind: u16) -> Vec<u8> {
    let [lo, hi] = kind.to_le_bytes();
    unit(&[2, id, lo, hi, 0, 1, 0, 0, 0, 0])
}

fn output(id: u8, kind: u16, from: u8) -> Vec<u8> {
    let [lo, hi] = kind.to_le_bytes();
    unit(&[3, id, lo, hi, 0, from, 0])
}

/// A feature unit of 1.0: one byte of controls per channel (the first: the master).
fn feature(id: u8, from: u8, channels: &[u8]) -> Vec<u8> {
    unit(&[&[6, id, from, 1][..], channels, &[0]].concat())
}

fn interface(n: u8, sub: u8, protocol: u8) -> Vec<u8> {
    vec![9, DT_INTERFACE, n, 0, 0, CLASS_AUDIO, sub, protocol, 0]
}

/// `setting` names terminal 1; here it is `terminal`.
fn stream(n: u8, ep: u8, terminal: u8) -> Vec<u8> {
    let mut d = setting(n, 1, ep, 1, 16, &[16_000]);
    assert_eq!(d[9..13], [7, DT_CS_INTERFACE, AS_GENERAL, 1]);
    d[12] = terminal;
    d
}

/// As the G1 describes its microphones, as far as Linux tells (`asound.state`): mute, volume
/// (0 to 39 dB) and automatic gain in the only channel.
fn microphone() -> Vec<u8> {
    let mut cd = interface(0, SUB_CONTROL, 0);
    cd.extend(input(1, MIC));
    cd.extend(feature(2, 1, &[0b100_0011]));
    cd.extend(output(3, STREAM, 2));
    cd.extend(stream(1, 0x81, 3));
    cd
}

/// A card that keeps what it is told: `(unit, control, channel)` and its value. Volumes have the
/// range of `range`; it refuses what it does not have.
struct Card {
    set: BTreeMap<(u8, u8, u8), i16>,
    range: Range,
    two: bool,
    asked: usize,
}

impl Card {
    fn new(range: Range, controls: &[(u8, u8, u8, i16)]) -> Self {
        let set = controls.iter().map(|c| ((c.0, c.1, c.2), c.3)).collect();
        Card {
            set,
            range,
            two: false,
            asked: 0,
        }
    }

    fn answer(
        &mut self,
        (kind, request, value, index, len): Request,
        data: &[u8],
    ) -> Option<Vec<u8>> {
        self.asked += 1;
        let ([ch, what], [ac, id]) = (value.to_le_bytes(), index.to_le_bytes());
        assert_eq!((ac, usize::from(len) >= data.len()), (0, true));
        let at = self.set.get_mut(&(id, what, ch))?;
        let (min, max, step) = self.range;
        let volume = match (kind, request, self.two) {
            (0x21, 0x01, _) => {
                *at = match data {
                    [v] => i16::from(*v),
                    _ => i16::from_le_bytes([data[0], data[1]]),
                };
                return Some(Vec::new());
            }
            (0xa1, 0x81, false) | (0xa1, 0x01, true) => *at,
            (0xa1, 0x82, false) => min,
            (0xa1, 0x83, false) => max,
            (0xa1, 0x84, false) => step,
            (0xa1, 0x02, true) => {
                let words = [1, min, max, step];
                return Some(words.iter().flat_map(|w| w.to_le_bytes()).collect());
            }
            other => panic!("{other:x?}"),
        };
        Some(volume.to_le_bytes().to_vec())
    }

    fn open(&mut self, cd: &[u8]) -> Opened {
        let layout = layout_with(cd, |_| Some(ranges(&[(48_000, 48_000, 0)]))).expect("a card");
        open_ways(cd, &layout, |request, data| self.answer(request, data))
    }
}

/// OFFEN-PLAN 4.1a: 143568 frames in 3 s on the device, every one of them zero.
#[test]
fn a_microphone_that_starts_muted_is_opened_and_its_gain_goes_to_the_middle() {
    let mut card = Card::new(
        (0, 39 * 256, 256),
        &[(2, MUTE, 0, 1), (2, VOLUME, 0, 0), (2, 7, 0, 0)],
    );
    let done = card.open(&microphone());
    assert_eq!(card.set[&(2, MUTE, 0)], 0);
    assert_eq!(card.set[&(2, VOLUME, 0)], 19 * 256, "19 dB, as under Linux");
    assert_eq!(card.set[&(2, 7, 0)], 0, "automatic gain stays");
    assert_eq!(
        done,
        Opened {
            mutes: 1,
            play: None,
            record: Some(19 * 256)
        }
    );
    let said = "mute off at 1 controls, microphone set to 19 dB";
    assert_eq!(done.to_string(), said);
}

/// Speaker: stream 1, feature unit 5, mixer 6, speaker 3. Microphone 2: feature unit 8, stream 4;
/// its own voice in the headset: feature unit 7 into the mixer.
fn headset() -> Vec<u8> {
    let mut cd = interface(0, SUB_CONTROL, 0);
    for d in [
        input(1, STREAM),
        input(2, MIC),
        feature(5, 1, &[1, 2, 2]),
        feature(7, 2, &[3]),
        unit(&[4, 6, 2, 5, 7, 2, 0, 0, 0, 0]),
        output(3, SPEAKER, 6),
        feature(8, 2, &[3]),
        output(4, STREAM, 8),
    ] {
        cd.extend(d);
    }
    cd.extend(stream(1, 0x01, 1));
    cd.extend(stream(2, 0x82, 4));
    cd
}

#[test]
fn only_the_ways_of_the_streams_are_opened() {
    let controls = [
        (5, MUTE, 0, 1),
        (5, VOLUME, 1, -30 * 256),
        (5, VOLUME, 2, -60 * 256),
        (7, MUTE, 0, 1),
        (7, VOLUME, 0, -60 * 256),
        (8, MUTE, 0, 1),
        (8, VOLUME, 0, -60 * 256),
    ];
    let mut card = Card::new((-60 * 256, 0, 128), &controls);
    let done = card.open(&headset());
    assert_eq!((card.set[&(5, MUTE, 0)], card.set[&(8, MUTE, 0)]), (0, 0));
    assert_eq!(
        card.set[&(5, VOLUME, 1)],
        -30 * 256,
        "the maker's volume stays"
    );
    assert_eq!(card.set[&(5, VOLUME, 2)], 0, "but not no volume at all");
    assert_eq!(
        card.set[&(8, VOLUME, 0)],
        0,
        "a microphone that only turns down"
    );
    let voice = (card.set[&(7, MUTE, 0)], card.set[&(7, VOLUME, 0)]);
    assert_eq!(voice, (1, -60 * 256), "one's own voice stays off");
    assert_eq!((done.mutes, done.play, done.record), (2, Some(0), Some(0)));
}

#[test]
fn a_class_two_card_is_opened_by_its_own_requests() {
    // `headset2` has terminal 6 (to USB) fed by unit 9: a feature unit behind microphone 7
    let mut cd = headset2();
    let at = cd
        .windows(3)
        .position(|w| w == [12, DT_CS_INTERFACE, 3])
        .unwrap();
    let mut more = unit(&[2, 7, 1, 2, 0, 0x29, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut maps = vec![6, 9, 7];
    maps.extend([0b1111, 0, 0, 0, 0b0101, 0, 0, 0, 0]);
    more.extend(unit(&maps));
    cd.splice(at..at, more);
    let mic = cd
        .windows(3)
        .position(|w| w == [12, DT_CS_INTERFACE, 3])
        .unwrap();
    cd[mic + 4..mic + 6].copy_from_slice(&STREAM.to_le_bytes());
    let mut card = Card::new(
        (-16 * 256, 30 * 256, 1),
        &[(9, MUTE, 0, 1), (9, VOLUME, 0, -16 * 256), (9, MUTE, 1, 1)],
    );
    card.two = true;
    let done = card.open(&cd);
    assert_eq!(card.set[&(9, MUTE, 0)], 0);
    assert_eq!(card.set[&(9, VOLUME, 0)], 15 * 256, "half of its gain");
    assert_eq!(
        card.set[&(9, MUTE, 1)],
        1,
        "a control only to be read is not set"
    );
    assert_eq!(done.record, Some(15 * 256));
}

#[test]
fn the_volume_fits_the_range() {
    let db = 256;
    let record = |range| target(range, None, true);
    assert_eq!(record((0, 39 * db, db)), Some(19 * db));
    assert_eq!(record((-34 * db, 24 * db, 1)), Some(12 * db));
    assert_eq!(
        record((0, 60 * db, 1)),
        Some(RECORD_MOST),
        "never more than 20 dB"
    );
    assert_eq!(
        record((-127 * db, 0, db)),
        Some(0),
        "the middle would be no sound"
    );
    assert_eq!(record((i16::MIN, -10 * db, 1)), Some(-10 * db));
    assert_eq!(
        record((25 * db, 30 * db, 1)),
        Some(25 * db),
        "its least is more"
    );
    assert_eq!(record((-10, 101, 7)), Some(46), "on a step");
    // nothing sensible said: nothing set
    assert_eq!(record((5, 5, 1)), None);
    assert_eq!(record((100, -100, 1)), None);
    assert_eq!(record((0, 100, 0)), Some(50), "no step");
    assert_eq!(record((0, 100, -3)), Some(50), "a step backwards");
    // playing
    let play = |now| target((-60 * db, 6 * db, db), now, false);
    assert_eq!(play(Some(-20 * db)), None);
    assert_eq!(play(Some(-60 * db)), Some(0));
    assert_eq!(play(Some(i16::MIN)), Some(0), "silence");
    assert_eq!(play(None), Some(0));
}

#[test]
fn a_card_that_refuses_is_left_alone() {
    let mut asked = 0;
    let cd = headset();
    let layout = layout_with(&cd, |_| None).unwrap();
    let done = open_ways(&cd, &layout, |_, _| {
        asked += 1;
        None
    });
    assert_eq!((done, asked), (Opened::default(), REFUSALS));
    // no volume, but mute: what it has is used
    let mut card = Card::new((0, 1, 1), &[(2, MUTE, 0, 1)]);
    let done = card.open(&microphone());
    assert_eq!(
        (done.mutes, done.record, card.set[&(2, MUTE, 0)]),
        (1, None, 0)
    );
}

#[test]
fn foreign_descriptors_and_answers_do_no_harm() {
    let good = headset();
    let layout = layout_with(&good, |_| None).unwrap();
    // units that feed each other, and one that feeds itself
    let mut ring = interface(0, SUB_CONTROL, 0);
    for d in [
        feature(8, 9, &[3]),
        feature(9, 8, &[3]),
        feature(2, 2, &[3]),
    ] {
        ring.extend(d);
    }
    ring.extend(output(4, STREAM, 8));
    ring.extend(stream(2, 0x82, 4));
    // more units, channels and pins than anybody builds
    let mut many = interface(0, SUB_CONTROL, 0);
    many.extend(input(1, MIC));
    for n in 0..200u8 {
        many.extend(feature(n, n.wrapping_add(1), &[3; 200]));
        many.extend(unit(&[&[4, n, 255][..], &[n; 240]].concat()));
    }
    many.extend(stream(2, 0x82, 4));
    let mut cds: Vec<Vec<u8>> = vec![ring, many];
    cds.extend((0..good.len()).map(|n| good[..n].to_vec()));
    // every byte of the good one bent
    cds.extend((0..good.len() * 4).map(|n| {
        let mut cd = good.clone();
        cd[n / 4] = [0, 1, 0x7f, 0xff][n % 4];
        cd
    }));
    for cd in cds {
        for answer in [vec![], vec![0], vec![0xff; 4096], vec![0, 0x80]] {
            let mut asked = 0;
            open_ways(&cd, &layout, |_, _| {
                asked += 1;
                Some(answer.clone())
            });
            assert!(asked <= REQUESTS, "{asked} requests");
        }
    }
}
