//! # ultar-zufallsquelle – the first driver in user mode
//!
//! The virtio random source (virtio 1.2 §5.4, PCI `1af4:1044`) driven by a process through the
//! Ultar kernel's device handle (`ultar-hal-pci`, ADR `adr-treiber-benutzermodus`): the modern
//! virtio-PCI interface (§4.1.4) from the vendor capabilities, one split queue (§2.7) in one DMA
//! page, its buffers in a second, one MSI-X message for the queue. Its bytes go to the kernel's
//! random pool (`ultar_hal_pci::random_pool`; mixed in without credit).
//!
//! What this module holds is plain arithmetic and decoding, host-tested; `main.rs` does the I/O.

/// Device status bits (§2.1).
pub mod status {
    /// The guest noticed the device.
    pub const ACKNOWLEDGE: u8 = 1;
    /// The guest knows how to drive it.
    pub const DRIVER: u8 = 2;
    /// Ready.
    pub const DRIVER_OK: u8 = 4;
    /// Features agreed.
    pub const FEATURES_OK: u8 = 8;
    /// The device gave up.
    pub const NEEDS_RESET: u8 = 64;
    /// The guest gave up.
    pub const FAILED: u8 = 128;
}

/// Offsets in the common configuration structure (§4.1.4.3).
pub mod common {
    /// `device_feature_select` (u32).
    pub const DEVICE_FEATURE_SELECT: usize = 0x00;
    /// `device_feature` (u32).
    pub const DEVICE_FEATURE: usize = 0x04;
    /// `driver_feature_select` (u32).
    pub const DRIVER_FEATURE_SELECT: usize = 0x08;
    /// `driver_feature` (u32).
    pub const DRIVER_FEATURE: usize = 0x0c;
    /// `config_msix_vector` (u16).
    pub const MSIX_CONFIG: usize = 0x10;
    /// `device_status` (u8).
    pub const STATUS: usize = 0x14;
    /// `queue_select` (u16).
    pub const QUEUE_SELECT: usize = 0x16;
    /// `queue_size` (u16).
    pub const QUEUE_SIZE: usize = 0x18;
    /// `queue_msix_vector` (u16).
    pub const QUEUE_MSIX: usize = 0x1a;
    /// `queue_enable` (u16).
    pub const QUEUE_ENABLE: usize = 0x1c;
    /// `queue_notify_off` (u16).
    pub const QUEUE_NOTIFY_OFF: usize = 0x1e;
    /// `queue_desc` (u64 as two u32).
    pub const QUEUE_DESC: usize = 0x20;
    /// `queue_driver` (u64 as two u32).
    pub const QUEUE_DRIVER: usize = 0x28;
    /// `queue_device` (u64 as two u32).
    pub const QUEUE_DEVICE: usize = 0x30;
    /// Length of the structure this driver uses.
    pub const LEN: usize = 0x38;
}

/// `VIRTIO_F_VERSION_1` (feature bit 32): the modern interface.
pub const VERSION_1: u64 = 1 << 32;
/// `VIRTIO_F_ACCESS_PLATFORM` (bit 33): DMA goes through the platform's IOMMU.
pub const ACCESS_PLATFORM: u64 = 1 << 33;
/// "No vector" for MSI-X fields.
pub const NO_VECTOR: u16 = 0xffff;

/// Which features the driver takes of those the device offers: `VERSION_1` (required) and
/// `ACCESS_PLATFORM` (offered behind an IOMMU: the device must translate, which is the point).
pub fn choose_features(offered: u64) -> Option<u64> {
    (offered & VERSION_1 != 0).then_some(offered & (VERSION_1 | ACCESS_PLATFORM))
}

/// The kind of a virtio vendor capability (`cfg_type`, §4.1.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapKind {
    /// Common configuration.
    Common,
    /// Notifications.
    Notify,
    /// ISR status.
    Isr,
    /// Device-specific configuration.
    Device,
    /// Another kind (PCI configuration access, shared memory …).
    Other(u8),
}

/// One virtio vendor capability: where its structure lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cap {
    /// Its kind.
    pub kind: CapKind,
    /// BAR index.
    pub bar: u8,
    /// Offset in the BAR.
    pub offset: u32,
    /// Length.
    pub length: u32,
    /// `notify_off_multiplier` (notify capability only).
    pub multiplier: u32,
}

