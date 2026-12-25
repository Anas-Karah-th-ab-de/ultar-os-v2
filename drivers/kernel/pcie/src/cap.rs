//! The PCI Express capability of a function (id 0x10) and the extended capabilities behind offset 0x100.

use crate::{Bdf, Cfg};

/// Capability id of PCI Express.
pub const ID_PCIE: u8 = 0x10;
/// Extended capability id of Advanced Error Reporting.
pub const EXT_AER: u16 = 0x0001;

/// Registers of the capability (offsets from its start). The upper half of a control register is its
/// status register, whose bits are cleared by writing ones.
pub mod reg {
    /// Device capabilities.
    pub const DEVCAP: u16 = 0x04;
    /// Device control / status.
    pub const DEVCTL: u16 = 0x08;
    /// Link capabilities.
    pub const LNKCAP: u16 = 0x0c;
    /// Link control / status.
    pub const LNKCTL: u16 = 0x10;
    /// Slot capabilities.
    pub const SLTCAP: u16 = 0x14;
    /// Slot control / status.
    pub const SLTCTL: u16 = 0x18;
    /// Root control / capabilities.
    pub const RTCTL: u16 = 0x1c;
}

/// Device control: report correctable, non-fatal and fatal errors and unsupported requests.
pub const DEVCTL_REPORT: u32 = 0xf;
/// Device status (upper half): the same four, detected.
pub const DEVSTA_ERRORS: u32 = 0xf << 16;

/// Extended capability: access control services of a port ([`separate`]).
pub const EXT_ACS: u16 = 0x000d;
/// What a port does with what comes up from behind it: refuse a sender that is not there (bit 0) and addresses
/// a device calls translated already (1), and send requests (2, 4) and answers (3) between devices up through the
/// IOMMU instead of straight across.
const ACS_ALL: u32 = 0x1f;

/// What a function is within the PCI Express tree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// An endpoint (also the older kind).
    Endpoint,
    /// The port of the processor or chipset that a link starts at.
    RootPort,
    /// The upper side of a switch.
    Upstream,
    /// A lower port of a switch.
    Downstream,
    /// A bridge to conventional PCI.
    ToPci,
    /// An endpoint inside the processor, without a link.
    Integrated,
    /// Collects the errors of the integrated endpoints.
    Collector,
    /// Any other.
    Other,
}

/// The capability of one function.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cap {
    /// Where the function is.
    pub at: Bdf,
    /// Offset of the capability.
    pub off: u16,
    /// What the function is.
    pub kind: Kind,
    /// A slot belongs to the port.
    pub slot: bool,
    /// Message number of its events (hot plug, errors have their own in the AER capability).
    pub message: u8,
}

/// Finds the capability `id` in the list of the function `at` (at most 48 links: a loop ends).
pub fn find(c: &mut impl Cfg, at: Bdf, id: u8) -> Option<u16> {
    if c.read(at, 0x04) >> 16 & 0x10 == 0 {
        return None;
    }
    let mut p = c.read(at, 0x34) as u16 & 0xfc;
    for _ in 0..48 {
        if p < 0x40 {
            return None;
        }
        let head = c.read(at, p);
        if head as u8 == id {
            return Some(p);
        }
        p = (head >> 8) as u16 & 0xfc;
    }
    None
}

/// Finds the extended capability `id` (from 0x100 on; needs the memory-mapped configuration space, a
/// kernel without it reads all ones there).
pub fn find_ext(c: &mut impl Cfg, at: Bdf, id: u16) -> Option<u16> {
    let mut p = 0x100u16;
    for _ in 0..64 {
        let head = c.read(at, p);
        if head == 0 || head == u32::MAX {
            return None;
        }
        if head as u16 == id {
            return Some(p);
        }
        let next = (head >> 20) as u16 & 0xffc;
        if next <= p {
            return None;
        }
        p = next;
    }
    None
}

/// Has the port `at` look who sends what comes up from behind it (PCIe 6.x §6.12). A device names itself in
/// every packet, and the IOMMU gives it the domain of that name: without this one behind an outer port takes the
/// name of the disk and reaches the disk's buffers.
pub fn separate(c: &mut impl Cfg, at: Bdf) {
    if let Some(a) = find_ext(c, at, EXT_ACS) {
        // capability in the lower half, control in the upper one
        let can = c.read(at, a + 4) & ACS_ALL;
        c.write16(at, a + 6, can as u16);
    }
}

