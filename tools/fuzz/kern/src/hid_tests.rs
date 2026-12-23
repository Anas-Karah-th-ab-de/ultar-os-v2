//! The HID reader on the descriptor of a combined device: keyboard (report 1) and mouse (report 2) behind one
//! interface, as the ESP32-S3 of the device test builds it (`tools/bios-fern/hidbridge.ino`, TinyUSB's templates).

use crate::hid::{keyboard, parse};

const KEYS: [u8; 67] = [
    5, 1, 9, 6, 0xa1, 1, 0x85, 1, 5, 7, 0x19, 0xe0, 0x29, 0xe7, 0x15, 0, 0x25, 1, 0x95, 8, 0x75, 1,
    0x81, 2, 0x95, 1, 0x75, 8, 0x81, 1, 5, 8, 0x19, 1, 0x29, 5, 0x95, 5, 0x75, 1, 0x91, 2, 0x95, 1,
    0x75, 3, 0x91, 1, 5, 7, 0x19, 0, 0x2a, 0xff, 0, 0x15, 0, 0x26, 0xff, 0, 0x95, 6, 0x75, 8, 0x81,
    0, 0xc0,
];
const MOUSE: [u8; 79] = [
    5, 1, 9, 2, 0xa1, 1, 0x85, 2, 9, 1, 0xa1, 0, 5, 9, 0x19, 1, 0x29, 5, 0x15, 0, 0x25, 1, 0x95, 5,
    0x75, 1, 0x81, 2, 0x95, 1, 0x75, 3, 0x81, 1, 5, 1, 9, 0x30, 9, 0x31, 0x15, 0x81, 0x25, 0x7f,
    0x95, 2, 0x75, 8, 0x81, 6, 9, 0x38, 0x15, 0x81, 0x25, 0x7f, 0x95, 1, 0x75, 8, 0x81, 6, 5, 0x0c,
    0x0a, 0x38, 2, 0x15, 0x81, 0x25, 0x7f, 0x95, 1, 0x75, 8, 0x81, 6, 0xc0, 0xc0,
];

#[test]
fn keyboard_and_mouse_of_one_interface_are_told_apart() {
    let both = [&KEYS[..], &MOUSE[..]].concat();
    assert_eq!(keyboard(&both), Some(1));
    let l = parse(&both).expect("pointer");
    assert_eq!((l.id, l.x.abs, l.buttons.len()), (2, false, 3));
    // report 2 behind its id: left button, 5 to the right, 3 up, wheel 1 down
    let body = [1u8, 5, 0xfd, 0xff, 0];
    assert_eq!((l.x.read(&body), l.y.read(&body)), (5, -3));
    assert_eq!(l.wheel.map(|w| w.read(&body)), Some(-1));
    assert_eq!(l.buttons[0].read(&body) & 1, 1);
    // the order of the two does not matter
    let turned = [&MOUSE[..], &KEYS[..]].concat();
    assert_eq!(keyboard(&turned), Some(1));
    assert_eq!(parse(&turned).map(|l| l.id), Some(2));
}

#[test]
fn only_a_report_laid_out_as_the_boot_report_counts_as_keyboard() {
    assert_eq!(keyboard(&MOUSE), None);
    // a plain keyboard without report ids is read in boot protocol by the caller
    let mut plain = KEYS.to_vec();
    plain.drain(6..8);
    assert_eq!(keyboard(&plain), None);
    // no unused byte between modifiers and codes: another layout
    let mut packed = KEYS.to_vec();
    packed.drain(24..30);
    assert_eq!(keyboard(&packed), None);
    // cut inside an item, or counts no report can hold: nothing, no panic
    for n in 0..KEYS.len() {
        let _ = keyboard(&KEYS[..n]);
    }
    let huge = [
        0x85, 1, 0x05, 7, 0x77, 0xff, 0xff, 0xff, 0xff, 0x97, 2, 0, 0, 0, 0x81, 0,
    ];
    assert_eq!(keyboard(&huge), None);
}
