//! Report maps as BLE keyboards and mice serve them (rebuilt after the descriptors such devices
//! publish: a keyboard with consumer keys in report 3, a mouse with 12-bit axes and two wheels in
//! report 2, a bitmap keyboard without report ids) and broken ones.

use super::*;
use crate::stack::hid::{EV_KEY, EV_REL};

/// Keyboard (report 1: modifiers, reserved, six keys; LED output) and consumer keys (report 3).
pub(crate) fn keyboard() -> Vec<u8> {
    vec![
        0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x01, // keyboard, report 1
        0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81,
        0x02, // modifiers
        0x95, 0x01, 0x75, 0x08, 0x81, 0x01, // reserved
        0x95, 0x05, 0x75, 0x01, 0x05, 0x08, 0x19, 0x01, 0x29, 0x05, 0x91, 0x02, // LEDs
        0x95, 0x01, 0x75, 0x03, 0x91, 0x01, // LED padding
        0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x25, 0x65, 0x05, 0x07, 0x19, 0x00, 0x29, 0x65, 0x81,
        0x00, // six keys
        0xC0, //
        0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x03, // consumer, report 3
        0x15, 0x00, 0x26, 0xFF, 0x03, 0x19, 0x00, 0x2A, 0xFF, 0x03, 0x75, 0x10, 0x95, 0x01, 0x81,
        0x00, 0xC0,
    ]
}

/// Mouse, report 2: five buttons, padding, X/Y 12 bit signed, wheel, AC pan.
pub(crate) const MOUSE: [u8; 66] = [
    0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x85, 0x02, 0x09, 0x01, 0xA1, 0x00, //
    0x05, 0x09, 0x19, 0x01, 0x29, 0x05, 0x15, 0x00, 0x25, 0x01, 0x95, 0x05, 0x75, 0x01, 0x81,
    0x02, // buttons
    0x95, 0x01, 0x75, 0x03, 0x81, 0x01, // padding
    0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x16, 0x01, 0xF8, 0x26, 0xFF, 0x07, 0x75, 0x0C, 0x95, 0x02,
    0x81, 0x06, // X, Y
    0x09, 0x38, 0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x01, 0x81, 0x06, // wheel
    0xC0, 0xC0,
];

fn keys(e: &[InputEvent]) -> Vec<(u16, i32)> {
    e.iter()
        .filter(|e| e.kind == EV_KEY)
        .map(|e| (e.code, e.value))
        .collect()
}

#[test]
fn a_keyboard_with_consumer_keys() {
    let map = ReportMap::parse(&keyboard()).expect("map");
    assert_eq!(map.reports(), vec![1, 3]);
    assert_eq!(map.kinds(), (true, false));
    let mut r = Reports::new(map);
    // shift + a
    let (k, p) = r.report(1, &[0x02, 0, 0x04, 0, 0, 0, 0, 0]);
    assert_eq!(keys(&k), vec![(42, 1), (30, 1)]);
    assert!(p.is_empty());
    // a held, b added, shift released
    assert_eq!(
        keys(&r.report(1, &[0, 0, 0x04, 0x05, 0, 0, 0, 0]).0),
        vec![(42, 0), (48, 1)]
    );
    // volume up on report 3 does not release the letters of report 1
    assert_eq!(keys(&r.report(3, &[0xE9, 0x00]).0), vec![(115, 1)]);
    assert_eq!(keys(&r.report(3, &[0, 0]).0), vec![(115, 0)]);
    assert_eq!(keys(&r.report(1, &[0; 8]).0), vec![(30, 0), (48, 0)]);
    assert!(
        r.report(1, &[0; 8]).0.is_empty(),
        "nothing changes, nothing sent"
    );
    assert!(r.report(9, &[1, 2, 3]).0.is_empty(), "unknown report");
    // held keys go up when the device goes
    r.report(1, &[0, 0, 0x06, 0, 0, 0, 0, 0]);
    assert_eq!(keys(&r.release()), vec![(46, 0)]);
}

#[test]
fn a_mouse_with_twelve_bit_axes_and_two_wheels() {
    let mut m = MOUSE.to_vec();
    // AC pan (consumer 0x238) before the end of the collection
    let at = m.len() - 2;
    m.splice(
        at..at,
        [
            0x05, 0x0C, 0x0A, 0x38, 0x02, 0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x01, 0x81,
            0x06,
        ],
    );
    let map = ReportMap::parse(&m).expect("map");
    assert_eq!(map.kinds(), (false, true));
    let mut r = Reports::new(map);
    // button 1 and 4, X = -2 (0xFFE), Y = +3, wheel -1, pan +2
    let x: u32 = 0xFFE | 3 << 12;
    let report = [
        0b01001,
        x as u8,
        (x >> 8) as u8,
        (x >> 16) as u8,
        0xFF,
        0x02,
    ];
    let (k, p) = r.report(2, &report);
    assert!(k.is_empty(), "buttons are the pointer's");
    let ev: Vec<(u16, u16, i32)> = p.iter().map(|e| (e.kind, e.code, e.value)).collect();
    assert_eq!(
        ev,
        vec![
            (EV_KEY, 0x110, 1),
            (EV_KEY, 0x113, 1),
            (EV_REL, 0, -2),
            (EV_REL, 1, 3),
            (EV_REL, 8, -1),
            (EV_REL, 6, 2),
            (0, 0, 0)
        ]
    );
    // button 1 still down, 4 up, no motion
    let p = r.report(2, &[0b00001, 0, 0, 0, 0, 0]).1;
    assert_eq!(keys(&p), vec![(0x113, 0)]);
    assert!(
        r.report(2, &[0b00001, 0, 0, 0, 0, 0]).1.is_empty(),
        "held button: nothing new"
    );
}