/// Decodes a vendor capability from its first 20 bytes of configuration space.
pub fn decode_cap(b: &[u8; 20]) -> Option<Cap> {
    if b[0] != 0x09 || b[2] < 16 {
        return None;
    }
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let kind = match b[3] {
        1 => CapKind::Common,
        2 => CapKind::Notify,
        3 => CapKind::Isr,
        4 => CapKind::Device,
        other => CapKind::Other(other),
    };
    let multiplier = if kind == CapKind::Notify && b[2] >= 20 {
        u32_at(16)
    } else {
        0
    };
    (b[4] < 6).then_some(Cap {
        kind,
        bar: b[4],
        offset: u32_at(8),
        length: u32_at(12),
        multiplier,
    })
}

/// Layout of a split queue of `size` entries in one page: descriptors, available ring, used ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ring {
    /// Entries.
    pub size: u16,
    /// Offset of the available ring.
    pub avail: usize,
    /// Offset of the used ring.
    pub used: usize,
}

impl Ring {
    /// The layout for `size` (a power of two, at most 64 so that it fits one page).
    pub fn new(size: u16) -> Option<Ring> {
        if size == 0 || !size.is_power_of_two() || size > 64 {
            return None;
        }
        let n = size as usize;
        let avail = 16 * n;
        // used ring 4-aligned (§2.7: alignment 4)
        let used = (avail + 6 + 2 * n).next_multiple_of(4);
        (used + 6 + 8 * n <= 4096).then_some(Ring { size, avail, used })
    }

    /// Offset of descriptor `i`.
    pub fn desc(&self, i: u16) -> usize {
        16 * i as usize
    }

    /// Offset of the available ring's entry `slot`.
    pub fn avail_entry(&self, slot: u16) -> usize {
        self.avail + 4 + 2 * (slot % self.size) as usize
    }

    /// Offset of the used ring's element `slot` (id: u32, len: u32).
    pub fn used_entry(&self, slot: u16) -> usize {
        self.used + 4 + 8 * (slot % self.size) as usize
    }
}

/// Bytes per buffer the device fills.
pub const CHUNK: usize = 64;

/// Checks what the device reports for a used element: a descriptor this driver offered and a
/// length no larger than its buffer (the device is not trusted further than that).
pub fn check_used(ring: &Ring, id: u32, len: u32) -> Option<(u16, usize)> {
    (id < ring.size as u32 && len as usize <= CHUNK).then_some((id as u16, len as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_need_version_1_and_keep_only_what_the_driver_knows() {
        assert_eq!(choose_features(0), None);
        assert_eq!(choose_features(VERSION_1 | 1 << 28), Some(VERSION_1));
        assert_eq!(
            choose_features(VERSION_1 | ACCESS_PLATFORM | 1 << 34),
            Some(VERSION_1 | ACCESS_PLATFORM)
        );
    }

    #[test]
    fn capabilities_are_decoded_and_odd_ones_refused() {
        let mut b = [0u8; 20];
        b[0] = 0x09;
        b[2] = 20;
        b[3] = 2;
        b[4] = 4;
        b[8..12].copy_from_slice(&0x3000u32.to_le_bytes());
        b[12..16].copy_from_slice(&0x1000u32.to_le_bytes());
        b[16..20].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(
            decode_cap(&b),
            Some(Cap {
                kind: CapKind::Notify,
                bar: 4,
                offset: 0x3000,
                length: 0x1000,
                multiplier: 4
            })
        );
        b[3] = 1;
        assert_eq!(decode_cap(&b).unwrap().multiplier, 0);
        b[4] = 6;
        assert_eq!(decode_cap(&b), None);
        b[4] = 4;
        b[0] = 0x11;
        assert_eq!(decode_cap(&b), None);
    }

    #[test]
    fn the_ring_fits_one_page_and_reports_are_checked() {
        let r = Ring::new(8).unwrap();
        assert_eq!((r.avail, r.used), (128, 152));
        assert_eq!(r.avail_entry(9), 128 + 4 + 2);
        assert_eq!(r.used_entry(8), 152 + 4);
        assert!(Ring::new(64).is_some());
        assert_eq!(Ring::new(128), None);
        assert_eq!(Ring::new(6), None);
        assert_eq!(check_used(&r, 7, 64), Some((7, 64)));
        assert_eq!(check_used(&r, 8, 1), None);
        assert_eq!(check_used(&r, 0, 65), None);
    }
}
