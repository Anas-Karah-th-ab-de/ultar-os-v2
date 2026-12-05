//! A headset that speaks both BR/EDR and LE (the report: SteelSeries "Arctis Nova Pro
//! Wireless" on the Beelink test machine). What was found on the machine: one bond with it
//! made over LE – public identity address, an IRK, unauthenticated (Just Works), kind
//! `Other` – so it stood in the list as "paired" and gave no sound: found by its LE
//! advertisement, which names it and nothing else, it did not count as an audio device and
//! the refusal for audio devices never saw it.
//!
//! The name, the transport and the address type below are the ones of that bond. The
//! advertisement's Flags (0x1A) and the class of device (0x240404, audio / wearable
//! headset) are the usual ones of such a headset, not a capture from this one.

use ultar_btd::stack::bonds::{Bond, Bonds, Kind};
use ultar_btd::stack::hci::{adv, op, Addr};
use ultar_btd::stack::host::{Cmd, Config, Host, Refusal, Up};

const NAME: &str = "Arctis Nova Pro Wireless";
const HEADSET: [u8; 6] = [0x31, 0x42, 0x53, 0x4B, 0x9A, 0x28];
const CLASS: u32 = 0x24_0404;

fn evt(code: u8, params: &[u8]) -> Vec<u8> {
    [&[0x04, code, params.len() as u8][..], params].concat()
}

fn drain(h: &mut Host) -> Vec<u16> {
    let mut sent = Vec::new();
    for _ in 0..100 {
        let out = h.take_out();
        if out.is_empty() {
            break;
        }
        for p in out {
            let opcode = u16::from_le_bytes([p[1], p[2]]);
            sent.push(opcode);
            let slow = [op::INQUIRY, op::LE_CREATE_CONNECTION, op::CREATE_CONNECTION];
            if slow.contains(&opcode) {
                h.packet(&evt(0x0F, &[0, 1, p[1], p[2]]));
            } else if opcode == op::READ_BD_ADDR {
                h.packet(&evt(0x0E, &[1, p[1], p[2], 0, 1, 2, 3, 4, 5, 6]));
            } else {
                h.packet(&evt(0x0E, &[1, p[1], p[2], 0]));
            }
        }
    }
    sent
}

fn ready(bonds: Bonds) -> Host {
    let mut h = Host::new(Config::default(), bonds);
    drain(&mut h);
    assert!(h.is_ready());
    h
}

/// LE Advertising Report, ADV_IND: `random` address type, the given Flags, a complete name.
fn le_adv(a: [u8; 6], random: bool, flags: u8, name: &str) -> Vec<u8> {
    let mut data = vec![2, 0x01, flags, name.len() as u8 + 1, 0x09];
    data.extend_from_slice(name.as_bytes());
    let mut p = vec![0x02, 1, 0, u8::from(random)];
    p.extend_from_slice(&a);
    p.push(data.len() as u8);
    p.extend_from_slice(&data);
    p.push(-58i8 as u8);
    evt(0x3E, &p)
}

/// Extended Inquiry Result with a complete name and, if any, a list of 16-bit services.
fn eir(a: [u8; 6], class: u32, name: &str, services: &[u16]) -> Vec<u8> {
    let mut p = vec![1];
    p.extend_from_slice(&a);
    p.extend_from_slice(&[1, 0]);
    p.extend_from_slice(&class.to_le_bytes()[..3]);
    p.extend_from_slice(&[0x34, 0x12, -60i8 as u8]);
    p.push(name.len() as u8 + 1);
    p.push(0x09);
    p.extend_from_slice(name.as_bytes());
    if !services.is_empty() {
        p.push(services.len() as u8 * 2 + 1);
        p.push(0x03);
        for s in services {
            p.extend_from_slice(&s.to_le_bytes());
        }
    }
    p.resize(255, 0);
    evt(0x2F, &p)
}

#[test]
fn a_headset_found_by_its_le_advertisement_is_not_paired_over_le() {
    let mut h = ready(Bonds::default());
    let peer = Addr::public(HEADSET);
    h.command(Cmd::Scan(true)).unwrap();
    drain(&mut h);

    // the LE scan sees it first: a name, nothing about sound – but not "LE only"
    h.packet(&le_adv(HEADSET, false, 0x1A, NAME));
    let d = &h.devices[&peer];
    assert_eq!((d.name.as_str(), d.le, d.dual), (NAME, true, true));
    assert!(!d.usable(), "what it does is on BR/EDR");
    assert_eq!(h.command(Cmd::Pair(peer)), Err(Refusal::Unsupported));
    assert!(h.is_scanning(), "the refusal changes nothing");
    assert!(
        !drain(&mut h).contains(&op::LE_CREATE_CONNECTION),
        "no connection, so no bond that ends in nothing"
    );

    // the inquiry finds the same address: its class says what it is
    h.packet(&eir(HEADSET, CLASS, NAME, &[]));
    assert_eq!(h.devices.len(), 1, "one device, not two");
    assert_eq!(h.devices[&peer].kind(), Kind::Audio);
    assert_eq!(h.command(Cmd::Pair(peer)), Err(Refusal::Unsupported));
    let sent = drain(&mut h);
    assert!(!sent.contains(&op::CREATE_CONNECTION) && !sent.contains(&op::LE_CREATE_CONNECTION));
}

