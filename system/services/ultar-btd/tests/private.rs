//! 4.2a: devices that change their address (resolvable private addresses). One gives its identity
//! key when it is paired; from then on it is the same device under every address it takes, for the
//! list, a click, "Remove" and when it comes back by itself.

mod desk;

use desk::{event, private, Desk, Peer};
use ultar_btd::stack::bonds::{Bond, Kind};
use ultar_btd::stack::hci::{op, Addr};
use ultar_btd::stack::host::{Cmd, Up, CONNECT_MS};
use ultar_btd::stack::smp::Ask;

const IDENTITY: Addr = Addr {
    bytes: [1, 0, 0, 0, 0, 0xC0],
    random: true,
};
/// The sample of the specification (Core Vol 3 Part H, Appendix D.7): key and address.
const IRK: [u8; 16] = [
    0xec, 0x02, 0x34, 0xa3, 0x57, 0xc8, 0xad, 0x05, 0x34, 0x10, 0x10, 0xa6, 0x0a, 0x39, 0x7d, 0x9b,
];
const SAMPLE: Addr = Addr {
    bytes: [0xaa, 0xfb, 0x0d, 0x94, 0x81, 0x70],
    random: true,
};

fn bond(irk: Option<[u8; 16]>) -> Bond {
    Bond {
        addr: IDENTITY,
        le: true,
        key: [7; 16],
        key_type: 0,
        authenticated: true,
        irk,
        name: "Keys".into(),
        kind: Kind::Keyboard,
    }
}

/// An advertisement of a keyboard; `kind`: what the controller says of the address.
fn advertises(kind: u8, a: Addr) -> Vec<u8> {
    let data = [2, 1, 6, 3, 3, 0x12, 0x18, 5, 9, b'K', b'e', b'y', b's'];
    let head = [&[2, 1, 0, kind][..], &a.bytes, &[data.len() as u8]].concat();
    event(0x3E, &[&head[..], &data, &[0xC4]].concat())
}

/// The person picks the keyboard that has the address `on_air` and is asked: the question.
fn asked(desk: &mut Desk, on_air: Addr) -> u32 {
    desk.host.command(Cmd::Scan(true)).unwrap();
    desk.later(1);
    desk.host.packet(&advertises(1, on_air));
    desk.peer = Some(Peer::new(on_air, desk.host.addr, IDENTITY, IRK));
    desk.host.command(Cmd::Pair(on_air)).unwrap();
    desk.comes(on_air);
    let token = desk.ups.iter().find_map(|u| match u {
        Up::Ask { token, ask, .. } => (*ask == Ask::Consent).then_some(*token),
        _ => None,
    });
    token.expect("the person is asked")
}

/// Pairs with the keyboard that has the address `on_air`.
fn pair(desk: &mut Desk, on_air: Addr) {
    let (token, accept) = (asked(desk, on_air), true);
    desk.host.command(Cmd::Answer { token, accept }).unwrap();
    desk.later(0);
}

/// 4.2b: while the question stands the stack sleeps. Until 25.12.2026 the time an attempt to
/// connect has (15 s) stayed due after the device had long been there, and the thread ran without
/// a pause.
#[test]
fn a_person_who_takes_their_time_is_waited_for_asleep() {
    let mut desk = Desk::new(&[]);
    let (token, accept) = (asked(&mut desk, IDENTITY), true);
    desk.later(CONNECT_MS + 1);
    desk.later(20_000);
    desk.host.command(Cmd::Answer { token, accept }).unwrap();
    desk.later(0);
    assert_eq!(desk.host.bonds.list.len(), 1, "it is paired all the same");
}

#[test]
fn a_device_paired_under_its_own_address_is_known_when_it_changes_it_later() {
    let mut desk = Desk::new(&[]);
    pair(&mut desk, IDENTITY);
    assert_eq!(desk.keys, [(IDENTITY, IRK)]);
    desk.goes(IDENTITY);
    for next in [private(&IRK, [1, 2, 3]), IDENTITY, private(&IRK, [4, 5, 6])] {
        desk.comes(next);
        assert!(desk.host.connected(&IDENTITY), "{next:?}");
        desk.goes(next);
    }
}

