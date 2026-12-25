//! What the USB host controller driver computes without the controller: transfer request blocks,
//! the checks on what the controller and the devices report, descriptors, and the reports of boot
//! keyboards and mice as input events. `main.rs` and `xhci.rs` do the register and memory work.
//!
//! Everything here takes data an attacker controls (a device's descriptors and reports, the
//! controller's events) and is total: no index beyond a checked length, no panic.

#![forbid(unsafe_code)]

/// Transfer request blocks: types and the words of the ones this driver queues.
pub mod trb {
    pub const NORMAL: u32 = 1;
    pub const SETUP: u32 = 2;
    pub const DATA: u32 = 3;
    pub const STATUS: u32 = 4;
    pub const LINK: u32 = 6;
    pub const ENABLE_SLOT: u32 = 9;
    pub const DISABLE_SLOT: u32 = 10;
    pub const ADDRESS: u32 = 11;
    pub const CONFIG_EP: u32 = 12;
    pub const EVAL_CTX: u32 = 13;
    pub const STOP_EP: u32 = 15;
    pub const EV_TRANSFER: u32 = 32;
    pub const NOOP_COMMAND: u32 = 23;
    pub const EV_COMMAND: u32 = 33;
    pub const EV_PORT: u32 = 34;
    /// Entries of every ring (one page of 16-byte blocks; the last one links back).
    pub const RING: usize = 256;

    /// The setup stage of a control transfer: `(parameter, status, control)`.
    pub fn setup(rt: u8, req: u8, value: u16, index: u16, len: u16) -> (u64, u32, u32) {
        let p = rt as u64
            | (req as u64) << 8
            | (value as u64) << 16
            | (index as u64) << 32
            | (len as u64) << 48;
        let input = rt & 0x80 != 0;
        let trt = if len == 0 {
            0
        } else if input {
            3
        } else {
            2
        };
        (p, 8, SETUP << 10 | 1 << 6 | trt << 16)
    }

    /// The data stage (`buf`: device address of the buffer).
    pub fn data(buf: u64, len: u16, input: bool) -> (u64, u32, u32) {
        (
            buf,
            len as u32,
            DATA << 10 | if input { 1 << 16 } else { 0 },
        )
    }

    /// The status stage (interrupt on completion; direction opposite to the data).
    pub fn status(len: u16, input: bool) -> (u64, u32, u32) {
        (
            0,
            0,
            STATUS << 10 | 1 << 5 | if len == 0 || !input { 1 << 16 } else { 0 },
        )
    }

    /// One buffer on an interrupt or bulk endpoint: interrupt on completion and on a short packet.
    pub fn normal(buf: u64, len: u32) -> (u64, u32, u32) {
        (buf, len, NORMAL << 10 | 1 << 5 | 1 << 2)
    }
}

/// Where the next block of a ring goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RingPos {
    pub idx: usize,
    pub cycle: u32,
}

impl Default for RingPos {
    fn default() -> RingPos {
        RingPos { idx: 0, cycle: 1 }
    }
}

impl RingPos {
    /// Takes the next entry: `(index, cycle bit to write, whether the link block follows now)`.
    /// With the link block written (same cycle, toggle bit) the ring starts over with the other cycle.
    pub fn take(&mut self) -> (usize, u32, bool) {
        let at = (self.idx.min(trb::RING - 2), self.cycle);
        self.idx = at.0 + 1;
        let link = self.idx == trb::RING - 1;
        if link {
            self.idx = 0;
            self.cycle ^= 1;
        }
        (at.0, at.1, link)
    }
}

/// An event the controller reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub param: u64,
    pub status: u32,
    pub control: u32,
}

impl Event {
    pub fn typ(&self) -> u32 {
        (self.control >> 10) & 0x3f
    }
    /// Completion code (1 = success, 13 = short packet, 6 = stall).
    pub fn code(&self) -> u32 {
        self.status >> 24
    }
    pub fn slot(&self) -> u32 {
        self.control >> 24
    }
    /// Endpoint as device context index.
    pub fn ep(&self) -> u32 {
        (self.control >> 16) & 0x1f
    }
    /// Bytes not transferred.
    pub fn left(&self) -> u32 {
        self.status & 0xff_ffff
    }
    /// The port of a port status change event.
    pub fn port(&self) -> u32 {
        (self.param >> 24) as u32 & 0xff
    }
    pub fn ok(&self) -> bool {
        matches!(self.code(), 1 | 13)
    }

    /// Whether the driver looks at the event at all: a known type, and for transfers and commands a
    /// slot the controller has (`max_slots`) – what the kernel's `ultar_ringe::xhci::gueltig` asks.
    pub fn valid(&self, max_slots: u32, ports: u32) -> bool {
        match self.typ() {
            trb::EV_TRANSFER => {
                (1..=max_slots).contains(&self.slot()) && (1..=31).contains(&self.ep())
            }
            trb::EV_COMMAND => self.slot() <= max_slots,
            trb::EV_PORT => (1..=ports).contains(&self.port()),
            _ => false,
        }
    }
}

