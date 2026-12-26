//! Whether anybody hears the built-in card, and which codec is one at all: a monitor plays in its place where nobody does
//! (OFFEN-PLAN 4.12).

use super::*;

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
    let unheard =
        |ways: &Ways, word: &str| ways.about().ends_with(&format!("ausgang-leer={word}\n"));
    assert!(
        unheard(&ways, "ja"),
        "nothing is plugged in anywhere: {}",
        ways.about()
    );
    c.plug(&[0x1b, 0x14]);
    assert!(ways.look(&mut c));
    assert_eq!(c.heard(), [0x1b]);
    assert!(unheard(&ways, "nein"));
    // one of them is enough, and it is noticed when that one goes as well
    c.plug(&[0x14]);
    assert!(ways.look(&mut c) && unheard(&ways, "nein"));
    c.plug(&[]);
    assert!(ways.look(&mut c) && unheard(&ways, "ja"));
    assert!(!ways.look(&mut c), "no news");
    c.plug(&[0x1b]);
    assert!(ways.look(&mut c) && unheard(&ways, "nein"));
}

/// A small computer: one socket for headphones, no loudspeakers. Whether anybody hears the card decides if the monitor plays.
#[test]
fn a_card_with_an_empty_socket_and_no_speakers_says_that_nobody_hears_it() {
    let one = |able: u32, config: u32| {
        Memory::of(&[
            (0x02, 0x41d, &[], 0, 0),
            (HEAD, 0x40_058d, &[0x02], able, config),
        ])
    };
    let says = |word: &str| format!("ausgang=kopfhoerer\neingang=\nausgang-leer={word}\n");
    let mut c = one(0x1c, PHONES);
    let mut ways = Ways::find(&mut c, STREAMS).unwrap();
    assert_eq!(ways.about(), says("ja"));
    assert_eq!(
        c.payload(HEAD, 0x708),
        0x81,
        "it says by itself when that changes"
    );
    c.plug(&[HEAD]);
    assert!(ways.look(&mut c));
    assert_eq!((ways.about(), c.heard()), (says("nein"), vec![HEAD]));
    c.plug(&[]);
    assert!(ways.look(&mut c) && ways.about() == says("ja"));
    // no answer: as it was
    c.patience = Some(0);
    assert!(!ways.look(&mut c) && ways.about() == says("ja"));
    // after a reset it is asked again
    c.patience = None;
    c.plug(&[HEAD]);
    ways.switch_on(&mut c, STREAMS);
    assert_eq!(ways.about(), says("nein"));
    // a socket that cannot tell, one of which the firmware says so, and a part of the computer itself: nobody knows
    for (able, config) in [(0x18, PHONES), (0x1c, PHONES | 1 << 8), (0x1c, 0x9021_1020)] {
        let ways = Ways::find(&mut one(able, config), STREAMS).unwrap();
        assert_eq!(
            ways.about(),
            "ausgang=kopfhoerer\neingang=\n",
            "{able:#x} {config:#x}"
        );
    }
}

/// The codec behind the display's plugs shows up at the same controller: it is no built-in card.
#[test]
fn the_displays_codec_is_not_the_built_in_card() {
    let display = |more: u32| {
        Memory::of(&[
            (0x02, 0x6611, &[], 0, 0),
            (0x04, 0x40_0781, &[0x02], 0x10 | more, 0x1856_0010),
        ])
    };
    assert!(
        Ways::find(&mut display(0), STREAMS).is_some(),
        "a digital output"
    );
    for plug in [1 << 7, 1 << 24, 1 << 7 | 1 << 24] {
        assert_eq!(Ways::find(&mut display(plug), STREAMS), None);
    }
}
