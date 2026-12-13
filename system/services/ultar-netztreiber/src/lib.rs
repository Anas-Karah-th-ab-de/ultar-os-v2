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

/// Intel E610 (`8086:57ae`–`57b2`, 10GBASE-T on the Beelink GTi15 Ultra) driven through the device
/// handle: the pure parts – descriptors of the Admin Command Interface (ACI) and the link answer. The
/// same register sequence as the kernel driver `gen-ixgbe` (E610 datasheet; ACI constants after
/// FreeBSD ix(4), `ixgbe_type_e610.h`, BSD-3 – no Linux code).
pub mod e610 {
    /// Device ids of the E610 family.
    pub const DEVICES: [u16; 5] = [0x57ae, 0x57af, 0x57b0, 0x57b1, 0x57b2];
    /// ACI: firmware version.
    pub const GET_VER: u16 = 0x0001;
    /// ACI: restart auto-negotiation (link enable + restart in byte 2 of the parameters).
    pub const RESTART_AN: u16 = 0x0605;
    /// ACI: link status (answer buffer 56 bytes).
    pub const GET_LINK: u16 = 0x0607;
    /// Bytes of the link answer.
    pub const LINK_LEN: usize = 56;
    /// Entries of each descriptor ring (one page: 16 bytes each).
    pub const RING: usize = 256;
    /// Bytes of one receive or send buffer.
    pub const BUF: usize = 2048;

    /// The 8 words of an ACI descriptor for `op` with `len` bytes of indirect buffer (`to_fw`: the
    /// buffer goes to the firmware) and the 16 parameter bytes `params`.
    pub fn descriptor(op: u16, len: usize, to_fw: bool, params: [u32; 4]) -> [u32; 8] {
        // SI (0x2000), BUF (0x1000), RD (0x400: buffer to the firmware), LB (0x200: more than 512 bytes)
        let mut flags: u32 = 0x2000;
        if len > 0 {
            flags |= 0x1000;
            if to_fw {
                flags |= 0x400;
            }
            if len > 512 {
                flags |= 0x200;
            }
        }
        [
            flags | (op as u32) << 16,
            len.min(4096) as u32,
            0,
            0,
            params[0],
            params[1],
            params[2],
            params[3],
        ]
    }

    /// Checks the firmware's answer `a` to `op`: `Err` with the reason when it answers another
    /// command or reports an error.
    pub fn answer_ok(op: u16, a: &[u32; 8]) -> Result<(), String> {
        if (a[0] >> 16) as u16 != op {
            return Err(format!("ACI {op:#06x}: Antwort auf {:#06x}", a[0] >> 16));
        }
        match a[1] >> 16 {
            0 => Ok(()),
            ret => Err(format!("ACI {op:#06x}: Firmware meldet Fehler {ret}")),
        }
    }

    /// Link up and speed in Mbit/s from the link answer (byte 2 bit 0, bytes 10–11 speed bits).
    pub fn link(answer: &[u8; LINK_LEN]) -> (bool, u32) {
        let up = answer[2] & 1 != 0;
        let sp = u16::from_le_bytes([answer[10], answer[11]]) & 0x7ff;
        let mbit = [
            (5, 10_000),
            (4, 5_000),
            (3, 2_500),
            (2, 1_000),
            (1, 100),
            (0, 10),
        ]
        .iter()
        .find(|(bit, _)| sp & 1 << bit != 0)
        .map_or(0, |(_, m)| *m);
        (up, mbit)
    }