/// What a port's status and control register says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Port {
    pub connected: bool,
    pub enabled: bool,
    /// 1 full, 2 low, 3 high, 4 and above super speed.
    pub speed: u32,
}

/// Decodes `PORTSC`.
pub fn port(sc: u32) -> Port {
    Port {
        connected: sc & 1 != 0,
        enabled: sc & 2 != 0,
        speed: (sc >> 10) & 0xf,
    }
}

/// `PORTSC` with only the bits that are kept on a write (power, indicators, wake) – never the
/// enable bit (writing 1 disables the port) and no change bit (writing 1 clears it).
pub fn port_keep(sc: u32) -> u32 {
    sc & 0x0e00_c3e0 & !(1 << 1) & !(0x7f << 17)
}

/// Largest packet of endpoint 0 before the device said so.
pub fn ep0_packet(speed: u32) -> u32 {
    match speed {
        1 | 2 => 8,
        3 => 64,
        _ => 512,
    }
}

/// Interval field of an interrupt endpoint's context from `bInterval` (in 125-µs steps as 2^n).
pub fn interval(speed: u32, b_interval: u8) -> u32 {
    let units = if speed <= 2 {
        (b_interval.max(1) as u32) * 8
    } else {
        1 << (b_interval.clamp(1, 16) - 1)
    };
    31 - units.max(1).leading_zeros()
}

/// Interval field of an isochronous endpoint's context from `bInterval` (2^(n-1) frames at full
/// speed, microframes at high speed; the field counts 125-µs steps as 2^n).
pub fn iso_interval(speed: u32, b_interval: u8) -> u32 {
    (b_interval.clamp(1, 16) as u32 - 1) + if speed <= 2 { 3 } else { 0 }
}

/// An interface of a configuration with its endpoints `(address, attributes, packet, interval)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interface {
    pub number: u8,
    pub class: u8,
    pub sub: u8,
    pub proto: u8,
    pub eps: Vec<(u8, u8, u16, u8)>,
}

/// Most interfaces and endpoints taken from one configuration.
pub const MAX_INTERFACES: usize = 16;
const MAX_ENDPOINTS: usize = 8;

/// The interfaces of a configuration descriptor (alternate settings other than 0 are skipped).
pub fn interfaces(cd: &[u8]) -> Vec<Interface> {
    let mut out: Vec<Interface> = Vec::new();
    let mut o = 0;
    let mut skip = false;
    while let Some(&[len, kind]) = cd.get(o..o + 2).and_then(|h| <&[u8; 2]>::try_from(h).ok()) {
        let l = len as usize;
        let Some(d) = cd.get(o..o + l).filter(|_| l >= 2) else {
            break;
        };
        match kind {
            4 if l >= 9 => {
                skip = d[3] != 0 || out.len() >= MAX_INTERFACES;
                if !skip {
                    out.push(Interface {
                        number: d[2],
                        class: d[5],
                        sub: d[6],
                        proto: d[7],
                        eps: Vec::new(),
                    });
                }
            }
            5 if l >= 7 && !skip => {
                if let Some(i) = out.last_mut().filter(|i| i.eps.len() < MAX_ENDPOINTS) {
                    i.eps
                        .push((d[2], d[3], u16::from_le_bytes([d[4], d[5]]) & 0x7ff, d[6]));
                }
            }
            _ => {}
        }
        o += l;
    }
    out
}

/// What kind of boot device an interface is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boot {
    Keyboard,
    Mouse,
}

/// The boot device of an interface with its interrupt-IN endpoint `(address, packet, interval)`.
pub fn boot_device(i: &Interface) -> Option<(Boot, u8, u16, u8)> {
    let kind = match (i.class, i.sub, i.proto) {
        (3, 1, 1) => Boot::Keyboard,
        (3, 1, 2) => Boot::Mouse,
        _ => return None,
    };
    let &(addr, _, packet, interval) = i
        .eps
        .iter()
        .find(|e| e.0 & 0x80 != 0 && e.1 & 3 == 3 && e.0 & 0xf != 0)?;
    Some((kind, addr, packet.clamp(1, 64), interval))
}