#[test]
fn a_bitmap_keyboard_without_report_ids() {
    // modifiers, then one bit per key usage 0x04..=0x1D (a..z): an "N-key rollover" map
    let map = [
        0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25,
        0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02, 0x19, 0x04, 0x29, 0x1D, 0x95, 0x1A, 0x81, 0x02,
        0x95, 0x06, 0x81, 0x01, 0xC0,
    ];
    let mut r = Reports::new(ReportMap::parse(&map).expect("map"));
    // ctrl + a + c (bits 0 and 2 of the key bitmap)
    assert_eq!(
        keys(&r.report(0, &[0x01, 0b101, 0, 0, 0]).0),
        vec![(29, 1), (30, 1), (46, 1)]
    );
    assert_eq!(
        keys(&r.report(0, &[0, 0b100, 0, 0, 0]).0),
        vec![(29, 0), (30, 0)]
    );
}

#[test]
fn broken_maps_never_panic_and_stay_bounded() {
    for good in [keyboard(), MOUSE.to_vec()] {
        for cut in 0..good.len() {
            if let Some(m) = ReportMap::parse(&good[..cut]) {
                let mut r = Reports::new(m);
                let _ = r.report(1, &[0xff; 8]);
                let _ = r.report(2, &[0xff; 6]);
            }
        }
        let mut seed = 0x1234_5678u32;
        for _ in 0..20_000 {
            let mut bad = good.clone();
            for _ in 0..3 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let at = seed as usize % bad.len();
                bad[at] = (seed >> 8) as u8;
            }
            if let Some(m) = ReportMap::parse(&bad) {
                assert!(m.fields.len() <= MAX_FIELDS);
                for f in &m.fields {
                    assert!((1..=32).contains(&f.size));
                    assert!(f.at + u32::from(f.size) * u32::from(f.count) <= MAX_REPORT_BITS);
                    assert!(f.usages.len() <= MAX_USAGES);
                }
                let mut r = Reports::new(m);
                for id in 0..4 {
                    let _ = r.report(id, &[(seed >> 3) as u8; 16]);
                }
                let _ = r.release();
            }
        }
    }
}

#[test]
fn huge_counts_odd_sizes_and_odd_items_give_no_field() {
    // a report count of 2^32-1, a size of 0 and of 33: no map
    let huge = [
        0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x75, 0x01, 0x97, 0xff, 0xff, 0xff, 0xff, 0x81, 0x02,
    ];
    assert!(ReportMap::parse(&huge).is_none());
    let zero = [
        0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x75, 0x00, 0x95, 0x03, 0x81, 0x02,
    ];
    assert!(ReportMap::parse(&zero).is_none());
    let wide = [
        0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x75, 0x21, 0x95, 0x03, 0x81, 0x02,
    ];
    assert!(ReportMap::parse(&wide).is_none());
    // pushes without end, a long item, constant inputs only, outputs only
    let mut push = vec![0xA4; 1000];
    push.extend_from_slice(&MOUSE);
    assert!(
        ReportMap::parse(&push).is_none(),
        "beyond 512 bytes the map is not read"
    );
    let mut deep = vec![0xA4; 5];
    deep.extend_from_slice(&MOUSE);
    assert!(
        ReportMap::parse(&deep).is_none(),
        "more pushes than the stack holds"
    );
    let long = [
        0xFE, 0x02, 0x10, 0xAA, 0xBB, 0x05, 0x09, 0x09, 0x01, 0x75, 0x01, 0x95, 0x01, 0x81, 0x02,
    ];
    assert_eq!(ReportMap::parse(&long).unwrap().fields.len(), 1);
    let constant = [0x05, 0x09, 0x09, 0x01, 0x75, 0x01, 0x95, 0x01, 0x81, 0x01];
    assert!(ReportMap::parse(&constant).is_none());
    let output = [0x05, 0x08, 0x09, 0x01, 0x75, 0x01, 0x95, 0x01, 0x91, 0x02];
    assert!(ReportMap::parse(&output).is_none());
    assert!(ReportMap::parse(&[]).is_none());
    // report id 0 is not allowed
    assert!(ReportMap::parse(&[
        0x85, 0x00, 0x05, 0x09, 0x09, 0x01, 0x75, 0x01, 0x95, 0x01, 0x81, 0x02
    ])
    .is_none());
}