/// Whether the port `at` checks its senders ([`separate`]; one without the capability never does).
pub fn separates(c: &mut impl Cfg, at: Bdf) -> bool {
    find_ext(c, at, EXT_ACS).is_some_and(|a| c.read(at, a + 4) >> 16 & 1 != 0)
}

impl Cap {
    /// The capability of `at`, if it is a PCI Express function.
    pub fn of(c: &mut impl Cfg, at: Bdf) -> Option<Cap> {
        let off = find(c, at, ID_PCIE)?;
        let head = c.read(at, off) >> 16;
        let kind = match head >> 4 & 0xf {
            0 | 1 => Kind::Endpoint,
            4 => Kind::RootPort,
            5 => Kind::Upstream,
            6 => Kind::Downstream,
            7 | 8 => Kind::ToPci,
            9 => Kind::Integrated,
            10 => Kind::Collector,
            _ => Kind::Other,
        };
        Some(Cap { at, off, kind, slot: head & 1 << 8 != 0, message: (head >> 9 & 0x1f) as u8 })
    }

    /// Reads a register of the capability.
    pub fn read(&self, c: &mut impl Cfg, r: u16) -> u32 {
        c.read(self.at, self.off + r)
    }

    /// Writes the control half (lower 16 bits) of a control/status register; the status half stays.
    pub fn control(&self, c: &mut impl Cfg, r: u16, mask: u32, v: u32) {
        let old = self.read(c, r);
        c.write16(self.at, self.off + r, (old & !mask | v & mask) as u16);
    }

    /// Clears status bits (`bits` in the upper half) of a control/status register. Only that half is written: QEMU
    /// takes the enable bits of the control half in the same write for status bits and then clears nothing.
    pub fn acknowledge(&self, c: &mut impl Cfg, r: u16, bits: u32) {
        c.write16(self.at, self.off + r + 2, (bits >> 16) as u16);
    }

    /// The port leads to a link of its own (a root port or a lower port of a switch).
    pub fn leads_down(&self) -> bool {
        matches!(self.kind, Kind::RootPort | Kind::Downstream)
    }

    /// The largest payload (as the 3-bit code: 128 bytes << code) the function takes.
    pub fn payload_most(&self, c: &mut impl Cfg) -> u32 {
        self.read(c, reg::DEVCAP) & 7
    }

    /// The payload size in force (code).
    pub fn payload(&self, c: &mut impl Cfg) -> u32 {
        self.read(c, reg::DEVCTL) >> 5 & 7
    }

