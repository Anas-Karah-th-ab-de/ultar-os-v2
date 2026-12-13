//! # ultar-netztreiber – a network card driven by a process
//!
//! virtio-net (virtio 1.2 §5.1, PCI `1af4:1041`, or `1af4:1000` with its modern interface) driven
//! through the Ultar kernel's device handle (`ultar-hal-pci`, ADR `adr-treiber-benutzermodus`,
//! docs/integration/pci-griff.md). The network stack stays in the kernel; the frames cross the
//! frame bridge of the handle: what the card received goes to the kernel, what the kernel wants
//! sent comes from it. The card's DMA reaches only the buffers of this process (own IOMMU
//! domain), so a hostile frame that breaks the driver breaks a process without rights – the
//! kernel stops the card and init starts the driver again.
//!
//! What this module holds is plain arithmetic and decoding, host-tested; `main.rs` does the I/O.

/// The device has a MAC address in its configuration (§5.1.3).
pub const F_MAC: u64 = 1 << 5;
/// The configuration has the `status` field (bit 0: link up).
pub const F_STATUS: u64 = 1 << 16;
/// Bytes of `virtio_net_hdr` before every frame (virtio 1.x: always with `num_buffers`).
pub const HDR: usize = 12;
/// Bytes of one receive or send buffer: the header and a full Ethernet frame.
pub const BUF: usize = 2048;
/// Longest Ethernet frame taken or sent (1500 bytes payload, header, one VLAN tag).
pub const MAX_FRAME: usize = 1518;
/// Entries per queue the driver asks for at most.
pub const QUEUE: u16 = 64;

/// The frame inside a used receive buffer of `len` bytes: its range in the buffer. `None`: the
/// device reported less than a header and an Ethernet header, or more than a frame may be long.
pub fn frame_in(len: u32) -> Option<core::ops::Range<usize>> {
    let len = len as usize;
    ((HDR + 14..=(HDR + MAX_FRAME).min(BUF)).contains(&len)).then_some(HDR..len)
}

/// Whether a frame from the kernel may go to the card.
pub fn sendable(len: usize) -> bool {
    (14..=MAX_FRAME).contains(&len)
}

/// A usable own address: not a group address, not all zero.
pub fn own_address(mac: [u8; 6]) -> bool {
    mac[0] & 1 == 0 && mac != [0; 6]
}

/// The send descriptors that are free (each stands for one buffer of [`BUF`] bytes).
#[derive(Debug)]
pub struct Free {
    free: Vec<u16>,
    out: Vec<bool>,
}

impl Free {
    /// All `size` descriptors free.
    pub fn new(size: u16) -> Free {
        Free {
            free: (0..size).rev().collect(),
            out: vec![false; size as usize],
        }
    }

    /// Takes a free descriptor.
    pub fn take(&mut self) -> Option<u16> {
        let i = self.free.pop()?;
        self.out[i as usize] = true;
        Some(i)
    }

    /// Gives `i` back; `false` if the driver never handed it out (a device that reports a buffer
    /// it does not hold is not to be trusted any more).
    pub fn give(&mut self, i: u16) -> bool {
        match self.out.get_mut(i as usize) {
            Some(out) if *out => {
                *out = false;
                self.free.push(i);
                true
            }
            _ => false,
        }
    }

    /// Whether none is free.
    pub fn is_empty(&self) -> bool {
        self.free.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_of_the_device_are_bounded() {
        assert_eq!(frame_in(12 + 60), Some(12..72));
        assert_eq!(frame_in(12 + 13), None);
        assert_eq!(
            frame_in((HDR + MAX_FRAME) as u32),
            Some(HDR..HDR + MAX_FRAME)
        );
        assert_eq!(frame_in((HDR + MAX_FRAME + 1) as u32), None);
        assert_eq!(frame_in(u32::MAX), None);
        assert!(sendable(60) && sendable(MAX_FRAME));
        assert!(!sendable(13) && !sendable(MAX_FRAME + 1));
    }

    #[test]
    fn group_and_empty_addresses_are_not_own_addresses() {
        assert!(own_address([0x52, 0x54, 0, 0x12, 0x34, 0x56]));
        assert!(!own_address([0xff; 6]));
        assert!(!own_address([0x01, 0, 0x5e, 0, 0, 1]));
        assert!(!own_address([0; 6]));
    }

    #[test]
    fn a_descriptor_comes_back_only_once_and_only_if_it_was_out() {
        let mut f = Free::new(2);
        assert_eq!(f.take(), Some(0));
        assert_eq!(f.take(), Some(1));
        assert!(f.is_empty() && f.take().is_none());
        assert!(f.give(1));
        assert!(!f.give(1), "twice");
        assert!(!f.give(7), "never existed");
        assert_eq!(f.take(), Some(1));
    }
}
