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

/// Intel e1000e family (82571–82574, 82583, I217–I219): what `e1000.rs` computes without the card.
pub mod e1000 {
    /// Device ids this driver takes – the kernel's `drivers::USER_MODE_ISOLATED` (a test compares).
    pub const DEVICES: [u16; 36] = [
        0x105e, 0x105f, 0x10a4, 0x10b9, 0x10d3, 0x10f6, 0x150c, 0x153a, 0x153b, 0x155a, 0x1559,
        0x15a0, 0x15a1, 0x15a2, 0x15a3, 0x156f, 0x1570, 0x15b7, 0x15b8, 0x15b9, 0x15bb, 0x15bc,
        0x15bd, 0x15be, 0x15d6, 0x15d7, 0x15d8, 0x15e3, 0x0d4e, 0x0d4f, 0x0d4c, 0x0d4d, 0x15fb,
        0x15fc, 0x1a1e, 0x1a1f,
    ];
    /// Interrupt causes (ICR/IMS): link change, receive ring low, receive overrun, frame received.
    pub const LSC: u32 = 1 << 2;
    pub const RXDMT0: u32 = 1 << 4;
    pub const RXO: u32 = 1 << 6;
    pub const RXT0: u32 = 1 << 7;
    /// The causes the driver lets through.
    pub const CAUSES: u32 = LSC | RXDMT0 | RXO | RXT0;

    /// Link and speed (Mbit/s) from `STATUS` (LU, bits 7:6).
    pub fn link(status: u32) -> (bool, u32) {
        if status == u32::MAX || status & 2 == 0 {
            return (false, 0);
        }
        (
            true,
            match (status >> 6) & 3 {
                0 => 10,
                1 => 100,
                _ => 1000,
            },
        )
    }

    /// `EERD` value that starts reading NVM word `i` (e1000e layout: address from bit 2).
    pub fn eerd_start(i: u32) -> u32 {
        1 | i << 2
    }

    /// The word of a finished `EERD` read (done: bit 1), else `None`.
    pub fn eerd_word(v: u32) -> Option<u16> {
        (v != u32::MAX && v & 2 != 0).then_some((v >> 16) as u16)
    }

    /// The MAC of NVM words 0–2.
    pub fn mac_of_words(w: [u16; 3]) -> Option<[u8; 6]> {
        let b = |i: usize| w[i].to_le_bytes();
        let mac = [b(0)[0], b(0)[1], b(1)[0], b(1)[1], b(2)[0], b(2)[1]];
        super::own_address(mac).then_some(mac)
    }

    /// Intel 8254x (PCI/PCI-X e1000: 82540–82547, QEMU's `e1000` is the 82540EM `100e`). They have
    /// no MSI: the driver takes the card's line interrupt (`Device::interrupt_line`). The kernel
    /// hands them to a process only where the owner's switch names them – its tests use QEMU's
    /// e1000 as a device of the kernel driver.
    pub const DEVICES_8254X: [u16; 13] = [
        0x100e, 0x100f, 0x1004, 0x1008, 0x1010, 0x1015, 0x1019, 0x101e, 0x1026, 0x1075, 0x1076,
        0x1079, 0x107c,
    ];

    /// Whether `device` is an 8254x (line interrupt, the older NVM read).
    pub fn is_8254x(device: u16) -> bool {
        DEVICES_8254X.contains(&device)
    }

    /// `EERD` value that starts reading NVM word `i` on an 82540/82545/82546 (address from bit 8);
    /// the 82541/82547 use the e1000e layout ([`eerd_start`]).
    pub fn eerd_start_8254x(i: u32) -> u32 {
        1 | i << 8
    }

    /// The word of a finished 8254x `EERD` read (done: bit 4), else `None`.
    pub fn eerd_word_8254x(v: u32) -> Option<u16> {
        (v != u32::MAX && v & 1 << 4 != 0).then_some((v >> 16) as u16)
    }
}

#[path = "vmxnet3_regeln.rs"]
pub mod vmxnet3;