#[test]
fn a_device_paired_under_a_private_address_is_known_under_the_next_ones() {
    let mut desk = Desk::new(&[]);
    let told = |desk: &Desk| desk.said(op::LE_SET_ADDRESS_RESOLUTION);
    assert_eq!(told(&desk), 0, "nothing to resolve, nothing said");
    pair(&mut desk, SAMPLE);
    let bond = desk.host.bonds.list.first().expect("paired").clone();
    assert_eq!((bond.addr, bond.irk), (IDENTITY, Some(IRK)));
    assert!(desk.host.connected(&IDENTITY));
    assert_eq!(desk.keys, [(IDENTITY, IRK)], "the controller knows it too");

    // it goes, takes other addresses and is there again each time, without a click
    desk.goes(SAMPLE);
    for r in [[1, 2, 3], [0xff, 0, 9]] {
        let next = private(&IRK, r);
        assert!(desk.waits_for(&[IDENTITY]) && next != SAMPLE);
        desk.comes(next);
        assert!(desk.host.connected(&IDENTITY), "{next:?}");
        desk.goes(next);
    }
    // disconnected by the person it stays away; a click reaches it under its next address
    let next = private(&IRK, [4, 4, 4]);
    desk.comes(next);
    desk.host.command(Cmd::Disconnect(IDENTITY)).unwrap();
    desk.later(60_000);
    assert!(!desk.host.connected(&IDENTITY));
    desk.host.command(Cmd::Connect(IDENTITY)).unwrap();
    desk.later(0);
    assert!(desk.host.connected(&IDENTITY));
    assert_eq!(told(&desk), 2, "off and on once, the keys are the same");
}

#[test]
fn the_list_shows_it_once_and_after_remove_its_key_is_gone() {
    let mut desk = Desk::new(&[bond(Some(IRK))]);
    assert!(desk.resolves && desk.waits_for(&[IDENTITY]));
    desk.host.command(Cmd::Scan(true)).unwrap();
    desk.later(1);
    // the controller names the identity (address type 3), one that cannot resolve the address
    desk.host.packet(&advertises(3, IDENTITY));
    desk.host.packet(&advertises(1, SAMPLE));
    let known = |a: &Addr| desk.host.bonds.find(a).map(|b| b.addr);
    let mut found = desk.host.devices.keys();
    assert!(found.all(|a| known(a) == Some(IDENTITY)));
    desk.host.command(Cmd::Scan(false)).unwrap();
    desk.later(1);

    desk.host.command(Cmd::Forget(IDENTITY)).unwrap();
    desk.later(0);
    assert!(desk.keys.is_empty() && !desk.resolves && desk.attempt.is_none());
    let left = desk.host.devices.contains_key(&IDENTITY);
    assert!(!left, "nobody finds it under this address any more");
    desk.comes(private(&IRK, [1, 2, 3]));
    assert_eq!(desk.host.connections(), 0, "a stranger again");
}

#[test]
fn a_foreign_key_does_not_fit_and_a_busy_controller_hears_the_keys_later() {
    let mut desk = Desk::new(&[bond(Some(IRK))]);
    desk.comes(private(&[9; 16], [1, 2, 3]));
    assert_eq!(desk.host.connections(), 0, "somebody else's keyboard");
    let busy = [op::LE_SET_ADDRESS_RESOLUTION, op::LE_CLEAR_RESOLVING_LIST];
    let mut desk = Desk::start(&[bond(Some(IRK))], &busy);
    let said = desk.said(op::LE_CLEAR_RESOLVING_LIST);
    desk.later(1);
    assert_eq!(desk.said(op::LE_CLEAR_RESOLVING_LIST), said, "not at once");
    assert!(!desk.resolves);
    desk.refuse.clear();
    desk.later(20_000);
    assert!(desk.resolves && desk.waits_for(&[IDENTITY]));
}