#[test]
fn the_bond_made_over_le_learns_that_it_is_a_headset() {
    // the bond as it lies on the test machine (keys made up)
    let bond = Bond {
        addr: Addr::public(HEADSET),
        le: true,
        key: [7; 16],
        key_type: 0,
        authenticated: false,
        irk: Some([9; 16]),
        name: NAME.into(),
        kind: Kind::Other,
    };
    let mut h = ready(Bonds { list: vec![bond] });
    let peer = Addr::public(HEADSET);
    h.command(Cmd::Scan(true)).unwrap();
    drain(&mut h);
    h.take_up();

    h.packet(&eir(HEADSET, CLASS, NAME, &[]));
    assert!(h.take_up().contains(&Up::BondsChanged), "saved");
    assert_eq!(h.bonds.list[0].kind, Kind::Audio);
    assert_eq!(h.command(Cmd::Connect(peer)), Err(Refusal::Unsupported));
    assert!(!drain(&mut h).contains(&op::LE_CREATE_CONNECTION));

    // seen again: nothing more to save; forgetting it still works
    h.packet(&eir(HEADSET, CLASS, NAME, &[]));
    assert!(!h.take_up().contains(&Up::BondsChanged));
    assert_eq!(h.command(Cmd::Forget(peer)), Ok(()));
    assert!(h.bonds.list.is_empty());

    // without a sighting the stored kind decides
    let stored = Bond {
        addr: peer,
        le: true,
        key: [7; 16],
        key_type: 0,
        authenticated: false,
        irk: None,
        name: NAME.into(),
        kind: Kind::Audio,
    };
    let mut h = ready(Bonds { list: vec![stored] });
    assert_eq!(h.command(Cmd::Connect(peer)), Err(Refusal::Unsupported));
}

#[test]
fn audio_services_make_an_audio_device_and_others_stay_what_they_were() {
    // audio sink, A/V remote control, hands-free in the extended inquiry result
    let a = adv(&[7, 0x03, 0x0B, 0x11, 0x0E, 0x11, 0x1E, 0x11]);
    assert!(a.audio && !a.hid && a.flags.is_none());
    // LE Audio announces itself in service data (published audio capabilities)
    assert!(adv(&[2, 0x01, 0x06, 4, 0x16, 0x50, 0x18, 0]).audio);
    let k = adv(&[2, 0x01, 0x05, 3, 0x03, 0x12, 0x18]);
    assert!(k.hid && !k.audio && k.flags == Some(0x05));

    let mut h = ready(Bonds::default());
    h.command(Cmd::Scan(true)).unwrap();
    drain(&mut h);
    let at = |last: u8| [last, 0, 0, 0, 0, 0x10];
    // a speaker whose class says nothing (0) but whose services do
    h.packet(&eir(at(1), 0, "Box", &[0x110B, 0x110E]));
    // a phone lists audio services too and stays a phone
    h.packet(&eir(at(2), 0x5a_020c, "Phone", &[0x110A, 0x111F]));
    // a keyboard on BR/EDR; an LE-only sensor (Flags 0x06: BR/EDR not supported)
    h.packet(&eir(at(3), 0x00_2540, "K380", &[]));
    h.packet(&le_adv(at(4), true, 0x06, "Sensor"));
    let kind = |h: &Host, last: u8| h.devices[&Addr::public(at(last))].kind();
    assert_eq!(kind(&h, 1), Kind::Audio);
    assert_eq!(kind(&h, 2), Kind::Phone);
    assert_eq!(kind(&h, 3), Kind::Keyboard);
    assert_eq!(
        h.command(Cmd::Pair(Addr::public(at(1)))),
        Err(Refusal::Unsupported)
    );
    let sensor = Addr {
        bytes: at(4),
        random: true,
    };
    assert!(h.devices[&sensor].usable() && !h.devices[&sensor].dual);
    assert_eq!(h.command(Cmd::Pair(sensor)), Ok(()), "LE only: as before");
    assert!(drain(&mut h).contains(&op::LE_CREATE_CONNECTION));
}
