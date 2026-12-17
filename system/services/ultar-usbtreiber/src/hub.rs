//! Hubs: where a device sits in the tree below a root port, what a hub says about itself and
//! about its ports (USB 2.0 chapter 11, USB 3.2 chapter 10). Everything a hub answers is a
//! device's word: the port count is bounded here, the depth of the tree too.

use crate::Interface;

/// Deepest hub below a root port whose ports are served.
pub const MAX_DEPTH: u32 = 5;
/// Most ports of one hub (a route names a port in four bits).
pub const MAX_PORTS: u32 = 15;

/// Hub class requests: to a port, from a port, to the hub, from the hub.
pub const TO_PORT: u8 = 0x23;
pub const FROM_PORT: u8 = 0xa3;
pub const TO_HUB: u8 = 0x20;
pub const FROM_HUB: u8 = 0xa0;
pub const GET_STATUS: u8 = 0;
pub const CLEAR_FEATURE: u8 = 1;
pub const SET_FEATURE: u8 = 3;
pub const GET_DESCRIPTOR: u8 = 6;
pub const SET_HUB_DEPTH: u8 = 12;
pub const PORT_RESET: u16 = 4;
pub const PORT_POWER: u16 = 8;
/// Port status bits: connected, enabled, in reset; change bit: connection.
pub const CONNECTED: u32 = 1;
pub const ENABLED: u32 = 2;
pub const IN_RESET: u32 = 1 << 4;
pub const C_CONNECTION: u32 = 1;

/// Change bits and the features that acknowledge them: connection, enable, reset and (USB 3 only)
/// warm reset, link state, configuration error.
const CHANGES: [(u32, u16); 6] = [(0, 16), (1, 17), (4, 20), (5, 29), (6, 25), (7, 26)];

/// The features that acknowledge the change bits set in `change` (a hub answers a feature it
/// does not know with a stall, so only those).
pub fn acknowledge(change: u32, ss: bool) -> impl Iterator<Item = u16> {
    CHANGES
        .into_iter()
        .filter(move |(bit, _)| change & (1 << bit) != 0 && (ss || *bit < 5))
        .map(|(_, feature)| feature)
}

/// Splits the four bytes a port answers to `GET_STATUS` into status and change.
pub fn port_status(b: [u8; 4]) -> (u32, u32) {
    let v = u32::from_le_bytes(b);
    (v & 0xffff, v >> 16)
}

/// Speed of the device at a hub port in the controller's numbers (1 full, 2 low, 3 high, 4 super).
pub fn port_speed(status: u32, hub_ss: bool) -> u32 {
    if hub_ss {
        4
    } else if status & (1 << 9) != 0 {
        2
    } else if status & (1 << 10) != 0 {
        3
    } else {
        1
    }
}

/// Where a device sits: root port, route (four bits per hub level), depth, and the translator
/// (slot and port of the high-speed hub) a low- or full-speed device talks through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub root: u32,
    pub route: u32,
    pub depth: u32,
    pub tt_slot: u32,
    pub tt_port: u32,
}

impl Place {
    pub fn root(port: u32) -> Place {
        Place {
            root: port,
            ..Place::default()
        }
    }

    /// The place at port `p` of the hub that sits here; `None` beyond the depth or port bound.
    pub fn child(&self, p: u32) -> Option<Place> {
        if self.depth >= MAX_DEPTH || !(1..=MAX_PORTS).contains(&p) {
            return None;
        }
        Some(Place {
            route: self.route | p << (4 * self.depth),
            depth: self.depth + 1,
            ..*self
        })
    }

    /// The same spot in the tree (the translator does not count).
    pub fn same_spot(&self, o: &Place) -> bool {
        (self.root, self.route, self.depth) == (o.root, o.route, o.depth)
    }

    /// Whether this place is `o` or lies behind it.
    pub fn below(&self, o: &Place) -> bool {
        let mask = (1u32 << (4 * o.depth.min(MAX_DEPTH))) - 1;
        self.root == o.root && self.depth >= o.depth && self.route & mask == o.route
    }

    /// `3.1.4`: root port, then the port at every hub.
    pub fn name(&self) -> String {
        let mut s = self.root.to_string();
        for i in 0..self.depth.min(MAX_DEPTH) {
            s += &format!(".{}", (self.route >> (4 * i)) & 0xf);
        }
        s
    }
}