    /// What a legacy receive descriptor reports (same rules as the kernel's `ultar_ringe::e1000::Rx`):
    /// a frame counts only when it ends in one buffer (EOP), carries no receive error and has a length
    /// `1..=BUF`; a frame over several descriptors is dropped whole, its rest with EOP included.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Rx {
        /// Nothing yet (DD not set): leave the descriptor.
        Empty,
        /// Take a frame of this length.
        Frame(usize),
        /// Take the descriptor back, drop its content.
        Drop,
    }

    /// Receive state of a ring (whether the rest of a dropped frame is coming).
    #[derive(Default, Debug)]
    pub struct RxCheck {
        drop_rest: bool,
    }

    impl RxCheck {
        /// Classifies a descriptor with `status` (byte 12), `errors` (byte 13), `len` (bytes 8–9).
        pub fn classify(&mut self, status: u8, errors: u8, len: u16) -> Rx {
            // DD, EOP; errors CE, SE, SEQ, CXE, RXE
            if status & 1 == 0 {
                return Rx::Empty;
            }
            if status & 2 == 0 {
                self.drop_rest = true;
                return Rx::Drop;
            }
            if core::mem::take(&mut self.drop_rest) {
                return Rx::Drop;
            }
            let len = len as usize;
            if errors & (0x01 | 0x02 | 0x04 | 0x10 | 0x80) != 0 || len == 0 || len > BUF {
                return Rx::Drop;
            }
            Rx::Frame(len)
        }
    }

    /// The MAC from receive address 0 (`RAL0`, `RAH0`); `None` for none or a broadcast address.
    pub fn mac(ral: u32, rah: u32) -> Option<[u8; 6]> {
        let lo = ral.to_le_bytes();
        let hi = rah.to_le_bytes();
        let mac = [lo[0], lo[1], lo[2], lo[3], hi[0], hi[1]];
        super::own_address(mac).then_some(mac)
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

    #[test]
    fn e610_aci_descriptors_answers_and_link() {
        use super::e610::*;
        let d = descriptor(GET_LINK, LINK_LEN, false, [0; 4]);
        assert_eq!(d[0], 0x3000 | (GET_LINK as u32) << 16);
        assert_eq!(d[1], 56);
        assert_eq!(
            descriptor(RESTART_AN, 0, false, [0x06 << 16, 0, 0, 0])[4],
            0x06 << 16
        );
        assert_eq!(
            descriptor(1, 600, true, [0; 4])[0] & 0xffff,
            0x2000 | 0x1000 | 0x400 | 0x200
        );
        let mut a = [0u32; 8];
        a[0] = (GET_LINK as u32) << 16;
        assert!(answer_ok(GET_LINK, &a).is_ok());
        assert!(answer_ok(GET_VER, &a).is_err(), "answer to another command");
        a[1] = 5 << 16;
        assert!(answer_ok(GET_LINK, &a).is_err(), "firmware error");
        let mut l = [0u8; LINK_LEN];
        assert_eq!(link(&l), (false, 0));
        l[2] = 1;
        l[10] = 1 << 5;
        assert_eq!(link(&l), (true, 10_000));
        l[10] = 1 << 2;
        assert_eq!(link(&l), (true, 1_000));
        assert_eq!(
            mac(0x0436_5578, 0x0000_95b2),
            Some([0x78, 0x55, 0x36, 0x04, 0xb2, 0x95])
        );
        assert_eq!(mac(0, 0), None);
        let mut rx = RxCheck::default();
        assert_eq!(rx.classify(0, 0, 60), Rx::Empty);
        assert_eq!(rx.classify(3, 0, 60), Rx::Frame(60));
        assert_eq!(rx.classify(3, 0x01, 60), Rx::Drop, "crc error");
        assert_eq!(rx.classify(3, 0, 0), Rx::Drop);
        assert_eq!(rx.classify(3, 0, (BUF + 1) as u16), Rx::Drop);
        assert_eq!(rx.classify(1, 0, 2048), Rx::Drop, "no EOP: first part");
        assert_eq!(rx.classify(3, 0, 100), Rx::Drop, "its rest");
        assert_eq!(rx.classify(3, 0, 100), Rx::Frame(100));
        assert_eq!(mac(0xffff_ffff, 0xffff), None);
    }
}
