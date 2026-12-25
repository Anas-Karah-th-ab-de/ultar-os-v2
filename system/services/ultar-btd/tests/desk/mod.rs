//! One host on a simulated controller with the air around it: devices advertise, the controller
//! knows the filter accept list and, with the identity keys it was given, whose private address
//! it hears. A device can be paired: the other half of the security manager answers with real
//! crypto.
#![allow(dead_code)] // each test file uses its part

use ultar_btd::stack::bonds::{Bond, Bonds};
use ultar_btd::stack::crypto::{ah, resolves};
use ultar_btd::stack::hci::{op, Addr};
use ultar_btd::stack::host::{Config, Host, Up};
use ultar_btd::stack::smp::{Io, Out, Smp};

/// The address of a device with the identity key `irk` (big-endian) for the random part `r`.
pub fn private(irk: &[u8; 16], r: [u8; 3]) -> Addr {
    let r = [r[0] & 0x3f | 0x40, r[1], r[2]];
    let h = ah(irk, &r);
    Addr {
        bytes: [h[2], h[1], h[0], r[2], r[1], r[0]],
        random: true,
    }
}

/// A device in the course of its pairing: who it says it is once the link is encrypted.
pub struct Peer {
    pub smp: Smp,
    pub handle: u8,
    pub identity: Addr,
    pub irk: [u8; 16],
    frame: Vec<u8>,
}

impl Peer {
    /// It connects with the address `on_air` to the host with the address `host`.
    pub fn new(on_air: Addr, host: Addr, identity: Addr, irk: [u8; 16]) -> Peer {
        Peer {
            smp: Smp::new(false, Io::NoIo, on_air, host),
            handle: 0,
            identity,
            irk,
            frame: vec![],
        }
    }
}

/// The controller, the air around it and the host on it.
pub struct Desk {
    pub host: Host,
    now: u64,
    /// The accept list, the attempt that runs (`None` inside: whoever is in the list).
    pub list: Vec<Addr>,
    pub attempt: Option<Option<Addr>>,
    /// The identity keys (big-endian), whether the controller resolves addresses with them.
    pub keys: Vec<(Addr, [u8; 16])>,
    pub resolves: bool,
    /// The connection event with the identity (LE event mask, bit 9).
    enhanced: bool,
    /// Who advertises, who is connected (by handle), the status encryption ends with.
    air: Vec<Addr>,
    links: Vec<Option<Addr>>,
    pub key: u8,
    /// The commands it refuses (Command Disallowed).
    pub refuse: Vec<u16>,
    /// The devices ask for encryption themselves as soon as they are connected.
    pub eager: bool,
    pub peer: Option<Peer>,
    pub commands: Vec<u16>,
    pub ups: Vec<Up>,
}

pub fn event(code: u8, params: &[u8]) -> Vec<u8> {
    [&[0x04, code, params.len() as u8][..], params].concat()
}

fn read_addr(p: &[u8]) -> Addr {
    Addr {
        random: p[0] == 1,
        bytes: p[1..7].try_into().unwrap(),
    }
}

impl Desk {
    pub fn new(bonds: &[Bond]) -> Desk {
        Desk::start(bonds, &[])
    }

    /// With a controller that refuses some commands at first.
    pub fn start(bonds: &[Bond], refuse: &[u16]) -> Desk {
        let bonds = Bonds {
            list: bonds.to_vec(),
        };
        let mut desk = Desk {
            host: Host::new(Config::default(), bonds),
            now: 0,
            list: vec![],
            attempt: None,
            keys: vec![],
            resolves: false,
            enhanced: false,
            air: vec![],
            links: vec![],
            key: 0,
            refuse: refuse.to_vec(),
            eager: false,
            peer: None,
            commands: vec![],
            ups: vec![],
        };
        desk.later(0);
        assert!(desk.host.is_ready());
        desk
    }

    /// `ms` pass; everything that is to be said is said.
    pub fn later(&mut self, ms: u64) {
        self.now += ms;
        for _ in 0..200 {
            self.host.tick(self.now);
            let out = self.host.take_out();
            for p in &out {
                if p[0] == 2 {
                    self.data(p);
                    continue;
                }
                let opcode = u16::from_le_bytes([p[1], p[2]]);
                self.commands.push(opcode);
                for answer in self.controller(opcode, &p[4..]) {
                    self.host.packet(&answer);
                }
                if opcode == op::LE_START_ENCRYPTION {
                    self.identity(&p[16..32]);
                }
            }
            let there = self.meet();
            self.ups.extend(self.host.take_up());
            if out.is_empty() && !there {
                // (a time that has passed would keep the stack thread from sleeping, 4.2b)
                let due = self.host.next_due();
                assert!(due.is_none_or(|t| t > self.now), "{due:?} at {}", self.now);
                return;
            }
        }
        panic!("no rest");
    }

    /// Whom the controller takes the address on air for.
    fn who(&self, on_air: Addr) -> Addr {
        let mut keys = self.keys.iter().filter(|_| self.resolves);
        let known = keys.find(|k| resolves(&k.1, &on_air.bytes));
        known.map_or(on_air, |k| k.0)
    }