/// Realtek RTL8139 (10/100, PCI) and its clones: what `rtl8139.rs` computes without the card. The
/// rules of the kernel driver `gen-rtl8139` (`ultar_ringe::rtl8139`, a workspace of its own, hence
/// here again): the receive ring holds frame after frame, each behind a 4-byte head – a wrong head
/// shifts everything after it, so an unusable head restarts the receiver instead of being skipped.
pub mod rtl8139 {
    /// (vendor, device): Realtek 8139/8138, SMC 1211TX, D-Link DFE-538TX/DFE-690TXD, Accton.
    pub const DEVICES: [(u16, u16); 6] = [
        (0x10ec, 0x8139),
        (0x10ec, 0x8138),
        (0x1113, 0x1211),
        (0x1186, 0x1300),
        (0x1186, 0x1340),
        (0x1259, 0xa117),
    ];
    /// Receive ring of 8 KiB (RBLEN 0); with WRAP the card writes a frame past the end – the overhang.
    pub const RING: usize = 8192;
    /// Pages of the receive buffer: 8 KiB + 16 + 1536 fit in 12 KiB.
    pub const RX_PAGES: usize = 3;
    /// The four fixed transmit slots of 2 KiB.
    pub const TX_SLOTS: usize = 4;
    pub const TX_BUF: usize = 2048;
    /// Head status: received fine; error bits FAE, CRC, LONG, RUNT, ISE.
    const ROK: u16 = 1;
    const ERRORS: u16 = 0x02 | 0x04 | 0x08 | 0x10 | 0x20;
    /// Length the card writes while it still receives.
    const UNFINISHED: u16 = 0xfff0;
    const CRC: usize = 4;
    /// Longest frame taken (1518 with VLAN tag) plus its checksum.
    const MAX: usize = 1518 + CRC;
    /// TSD: OWN (data fetched), TUN (underrun), TOK (sent), TABT (aborted).
    pub const TSD_DONE: u32 = 1 << 13 | 1 << 14 | 1 << 15 | 1 << 30;

