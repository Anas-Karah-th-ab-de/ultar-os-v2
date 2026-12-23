//! What the kernel says of a PCI device: its address, its ids and its BARs.

/// A PCI address on segment 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address {
    /// Bus.
    pub bus: u8,
    /// Device (0..32).
    pub dev: u8,
    /// Function (0..8).
    pub func: u8,
}

impl Address {
    pub(super) fn packed(self) -> u64 {
        (self.bus as u64) << 8 | ((self.dev & 0x1f) as u64) << 3 | (self.func & 7) as u64
    }

    /// `0000:bb:dd.f` (the sysfs name).
    pub fn parse(name: &str) -> Option<Address> {
        let rest = name.strip_prefix("0000:")?;
        let (bus, rest) = rest.split_once(':')?;
        let (dev, func) = rest.split_once('.')?;
        Some(Address {
            bus: u8::from_str_radix(bus, 16).ok()?,
            dev: u8::from_str_radix(dev, 16).ok().filter(|d| *d < 32)?,
            func: func.parse().ok().filter(|f| *f < 8)?,
        })
    }
}

/// One BAR as the kernel reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bar {
    /// Size in bytes (0: none).
    pub size: u64,
    /// An I/O window (never mappable).
    pub io: bool,
    /// The kernel maps it (page-aligned, at least a page, not only MSI-X structures; or smaller
    /// than a page and alone in its page).
    pub mappable: bool,
    /// Where a memory BAR smaller than a page starts in its page (else 0).
    pub page_offset: u64,
}

/// Facts of the bound device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    /// Vendor id.
    pub vendor: u16,
    /// Device id.
    pub device: u16,
    /// Class, subclass, programming interface, revision.
    pub class: [u8; 4],
    /// Entries of its MSI-X table (0: none).
    pub msix_entries: u16,
    /// It has MSI.
    pub msi: bool,
    /// The six BARs.
    pub bars: [Bar; 6],
}

impl Info {
    pub(super) fn decode(b: &[u8; 112]) -> Info {
        let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        let u64_at = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap_or([0; 8]));
        let mut bars = [Bar::default(); 6];
        for (i, bar) in bars.iter_mut().enumerate() {
            let flags = u64_at(24 + i * 16);
            *bar = Bar {
                size: u64_at(16 + i * 16),
                io: flags & 1 != 0,
                mappable: flags & 2 != 0,
                page_offset: flags >> 12 & 0xfff,
            };
        }
        Info {
            vendor: u16_at(0),
            device: u16_at(2),
            class: [b[4], b[5], b[6], b[7]],
            msix_entries: u16_at(12),
            msi: b[14] != 0,
            bars,
        }
    }
}