pub mod bot;
pub mod ecm;
pub mod hci;
pub mod hid;
pub mod hub;
pub mod input;
pub mod rndis;
/// The rules for cameras, shared with the kernel's driver.
pub use ultar_uvc as uvc;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_links_back_before_the_last_entry() {
        let mut r = RingPos::default();
        for i in 0..trb::RING - 2 {
            assert_eq!(r.take(), (i, 1, false));
        }
        assert_eq!(r.take(), (trb::RING - 2, 1, true));
        assert_eq!(r.take(), (0, 0, false));
        // a position from nowhere stays inside the ring
        let mut wild = RingPos {
            idx: usize::MAX,
            cycle: 1,
        };
        assert!(wild.take().0 < trb::RING - 1);
    }

    #[test]
    fn control_stages() {
        let (p, s, c) = trb::setup(0x80, 6, 0x0100, 0, 18);
        assert_eq!(p, 0x0012_0000_0100_0680);
        assert_eq!((s, c), (8, trb::SETUP << 10 | 1 << 6 | 3 << 16));
        assert_eq!(trb::setup(0x00, 9, 1, 0, 0).2 >> 16 & 3, 0);
        assert_eq!(trb::status(0, false).2 & 1 << 16, 1 << 16);
        assert_eq!(trb::status(18, true).2 & 1 << 16, 0);
        assert_eq!(
            trb::data(0x1000, 18, true),
            (0x1000, 18, trb::DATA << 10 | 1 << 16)
        );
    }

    #[test]
    fn events_are_checked() {
        let e = Event {
            param: 0x1000,
            status: 13 << 24 | 3,
            control: trb::EV_TRANSFER << 10 | 2 << 24 | 3 << 16 | 1,
        };
        assert_eq!(
            (e.typ(), e.code(), e.slot(), e.ep(), e.left()),
            (trb::EV_TRANSFER, 13, 2, 3, 3)
        );
        assert!(e.ok() && e.valid(8, 4));
        assert!(!e.valid(1, 4), "slot beyond the controller's");
        let no_ep = Event {
            control: trb::EV_TRANSFER << 10 | 2 << 24,
            ..e
        };
        assert!(!no_ep.valid(8, 4));
        let port = Event {
            param: 5 << 24,
            status: 1 << 24,
            control: trb::EV_PORT << 10,
        };
        assert!(port.valid(8, 8) && !port.valid(8, 4));
        assert!(!Event {
            param: 0,
            status: 0,
            control: 40 << 10
        }
        .valid(8, 4));
    }

    #[test]
    fn ports_and_intervals() {
        let sc = 1 | 2 | 3 << 10 | 1 << 9 | 1 << 17 | 1 << 21;
        assert_eq!(
            port(sc),
            Port {
                connected: true,
                enabled: true,
                speed: 3
            }
        );
        assert_eq!(port_keep(sc), 1 << 9);
        assert_eq!((ep0_packet(2), ep0_packet(3), ep0_packet(4)), (8, 64, 512));
        assert_eq!(interval(1, 10), 6); // 10 ms = 80 units -> 2^6
        assert_eq!(interval(3, 4), 3);
        assert_eq!(interval(3, 0), 0);
        assert_eq!(interval(3, 255), 15);
        // isochronous: 1 ms at full speed = 8 units -> 2^3; 125 µs at high speed -> 2^0
        assert_eq!(iso_interval(1, 1), 3);
        assert_eq!(iso_interval(1, 4), 6);
        assert_eq!(iso_interval(3, 1), 0);
        assert_eq!(iso_interval(3, 0), 0);
        assert_eq!(iso_interval(3, 200), 15);
    }

    fn keyboard_config() -> Vec<u8> {
        let mut c = vec![9, 2, 34, 0, 1, 1, 0, 0xa0, 50];
        c.extend([9, 4, 0, 0, 1, 3, 1, 1, 0]);
        c.extend([9, 0x21, 0x11, 1, 0, 1, 0x22, 63, 0]);
        c.extend([7, 5, 0x81, 3, 8, 0, 10]);
        c
    }

    #[test]
    fn descriptors_are_parsed_within_their_bounds() {
        let ifs = interfaces(&keyboard_config());
        assert_eq!(ifs.len(), 1);
        assert_eq!(boot_device(&ifs[0]), Some((Boot::Keyboard, 0x81, 8, 10)));
        // cut anywhere, and with lengths that lie: no panic, never more than what is there
        let full = keyboard_config();
        for cut in 0..full.len() {
            let _ = interfaces(&full[..cut]);
        }
        assert!(
            interfaces(&[0, 4, 0, 0]).is_empty(),
            "length 0 ends the walk"
        );
        assert!(
            interfaces(&[200, 4, 0, 0]).is_empty(),
            "length beyond the buffer"
        );
        let mut many = Vec::new();
        for n in 0..40u8 {
            many.extend([9, 4, n, 0, 0, 3, 1, 2, 0]);
        }
        assert_eq!(interfaces(&many).len(), MAX_INTERFACES);
        // an alternate setting's endpoints do not land on the interface before it
        let mut alt = keyboard_config();
        alt.extend([9, 4, 0, 1, 1, 3, 1, 2, 0, 7, 5, 0x82, 3, 4, 0, 10]);
        assert_eq!(interfaces(&alt)[0].eps.len(), 1);
        // an OUT or bulk endpoint is no report endpoint; endpoint number 0 neither
        let i = Interface {
            number: 0,
            class: 3,
            sub: 1,
            proto: 2,
            eps: vec![(0x01, 3, 8, 1), (0x82, 2, 8, 1), (0x80, 3, 8, 1)],
        };
        assert_eq!(boot_device(&i), None);
    }
}