    /// Data for a device: the credit back, a whole SMP message to the other half of the pairing.
    fn data(&mut self, p: &[u8]) {
        let credit = event(0x13, &[1, p[1], p[2] & 0x0f, 1, 0]);
        self.host.packet(&credit);
        let Some(peer) = self.peer.as_mut() else {
            return;
        };
        if p[2] >> 4 & 3 != 1 {
            peer.frame.clear();
        }
        peer.frame.extend_from_slice(&p[5..]);
        let len = usize::from(peer.frame[0]);
        if peer.frame[2] == 6 && peer.frame.len() == 4 + len {
            let outs = peer.smp.pdu(&peer.frame[4..], true);
            self.says(outs);
        }
    }

    fn says(&mut self, outs: Vec<Out>) {
        for out in outs {
            match out {
                Out::Send(mut pdu) => {
                    if pdu[0] == 0x02 {
                        pdu[6] = 2; // it will say who it is (IdKey)
                    }
                    self.tell(&pdu);
                }
                Out::Ask(_) => {
                    let peer = self.peer.as_mut().unwrap();
                    let outs = peer.smp.answer(true);
                    self.says(outs);
                }
                _ => {}
            }
        }
    }

    fn tell(&mut self, pdu: &[u8]) {
        let (handle, n) = (self.peer.as_ref().unwrap().handle, pdu.len() as u8);
        let head = [2, handle, 0x20, n + 4, 0, n, 0, 6, 0];
        self.host.packet(&[&head[..], pdu].concat());
    }

    /// The link is encrypted with the key both halves made: the device says who it is.
    fn identity(&mut self, ltk: &[u8]) {
        let Some(peer) = self.peer.take() else {
            return;
        };
        assert_eq!(peer.smp.ltk().unwrap()[..], ltk[..], "the same key");
        let mut irk = peer.irk;
        irk.reverse();
        let who = [
            &[0x09, u8::from(peer.identity.random)][..],
            &peer.identity.bytes,
        ]
        .concat();
        self.peer = Some(peer);
        self.tell(&[&[0x08][..], &irk].concat());
        self.tell(&who);
        self.peer = None;
    }

    fn controller(&mut self, opcode: u16, p: &[u8]) -> Vec<Vec<u8>> {
        let o = opcode.to_le_bytes();
        let complete = |status: u8| event(0x0E, &[1, o[0], o[1], status]);
        let status = |status: u8| event(0x0F, &[status, 1, o[0], o[1]]);
        match opcode {
            op::LE_CREATE_CONNECTION if self.refuse.contains(&opcode) => vec![status(0x0C)],
            _ if self.refuse.contains(&opcode) => vec![complete(0x0C)],
            op::LE_SET_EVENT_MASK => {
                self.enhanced = p[1] & 2 != 0;
                vec![complete(0)]
            }
            op::LE_SET_ADDRESS_RESOLUTION => {
                assert!(self.attempt.is_none(), "not while it connects");
                self.resolves = p[0] == 1;
                vec![complete(0)]
            }
            op::LE_CLEAR_RESOLVING_LIST => {
                assert!(!self.resolves, "the keys are in use");
                self.keys.clear();
                vec![complete(0)]
            }
            op::LE_ADD_TO_RESOLVING_LIST => {
                let mut irk: [u8; 16] = p[7..23].try_into().unwrap();
                irk.reverse();
                assert_eq!(p[23..], [0; 16], "no key of ours");
                self.keys.push((read_addr(p), irk));
                vec![complete(0)]
            }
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
            op::LE_CREATE_CONNECTION if self.attempt.is_some() => vec![status(0x0C)],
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
            Some(one) => self.who(**a) == one,
            None => self.list.contains(&self.who(**a)),
        };
        let away = |a: &&Addr| !self.links.contains(&Some(**a));
        let Some(a) = self.air.iter().filter(away).find(fits).copied() else {
            return false;
        };
        self.attempt = None;
        let handle = self.links.len() as u8;
        self.links.push(Some(a));
        if let Some(peer) = self.peer.as_mut() {
            peer.handle = handle;
        }
        let id = self.who(a);
        let mut p = vec![if self.enhanced { 0x0A } else { 1 }, 0, handle, 0, 0];
        if self.enhanced {
            let resolved = id != a;
            p.push(u8::from(id.random) | u8::from(resolved) << 1);
            p.extend_from_slice(&id.bytes);
            p.extend_from_slice(&[0; 6]);
            p.extend_from_slice(if resolved { &a.bytes } else { &[0; 6] });
        } else {
            p.push(u8::from(a.random));
            p.extend_from_slice(&a.bytes);
        }
        p.extend_from_slice(&[0x18, 0, 0, 0, 0xF4, 1, 0]);
        self.host.packet(&event(0x3E, &p));
        if self.eager {
            let security_request = [2, handle, 0x20, 6, 0, 2, 0, 6, 0, 0x0B, 0x0D];
            self.host.packet(&security_request);
        }
        true
    }

    /// The device goes out of reach (or to sleep).
    pub fn goes(&mut self, a: Addr) {
        self.air.retain(|x| *x != a);
        if let Some(h) = self.links.iter().position(|l| *l == Some(a)) {
            self.links[h] = None;
            self.host.packet(&event(0x05, &[0, h as u8, 0, 0x08]));
        }
        self.later(0);
    }

    pub fn comes(&mut self, a: Addr) {
        self.air.push(a);
        self.later(0);
    }

    pub fn said(&self, opcode: u16) -> usize {
        self.commands.iter().filter(|c| **c == opcode).count()
    }

    pub fn waits_for(&self, who: &[Addr]) -> bool {
        self.attempt == Some(None) && self.list == who
    }
}
