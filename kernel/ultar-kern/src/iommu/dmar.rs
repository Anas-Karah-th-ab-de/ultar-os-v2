//! Reading the DMAR table of the firmware (VT-d specification 8): the remapping units with their
//! device scopes, the reserved memory regions (RMRR) and which unit translates a device.
//! Every read stays inside the table's own length fields.

use super::{rd64, Scope, Unit, CAP, UNITS};

/// The reserved memory regions of the DMAR table (RMRR, VT-d specification 8.4): memory outside
/// the usable RAM that a device of the main board keeps using by DMA – the graphics chip its
/// stolen memory, USB controllers the firmware's keyboard emulation. The specification requires
/// them to stay reachable 1:1; without them the graphics chip's firmware loader read nothing
/// (Beelink: "production key check failed"). Returned as (first, last) byte addresses with the
/// devices the region is for (its device scopes): only their domains map it.
pub(super) fn reserved_regions(t: u64) -> alloc::vec::Vec<Rmrr> {
    // SAFETY: `t` is the DMAR table the firmware handed over; read only inside its own length.
    let len = unsafe { core::ptr::read_unaligned((t + 4) as *const u32) } as u64;
    let mut out = alloc::vec::Vec::new();
    let mut off = 48u64;
    while off + 4 <= len {
        // SAFETY: reads inside the firmware DMAR table, bounded by its own length field.
        let typ = unsafe { core::ptr::read_unaligned((t + off) as *const u16) };
        // SAFETY: as above.
        let slen = unsafe { core::ptr::read_unaligned((t + off + 2) as *const u16) } as u64;
        if slen == 0 {
            break;
        }
        if typ == 1 && slen >= 24 && off + 24 <= len {
            // RMRR: reserved u16, segment u16, base u64 (off+8), limit u64 (off+16, inclusive)
            // SAFETY: as above; the structure is at least 24 bytes long.
            let first = unsafe { core::ptr::read_unaligned((t + off + 8) as *const u64) };
            // SAFETY: as above.
            let last = unsafe { core::ptr::read_unaligned((t + off + 16) as *const u64) };
            if last > first {
                let scopes = if off + slen <= len {
                    scopes(t + off + 24, t + off + slen)
                } else {
                    alloc::vec::Vec::new()
                };
                out.push(Rmrr {
                    first,
                    last,
                    scopes,
                });
            }
        }
        off += slen;
    }
    out
}

/// One reserved memory region and the devices it is for.
pub(super) struct Rmrr {
    pub(super) first: u64,
    pub(super) last: u64,
    pub(super) scopes: alloc::vec::Vec<Scope>,
}

impl Rmrr {
    /// Whether the region is for the device `bus:dev.func` (named, or behind a named bridge).
    pub(super) fn for_device(&self, bus: u8, dev: u8, func: u8) -> bool {
        self.scopes.iter().any(|s| covers(s, bus, dev, func))
    }
}

/// Whether the scope `s` names the device `bus:dev.func` or a bridge it lies behind.
fn covers(s: &Scope, bus: u8, dev: u8, func: u8) -> bool {
    match *s {
        Scope::Device {
            bus: b,
            dev: d,
            func: f,
        } => (b, d, f) == (bus, dev, func),
        Scope::Bridge { first, last } => (first..=last).contains(&bus),
    }
}

