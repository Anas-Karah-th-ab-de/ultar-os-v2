//! Tests of the class 2.0 reading: a USB-C headset as it describes itself, clocks behind selectors
//! and multipliers, RANGE answers, broken descriptors.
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
    // the 24-bit setting is read too (3-byte subslots)
    assert_eq!(s.len(), 3);
    let clock = Clock {
        ac_iface: 0,
        id: 0x29,
        programmable: true,
        selector: None,
    };
    assert_eq!(
        (
            s[0].iface,
            s[0].alt,
            s[0].ep,
            s[0].channels,
            s[0].clock,
            s[0].subslot
        ),
        (1, 1, 0x01, 2, clock, 2)
    );
    assert_eq!((s[1].iface, s[1].alt, s[1].subslot), (1, 2, 3));
    assert_eq!((s[2].iface, s[2].ep, s[2].channels), (2, 0x81, 1));
    assert!(
        s.iter().all(|x| x.feedback.is_none()),
        "adaptive: no feedback endpoint"
    );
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

/// An asynchronous USB DAC of class 2.0 (the descriptors of common XMOS-based DACs, from
/// `lsusb -v`): one clock, output only, 32 bit in 4-byte subslots at alt 1 and 24 bit at alt 2,
/// the data endpoint asynchronous (attributes 0x05) with a feedback endpoint 0x81 (0x11, 4 bytes).
fn async_dac() -> Vec<u8> {
    let mut cd = vec![9, 2, 0, 0, 2, 1, 0, 0x80, 50];
    cd.extend(iface(0, 0, 0, SUB_CONTROL));
    cd.extend_from_slice(&[9, DT_CS_INTERFACE, 0x01, 0, 2, 8, 0, 0, 0]);
    cd.extend(clock_source(0x29, 0b0000_0111));
    cd.extend(input_terminal(1, 0x29));
    cd.extend(iface(1, 0, 0, SUB_STREAMING));
    for (alt, subslot, bits) in [(1u8, 4u8, 32u8), (2, 4, 24)] {
        let mut a = iface(1, alt, 2, SUB_STREAMING);
        a.extend(general(1, FORMAT_PCM_BIT, 2));
        a.extend(format(subslot, bits));
        a.extend(endpoint(0x01, 0x05, 1024, 1));
        a.extend(endpoint(0x81, 0x11, 4, 4));
        cd.extend(a);
    }
    cd
}

#[test]
fn an_asynchronous_dac_with_wide_samples_and_its_feedback_endpoint() {
    let s = streams(&async_dac());
    assert_eq!(s.len(), 2);
    assert!(s
        .iter()
        .all(|x| x.subslot == 4 && x.feedback == Some((0x81, 4, 4))));
    let l = layout_with(&async_dac(), |_| Some(ranges(&[(44_100, 192_000, 0)]))).unwrap();
    let play = l.play.unwrap();
    assert!(l.record.is_none());
    assert_eq!(
        (play.rate, play.alt.frame(), play.alt.subslot),
        (48_000, 8, 4)
    );
    assert_eq!(play.alt.feedback, Some((0x81, 4, 4)));
    // gegenprobe: 20 bit in 3 bytes and 16 bit in 4 bytes are not taken
    for (subslot, bits) in [(3u8, 20u8), (4, 16), (1, 8)] {
        let mut cd = async_dac();
        let at = cd
            .windows(3)
            .position(|w| w == [6, DT_CS_INTERFACE, AS_FORMAT_TYPE])
            .unwrap();
        cd[at + 4] = subslot;
        cd[at + 5] = bits;
        assert_eq!(streams(&cd).len(), 1, "{subslot} bytes, {bits} bit");
    }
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
