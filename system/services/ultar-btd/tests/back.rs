//! 4.2a: a paired LE keyboard comes back by itself. One host on a simulated controller that knows
//! the filter accept list: a device that advertises is connected when the controller waits for
//! it, and only then.

use ultar_btd::stack::bonds::{Bond, Bonds, Kind};
use ultar_btd::stack::hci::{op, Addr};
use ultar_btd::stack::host::{Cmd, Config, Host, Up, SCAN_MS};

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

/// The controller, the air around it and the host on it.
struct Desk {
    host: Host,
    now: u64,
    /// The accept list, the attempt that runs (`None` inside: whoever is in the list).
    list: Vec<Addr>,
    attempt: Option<Option<Addr>>,
    /// Who advertises, who is connected (by handle), the status encryption ends with.
    air: Vec<Addr>,
    links: Vec<Option<Addr>>,
    key: u8,
    refuse: bool,
    /// The devices ask for encryption themselves as soon as they are connected.
    eager: bool,
    commands: Vec<u16>,
    ups: Vec<Up>,
}

fn event(code: u8, params: &[u8]) -> Vec<u8> {
    [&[0x04, code, params.len() as u8][..], params].concat()
}

fn read_addr(p: &[u8]) -> Addr {
    Addr {
        random: p[0] == 1,
        bytes: p[1..7].try_into().unwrap(),
    }
}

impl Desk {
    fn new(bonds: &[Bond]) -> Desk {
        let bonds = Bonds {
            list: bonds.to_vec(),
        };
        let mut desk = Desk {
            host: Host::new(Config::default(), bonds),
            now: 0,
            list: vec![],
            attempt: None,
            air: vec![],
            links: vec![],
            key: 0,
            refuse: false,
            eager: false,
            commands: vec![],
            ups: vec![],
        };
        desk.later(0);
        assert!(desk.host.is_ready());
        desk
    }

    /// `ms` pass; everything that is to be said is said.
    fn later(&mut self, ms: u64) {
        self.now += ms;
        for _ in 0..200 {
            self.host.tick(self.now);
            let out = self.host.take_out();
            for p in &out {
                let opcode = u16::from_le_bytes([p[1], p[2]]);
                self.commands.push(opcode);
                for answer in self.controller(opcode, &p[4..]) {
                    self.host.packet(&answer);
                }
            }
            let there = self.meet();
            self.ups.extend(self.host.take_up());
            if out.is_empty() && !there {
                return;
            }
        }
        panic!("no rest");
    }

    fn controller(&mut self, opcode: u16, p: &[u8]) -> Vec<Vec<u8>> {
        let o = opcode.to_le_bytes();
        let complete = |status: u8| event(0x0E, &[1, o[0], o[1], status]);
        let status = |status: u8| event(0x0F, &[status, 1, o[0], o[1]]);
        match opcode {
            op::READ_BD_ADDR => vec![event(0x0E, &[1, o[0], o[1], 0, 1, 2, 3, 4, 5, 6])],
            op::LE_CLEAR_ACCEPT_LIST => {
                assert!(self.attempt.is_none(), "the list is in use");
                self.list.clear();
                vec![complete(0)]
            }
            op::LE_ADD_TO_ACCEPT_LIST => {
                self.list.push(read_addr(p));
                vec![complete(0)]
            }
            op::LE_CREATE_CONNECTION if self.refuse || self.attempt.is_some() => vec![status(0x0C)],
            op::LE_CREATE_CONNECTION => {
                self.attempt = Some((p[4] == 0).then(|| read_addr(&p[5..])));
                vec![status(0)]
            }
            op::LE_CREATE_CONNECTION_CANCEL => match self.attempt.take() {
                Some(_) => vec![complete(0), event(0x3E, &[&[1, 2][..], &[0; 17]].concat())],
                None => vec![complete(0x0C)],
            },
            op::LE_START_ENCRYPTION => {
                let on = u8::from(self.key == 0);
                vec![status(0), event(0x08, &[self.key, p[0], p[1], on])]
            }
            op::DISCONNECT => {
                self.links[usize::from(p[0])] = None;
                vec![status(0), event(0x05, &[0, p[0], p[1], p[2]])]
            }
            op::INQUIRY => vec![status(0)],
            _ => vec![complete(0)],
        }
    }

    /// The attempt that runs meets a device it is for.
    fn meet(&mut self) -> bool {
        let Some(who) = self.attempt else {
            return false;
        };
        let fits = |a: &&Addr| match who {
            Some(one) => **a == one,
            None => self.list.contains(a),
        };
        let away = |a: &&Addr| !self.links.contains(&Some(**a));
        let Some(a) = self.air.iter().filter(away).find(fits).copied() else {
            return false;
        };
        self.attempt = None;
        let handle = self.links.len() as u8;
        self.links.push(Some(a));
        let mut p = vec![1, 0, handle, 0, 0, u8::from(a.random)];
        p.extend_from_slice(&a.bytes);
        p.extend_from_slice(&[0x18, 0, 0, 0, 0xF4, 1, 0]);
        self.host.packet(&event(0x3E, &p));
        if self.eager {
            let security_request = [2, handle, 0x20, 6, 0, 2, 0, 6, 0, 0x0B, 0x0D];
            self.host.packet(&security_request);
        }
        true
    }

    /// The device goes out of reach (or to sleep).
    fn goes(&mut self, a: Addr) {
        self.air.retain(|x| *x != a);
        if let Some(h) = self.links.iter().position(|l| *l == Some(a)) {
            self.links[h] = None;
            self.host.packet(&event(0x05, &[0, h as u8, 0, 0x08]));
        }
        self.later(0);
    }

    fn comes(&mut self, a: Addr) {
        self.air.push(a);
        self.later(0);
    }

    fn said(&self, opcode: u16) -> usize {
        self.commands.iter().filter(|c| **c == opcode).count()
    }

    fn waits_for(&self, who: &[Addr]) -> bool {
        self.attempt == Some(None) && self.list == who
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
    desk.refuse = true;
    desk.host.bonds.list = bonds.to_vec();
    desk.later(1);
    desk.later(100);
    let tried = desk.said(op::LE_CREATE_CONNECTION);
    assert_eq!(tried, 1, "not again at once");
    desk.refuse = false;
    desk.later(20_000);
    assert!(desk.waits_for(&[MOUSE]), "but later");
    let failed = |u: &Up| matches!(u, Up::Paired { reason, .. } if *reason != 0);
    assert!(
        !desk.ups.iter().any(failed),
        "the person hears nothing of it"
    );
}