/// The register bases of all the DMAR's remapping units (no limit: the table's own length bounds
/// them), the capability register of the first one and the smallest number of domain ids any unit
/// offers. Fills [`UNITS`] with each unit's device scopes.
pub(super) fn units(t: u64) -> (alloc::vec::Vec<u64>, u64, u32) {
    // SAFETY: `t` ist die von der Firmware übergebene DMAR-Tabelle; gelesen wird nur innerhalb
    // ihrer eigenen Länge.
    let len = unsafe { core::ptr::read_unaligned((t + 4) as *const u32) } as u64;

    // Erste Einheit lesen, um Fähigkeiten (Adressbreite, Registerbasis) zu bestimmen.
    // DMAR-Kopf 48 Byte, dann Remapping-Strukturen: Typ u16, Länge u16; Typ 0 = DRHD.
    let mut off = 48u64;
    let mut first_cap = 0u64;
    let mut domains = u32::MAX;
    let mut bases = alloc::vec::Vec::new();
    let mut units = UNITS.lock();
    units.clear();
    while off + 4 <= len {
        // SAFETY: reads inside the firmware DMAR table, bounded by its own length field.
        let typ = unsafe { core::ptr::read_unaligned((t + off) as *const u16) };
        let slen = unsafe { core::ptr::read_unaligned((t + off + 2) as *const u16) } as u64;
        if slen == 0 {
            break;
        }
        if typ == 0 && slen >= 16 && off + slen <= len {
            // DRHD: Flags u8 (off+4), reserviert u8, Segment u16 (off+6), Registerbasis u64 (off+8),
            // danach die Geräte-Scopes bis zum Ende der Struktur
            // SAFETY: reads inside the firmware DMAR table, bounded by its own length field.
            let flags = unsafe { core::ptr::read_unaligned((t + off + 4) as *const u8) };
            let segment = unsafe { core::ptr::read_unaligned((t + off + 6) as *const u16) };
            let base = unsafe { core::ptr::read_unaligned((t + off + 8) as *const u64) };
            if base != 0 {
                crate::paging::map_identity(base & !0xfff, (base & !0xfff) + 0x1000, true);
                let cap = rd64(base, CAP);
                if first_cap == 0 {
                    first_cap = cap;
                }
                domains = domains.min(ultar_iommu::domains_supported(cap));
                bases.push(base);
                units.push(Unit {
                    base,
                    include_all: flags & 1 != 0,
                    segment,
                    scopes: scopes(t + off + 16, t + off + slen),
                    on: false,
                });
            }
        }
        off += slen;
    }
    (bases, first_cap, domains)
}

/// The device scopes between `from` and `to` (VT-d specification 8.3.1): type u8, length u8,
/// flags u8, reserved u8, enumeration id u8, start bus u8, then (device, function) pairs that lead
/// from the start bus through bridges to the device. Only PCI endpoints (1) and sub-hierarchies (2)
/// matter for DMA; IOAPIC, HPET and ACPI namespace devices are skipped.
fn scopes(from: u64, to: u64) -> alloc::vec::Vec<Scope> {
    let mut out = alloc::vec::Vec::new();
    let mut off = from;
    while off + 6 <= to {
        // SAFETY: reads inside the DRHD structure of the firmware DMAR table, bounded by `to`.
        let (typ, slen) = unsafe {
            (
                core::ptr::read_unaligned(off as *const u8),
                core::ptr::read_unaligned((off + 1) as *const u8) as u64,
            )
        };
        if slen < 6 || off + slen > to {
            break;
        }
        if typ == 1 || typ == 2 {
            // SAFETY: as above.
            let mut bus = unsafe { core::ptr::read_unaligned((off + 5) as *const u8) };
            let pairs = (slen - 6) / 2;
            let mut path = (0u8, 0u8);
            for i in 0..pairs {
                // SAFETY: as above; the pair lies inside the scope's own length.
                let (d, f) = unsafe {
                    (
                        core::ptr::read_unaligned((off + 6 + i * 2) as *const u8),
                        core::ptr::read_unaligned((off + 7 + i * 2) as *const u8),
                    )
                };
                if i > 0 {
                    // the previous pair is a bridge: continue on its secondary bus
                    bus = crate::pci::read8(bus, path.0, path.1, 0x19);
                }
                path = (d, f);
            }
            if pairs > 0 {
                out.push(if typ == 1 {
                    Scope::Device {
                        bus,
                        dev: path.0,
                        func: path.1,
                    }
                } else {
                    let (first, last) = (
                        crate::pci::read8(bus, path.0, path.1, 0x19),
                        crate::pci::read8(bus, path.0, path.1, 0x1a),
                    );
                    Scope::Bridge {
                        first,
                        last: last.max(first),
                    }
                });
            }
        }
        off += slen;
    }
    out
}

/// The unit (index into [`UNITS`]) that translates the device `bus:dev.func` of segment 0: the one
/// that names it (endpoint, or the bridge in front of it), otherwise the INCLUDE_PCI_ALL unit.
pub(super) fn owner(units: &[Unit], bus: u8, dev: u8, func: u8) -> Option<usize> {
    let named = units
        .iter()
        .position(|u| u.segment == 0 && u.scopes.iter().any(|s| covers(s, bus, dev, func)));
    named.or_else(|| units.iter().position(|u| u.segment == 0 && u.include_all))
}