/// What a hub descriptor says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HubInfo {
    pub ports: u32,
    /// Think time of its translator (slot context field).
    pub think: u32,
    /// Time its ports need after power.
    pub power_ms: u64,
}

/// Reads a hub descriptor (type 0x29, USB 3: 0x2a); `None` if it is not one or names no port.
/// More ports than a route can name are not served.
pub fn descriptor(d: &[u8], ss: bool) -> Option<HubInfo> {
    let d = d.get(..7)?;
    if d[1] != if ss { 0x2a } else { 0x29 } || d[2] == 0 {
        return None;
    }
    let chars = u16::from_le_bytes([d[3], d[4]]) as u32;
    Some(HubInfo {
        ports: (d[2] as u32).min(MAX_PORTS),
        think: if ss { 0 } else { (chars >> 5) & 3 },
        power_ms: d[5] as u64 * 2,
    })
}

/// The hub interface of a device with its status endpoint `(address, packet, interval)`.
pub fn interface(ifs: &[Interface]) -> Option<(u8, u16, u8)> {
    let i = ifs.iter().find(|i| i.class == 9)?;
    let &(addr, _, packet, interval) = i
        .eps
        .iter()
        .find(|e| e.0 & 0x80 != 0 && e.1 & 3 == 3 && e.0 & 0xf != 0)?;
    Some((addr, packet.clamp(1, 64), interval))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_nest_and_stay_bounded() {
        let hub = Place::root(3);
        let a = hub.child(2).unwrap();
        let b = a.child(15).unwrap();
        assert_eq!((a.route, a.depth, b.route, b.depth), (0x2, 1, 0xf2, 2));
        assert_eq!(
            (hub.name(), b.name()),
            ("3".to_owned(), "3.2.15".to_owned())
        );
        assert!(b.below(&a) && b.below(&hub) && a.below(&a) && !a.below(&b));
        assert!(!hub.child(1).unwrap().below(&a) && !Place::root(4).below(&hub));
        assert!(hub.child(0).is_none() && hub.child(16).is_none());
        let mut deep = hub;
        for _ in 0..MAX_DEPTH {
            deep = deep.child(1).unwrap();
        }
        assert!(deep.child(1).is_none());
        // the translator does not make another spot
        let tt = Place {
            tt_slot: 7,
            tt_port: 2,
            ..a
        };
        assert!(tt.same_spot(&a) && !tt.same_spot(&b));
    }

    #[test]
    fn descriptor_is_checked() {
        let d = [9, 0x29, 4, 0x69, 0, 50, 0, 0, 0xff];
        assert_eq!(
            descriptor(&d, false),
            Some(HubInfo {
                ports: 4,
                think: 3,
                power_ms: 100
            })
        );
        assert_eq!(descriptor(&d, true), None);
        assert_eq!(descriptor(&d[..6], false), None);
        assert_eq!(descriptor(&[9, 0x29, 0, 0, 0, 0, 0], false), None);
        // a hub that claims 255 ports gets the ports a route can name
        assert_eq!(
            descriptor(&[9, 0x29, 255, 0, 0, 0, 0], false)
                .unwrap()
                .ports,
            MAX_PORTS
        );
        assert_eq!(
            descriptor(&[12, 0x2a, 4, 0x60, 0, 10, 0], true)
                .unwrap()
                .think,
            0
        );
    }

    #[test]
    fn port_words() {
        assert_eq!(port_status([0x03, 0x05, 0x11, 0x00]), (0x0503, 0x0011));
        assert_eq!(port_speed(1 << 9, false), 2);
        assert_eq!(port_speed(1 << 10, false), 3);
        assert_eq!(port_speed(0, false), 1);
        assert_eq!(port_speed(1 << 9, true), 4);
        assert_eq!(
            acknowledge(0b1001_0001, false).collect::<Vec<_>>(),
            vec![16, 20]
        );
        assert_eq!(
            acknowledge(0b1001_0001, true).collect::<Vec<_>>(),
            vec![16, 20, 26]
        );
        let ifs = [Interface {
            number: 0,
            class: 9,
            sub: 0,
            proto: 0,
            eps: vec![(0x81, 3, 2, 12)],
        }];
        assert_eq!(interface(&ifs), Some((0x81, 2, 12)));
        assert_eq!(
            interface(&[Interface {
                eps: vec![(0x01, 3, 2, 12)],
                ..ifs[0].clone()
            }]),
            None
        );
    }
}