    /// Sets the payload size (code).
    pub fn set_payload(&self, c: &mut impl Cfg, code: u32) {
        self.control(c, reg::DEVCTL, 7 << 5, (code & 7) << 5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Fabric, Fn};

    #[test]
    fn finds_the_capability_and_what_the_function_is() {
        let mut f = Fabric::default();
        f.add(Bdf::new(0, 2, 0), Fn::root_port(1, 1));
        f.add(Bdf::new(1, 0, 0), Fn::endpoint(0x8086, 0x10d3));
        let root = Cap::of(&mut f, Bdf::new(0, 2, 0)).unwrap();
        assert_eq!((root.kind, root.slot, root.leads_down()), (Kind::RootPort, true, true));
        let end = Cap::of(&mut f, Bdf::new(1, 0, 0)).unwrap();
        assert_eq!((end.kind, end.slot, end.leads_down()), (Kind::Endpoint, false, false));
        assert!(Cap::of(&mut f, Bdf::new(1, 1, 0)).is_none(), "nothing there");
        assert_eq!(find_ext(&mut f, Bdf::new(0, 2, 0), EXT_AER), Some(0x100));
        assert_eq!(find_ext(&mut f, Bdf::new(0, 2, 0), 0x0023), None);
    }

    #[test]
    fn a_port_checks_its_senders_as_far_as_it_can() {
        let at = Bdf::new(0, 2, 0);
        let mut f = Fabric::default();
        f.add(at, Fn::root_port(1, 1));
        separate(&mut f, at);
        assert!(!separates(&mut f, at), "no such capability");
        // behind the AER capability: everything (and direct translated traffic, bit 6, which stays off)
        f.raise(at, 0x100, 0x148 << 20);
        f.raise(at, 0x148, EXT_ACS as u32 | 1 << 16);
        f.raise(at, 0x14c, 0x5f);
        assert!(!separates(&mut f, at), "off as it was found");
        separate(&mut f, at);
        assert!(separates(&mut f, at));
        assert_eq!(f.read(at, 0x14c), 0x1f << 16 | 0x5f);
        // one that only redirects says so
        let mut f = Fabric::default();
        let mut p = Fn::root_port(1, 1);
        p.set(0x100, EXT_ACS as u32 | 1 << 16);
        p.set(0x104, 0x1c);
        f.add(at, p);
        separate(&mut f, at);
        assert_eq!((separates(&mut f, at), f.read(at, 0x104) >> 16), (false, 0x1c));
    }

    #[test]
    fn a_list_that_leads_in_a_circle_ends() {
        let mut f = Fabric::default();
        let mut d = Fn::endpoint(1, 2);
        d.set(0x34, 0x40);
        d.set(0x40, 0x05 | 0x44 << 8);
        d.set(0x44, 0x01 | 0x40 << 8);
        d.set(0x100, 0x0003 | 0x100 << 20);
        f.add(Bdf::new(0, 1, 0), d);
        assert_eq!(find(&mut f, Bdf::new(0, 1, 0), ID_PCIE), None);
        assert_eq!(find_ext(&mut f, Bdf::new(0, 1, 0), EXT_AER), None);
    }

    #[test]
    fn control_leaves_the_status_and_acknowledge_the_control_half() {
        let at = Bdf::new(0, 2, 0);
        let mut f = Fabric::default();
        f.add(at, Fn::root_port(1, 1));
        let root = Cap::of(&mut f, at).unwrap();
        root.set_payload(&mut f, 1);
        assert_eq!(root.payload(&mut f), 1);
        let before = root.read(&mut f, reg::DEVCTL);
        root.control(&mut f, reg::DEVCTL, DEVCTL_REPORT, u32::MAX);
        assert_eq!(root.read(&mut f, reg::DEVCTL), before | DEVCTL_REPORT);
        f.raise(at, root.off + reg::DEVCTL, DEVSTA_ERRORS);
        root.control(&mut f, reg::DEVCTL, 1, 0);
        assert_eq!(root.read(&mut f, reg::DEVCTL) & DEVSTA_ERRORS, DEVSTA_ERRORS, "no status bit cleared by accident");
        root.acknowledge(&mut f, reg::DEVCTL, DEVSTA_ERRORS | 0xffff);
        assert_eq!(root.read(&mut f, reg::DEVCTL), before | DEVCTL_REPORT & !1);
        assert_eq!(root.payload(&mut f), 1);
    }

    #[test]
    fn a_button_is_cleared_while_the_messages_of_the_slot_are_on() {
        use crate::slot::ctl;
        let at = Bdf::new(0, 2, 0);
        let mut f = Fabric::default();
        f.add(at, Fn::root_port(1, 1));
        let root = Cap::of(&mut f, at).unwrap();
        root.control(&mut f, reg::SLTCTL, ctl::EVENTS | ctl::MESSAGE, ctl::EVENTS | ctl::MESSAGE);
        f.raise(at, root.off + reg::SLTCTL, 1 << 16);
        root.acknowledge(&mut f, reg::SLTCTL, ctl::LATCHED);
        let v = root.read(&mut f, reg::SLTCTL);
        assert_eq!((v & ctl::LATCHED, v & ctl::MESSAGE), (0, ctl::MESSAGE));
        // both halves in one write: QEMU clears nothing, so nobody may do it that way
        f.raise(at, root.off + reg::SLTCTL, 1 << 16);
        f.write(at, root.off + reg::SLTCTL, v | 1 << 16);
        assert_eq!(root.read(&mut f, reg::SLTCTL) & ctl::LATCHED, 1 << 16);
    }
}