    /// What a head in the receive ring says.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Head {
        /// The card still writes the frame: look again later.
        Wait,
        /// A frame of `len` bytes without checksum; the next head lies `step` bytes further.
        Frame { len: usize, step: usize },
        /// Unusable: restart the receiver at the start of the ring.
        Restart,
    }

    /// Classifies the head at the read position.
    pub fn head(status: u16, len: u16) -> Head {
        if len == UNFINISHED {
            return Head::Wait;
        }
        let n = len as usize;
        if status & ROK == 0 || status & ERRORS != 0 || !(14 + CRC..=MAX).contains(&n) {
            return Head::Restart;
        }
        Head::Frame {
            len: n - CRC,
            step: (4 + n + 3) & !3,
        }
    }

    /// The next read position after a frame of `step` bytes at `cur` (always inside the ring).
    pub fn advance(cur: usize, step: usize) -> usize {
        (cur + step) % RING
    }

    /// CAPR for read position `cur`: 16 bytes behind it (a quirk of the chip).
    pub fn capr(cur: usize) -> u16 {
        (cur as u16).wrapping_sub(16)
    }

    /// Whether slot `tsd` is free again (the card is done with what it was given).
    pub fn tx_done(tsd: u32) -> bool {
        tsd != u32::MAX && tsd & TSD_DONE != 0
    }

    /// Link and speed from BMSR (bit 2) and MSR (SPEED_10, bit 3).
    pub fn link(bmsr: u16, msr: u8) -> (bool, u32) {
        if bmsr == u16::MAX || bmsr & 1 << 2 == 0 {
            return (false, 0);
        }
        (true, if msr & 1 << 3 != 0 { 10 } else { 100 })
    }

    /// The MAC from IDR0–5; `None` for none or a group address.
    pub fn mac(lo: u32, hi: u32) -> Option<[u8; 6]> {
        let (l, h) = (lo.to_le_bytes(), hi.to_le_bytes());
        let mac = [l[0], l[1], l[2], l[3], h[0], h[1]];
        super::own_address(mac).then_some(mac)
    }

    /// Whether a buffer of `len` bytes at device address `addr` lies below 4 GiB (the card
    /// addresses 32 bits).
    pub fn below_4g(addr: u64, len: usize) -> bool {
        addr.checked_add(len as u64)
            .is_some_and(|end| end <= 1 << 32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtl8139_heads_are_checked_like_the_kernel_driver() {
        use rtl8139::*;
        assert_eq!(head(1, 0xfff0), Head::Wait);
        assert_eq!(head(1, 64), Head::Frame { len: 60, step: 68 });
        assert_eq!(head(1, 65), Head::Frame { len: 61, step: 72 });
        // no ROK, an error bit, too short, too long: restart
        for (st, len) in [(0, 64), (1 | 4, 64), (1, 17), (1, 1523), (1, 0)] {
            assert_eq!(head(st, len), Head::Restart, "{st:#x} {len}");
        }
        assert_eq!(
            head(1, 1522),
            Head::Frame {
                len: 1518,
                step: 1528
            }
        );
        assert_eq!(advance(8180, 68), 56);
        assert_eq!(capr(0), 0xfff0);
        assert_eq!(capr(68), 52);
        assert!(tx_done(1 << 15) && tx_done(1 << 13) && !tx_done(0) && !tx_done(u32::MAX));
        assert_eq!(link(1 << 2, 0), (true, 100));
        assert_eq!(link(1 << 2, 1 << 3), (true, 10));
        assert_eq!(link(0, 0), (false, 0));
        assert_eq!(link(u16::MAX, 0), (false, 0));
        assert_eq!(
            mac(0x5634_1252, 0x0000_9a78),
            Some([0x52, 0x12, 0x34, 0x56, 0x78, 0x9a])
        );
        assert_eq!(mac(0x0000_0001, 0), None);
        assert!(below_4g(0xffff_d000, 0x3000) && !below_4g(0xffff_e000, 0x3000));
        // the overhang holds the longest frame that starts at the ring's last head
        const { assert!(RING - 4 + 4 + 1522 <= RX_PAGES * 4096) };
    }

    #[test]
    fn e8254x_nvm_reads_use_their_layout() {
        assert_eq!(e1000::eerd_start_8254x(2), 0x201);
        assert_eq!(e1000::eerd_word_8254x(0x1234_0010), Some(0x1234));
        assert_eq!(e1000::eerd_word_8254x(0x1234_0002), None);
        assert!(e1000::is_8254x(0x100e) && !e1000::is_8254x(0x10d3));
        assert!(e1000::DEVICES_8254X
            .iter()
            .all(|d| !e1000::DEVICES.contains(d)));
    }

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

    #[test]
    fn e1000_ids_are_the_kernels_list() {
        let kernel = include_str!("../../../../kernel/ultar-kern/src/drivers/mod.rs");
        let list = kernel
            .split_once("pub const USER_MODE_ISOLATED")
            .and_then(|(_, rest)| rest.split_once("];"))
            .map(|(list, _)| list)
            .expect("kernel list");
        assert_eq!(list.matches("(0x8086, 0x").count(), e1000::DEVICES.len());
        for d in e1000::DEVICES {
            assert!(list.contains(&format!("(0x8086, {d:#06x})")), "{d:#06x}");
        }
    }

    #[test]
    fn e1000_link_and_nvm_words() {
        assert_eq!(e1000::link(0), (false, 0));
        assert_eq!(e1000::link(u32::MAX), (false, 0));
        assert_eq!(e1000::link(2), (true, 10));
        assert_eq!(e1000::link(2 | 1 << 6), (true, 100));
        assert_eq!(e1000::link(2 | 2 << 6), (true, 1000));
        assert_eq!(e1000::eerd_start(2), 0b1001);
        assert_eq!(e1000::eerd_word(0x1234_0000), None);
        assert_eq!(e1000::eerd_word(0x1234_0002), Some(0x1234));
        assert_eq!(e1000::eerd_word(u32::MAX), None);
        assert_eq!(
            e1000::mac_of_words([0x5452, 0x1200, 0x5634]),
            Some([0x52, 0x54, 0x00, 0x12, 0x34, 0x56])
        );
        assert_eq!(e1000::mac_of_words([0xffff; 3]), None);
        assert_eq!(e1000::mac_of_words([0; 3]), None);
    }
}
