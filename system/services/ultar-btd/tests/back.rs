//! 4.2a: a paired LE keyboard comes back by itself. One host on a simulated controller that knows
//! the filter accept list: a device that advertises is connected when the controller waits for
//! it, and only then.

mod desk;

use desk::Desk;
use ultar_btd::stack::bonds::{Bond, Kind};
use ultar_btd::stack::hci::{op, Addr};
use ultar_btd::stack::host::{Cmd, Up, SCAN_MS};

const KEYBOARD: Addr = Addr {
    bytes: [1, 0, 0, 0, 0, 0xC0],
    random: true,
};
const MOUSE: Addr = Addr {
    bytes: [2, 0, 0, 0, 0, 0x10],
    random: false,
};

fn bond(addr: Addr, le: bool, kind: Kind) -> Bond {
    Bond {
        addr,
        le,
        key: [7; 16],
        key_type: 0,
        authenticated: true,
        irk: None,
        name: "device".into(),
        kind,
    }
}

#[test]
fn a_paired_keyboard_comes_back_after_a_restart_and_each_time_it_was_away() {
    let mut desk = Desk::new(&[bond(KEYBOARD, true, Kind::Keyboard)]);
    assert!(desk.waits_for(&[KEYBOARD]), "since the start");
    let said = desk.commands.len();
    desk.later(60_000);
    assert_eq!(desk.commands.len(), said, "waiting costs nothing");
    assert_eq!(desk.host.next_due(), None, "and nothing is due");
    desk.eager = true;
    for _ in 0..3 {
        desk.comes(KEYBOARD);
        assert!(desk.host.connected(&KEYBOARD) && desk.attempt.is_none());
        desk.goes(KEYBOARD);
        assert!(!desk.host.connected(&KEYBOARD) && desk.waits_for(&[KEYBOARD]));
    }
    assert_eq!(desk.said(op::LE_START_ENCRYPTION), 3, "asked for once each");
    // a second one is waited for while the first one is there
    desk.host.bonds.put(bond(MOUSE, true, Kind::Mouse));
    desk.comes(KEYBOARD);
    assert!(desk.waits_for(&[MOUSE]));
    desk.comes(MOUSE);
    assert_eq!(desk.host.connections(), 2);
}

#[test]
fn only_paired_le_input_devices_are_waited_for() {
    let desk = Desk::new(&[
        bond(KEYBOARD, false, Kind::Keyboard),
        bond(MOUSE, true, Kind::Audio),
    ]);
    assert!(desk.attempt.is_none() && desk.list.is_empty());
    let mut desk = Desk::new(&[bond(KEYBOARD, true, Kind::Keyboard)]);
    desk.comes(MOUSE);
    assert_eq!(desk.host.connections(), 0, "a stranger");
}

#[test]
fn what_the_person_asks_for_comes_first_and_the_wait_goes_on_after_it() {
    let bonds = [
        bond(KEYBOARD, true, Kind::Keyboard),
        bond(MOUSE, true, Kind::Mouse),
    ];
    let mut desk = Desk::new(&bonds);
    desk.host.command(Cmd::Scan(true)).unwrap();
    desk.later(1);
    assert!(desk.attempt.is_none() && desk.host.is_scanning());
    desk.later(SCAN_MS);
    assert!(desk.waits_for(&[KEYBOARD, MOUSE]));
    // a click on one: the attempt is for it alone, and the end of the wait is not its end
    desk.host.command(Cmd::Connect(MOUSE)).unwrap();
    desk.later(1);
    assert_eq!(desk.attempt, Some(Some(MOUSE)));
    desk.comes(MOUSE);
    assert!(desk.host.connected(&MOUSE) && desk.waits_for(&[KEYBOARD]));
}

#[test]
fn a_device_the_person_disconnected_stays_away_until_they_connect_it() {
    let mut desk = Desk::new(&[bond(KEYBOARD, true, Kind::Keyboard)]);
    desk.comes(KEYBOARD);
    desk.host.command(Cmd::Disconnect(KEYBOARD)).unwrap();
    desk.later(0);
    desk.later(60_000);
    assert!(!desk.host.connected(&KEYBOARD) && desk.attempt.is_none());
    desk.host.command(Cmd::Connect(KEYBOARD)).unwrap();
    desk.later(0);
    assert!(desk.host.connected(&KEYBOARD));
    desk.goes(KEYBOARD);
    assert!(desk.waits_for(&[KEYBOARD]), "welcome again");
}

#[test]
fn a_device_without_its_key_and_a_controller_that_refuses_do_not_run_in_circles() {
    let mut desk = Desk::new(&[bond(KEYBOARD, true, Kind::Keyboard)]);
    desk.key = 0x06;
    desk.comes(KEYBOARD);
    desk.later(60_000);
    assert!(!desk.host.connected(&KEYBOARD) && desk.attempt.is_none());
    assert_eq!(desk.said(op::LE_CREATE_CONNECTION), 1);
    let bonds = [bond(MOUSE, true, Kind::Mouse)];
    let mut desk = Desk::new(&[]);
    desk.refuse = vec![op::LE_CREATE_CONNECTION];
    desk.host.bonds.list = bonds.to_vec();
    desk.later(1);
    desk.later(100);
    let tried = desk.said(op::LE_CREATE_CONNECTION);
    assert_eq!(tried, 1, "not again at once");
    desk.refuse.clear();
    desk.later(20_000);
    assert!(desk.waits_for(&[MOUSE]), "but later");
    let failed = |u: &Up| matches!(u, Up::Paired { reason, .. } if *reason != 0);
    assert!(
        !desk.ups.iter().any(failed),
        "the person hears nothing of it"
    );
}
