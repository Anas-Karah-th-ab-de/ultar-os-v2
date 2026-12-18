//! Intel e1000e family (82571–82574, 82583, I217–I219), the 8254x and the igb family: what
//! `e1000.rs` computes without the card.

/// Device ids this driver takes – the kernel's `drivers::USER_MODE_ISOLATED` (a test compares).
pub const DEVICES: [u16; 36] = [
    0x105e, 0x105f, 0x10a4, 0x10b9, 0x10d3, 0x10f6, 0x150c, 0x153a, 0x153b, 0x155a, 0x1559, 0x15a0,
    0x15a1, 0x15a2, 0x15a3, 0x156f, 0x1570, 0x15b7, 0x15b8, 0x15b9, 0x15bb, 0x15bc, 0x15bd, 0x15be,
    0x15d6, 0x15d7, 0x15d8, 0x15e3, 0x0d4e, 0x0d4f, 0x0d4c, 0x0d4d, 0x15fb, 0x15fc, 0x1a1e, 0x1a1f,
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
    0x100e, 0x100f, 0x1004, 0x1008, 0x1010, 0x1015, 0x1019, 0x101e, 0x1026, 0x1075, 0x1076, 0x1079,
    0x107c,
];

/// Whether `device` is an 8254x (line interrupt, the older NVM read).
pub fn is_8254x(device: u16) -> bool {
    DEVICES_8254X.contains(&device)
}

/// The igb family with the e1000 register layout for queue 0 (82576, I350; QEMU's `igb` is the
/// 82576 `10c9`): the kernel has no driver for them and hands them to a process where it can
/// isolate them (`drivers::USER_MODE_ISOLATED`, a test compares).
pub const DEVICES_IGB: [u16; 12] = [
    0x10c9, 0x10e6, 0x10e7, 0x10e8, 0x150a, 0x150d, 0x1518, 0x1526, 0x1521, 0x1522, 0x1523, 0x1524,
];
/// I210/I211: the same model, but `gen-intel-eth` keeps them unless the owner's switch names them
/// (not proven on such a card yet).
pub const DEVICES_I210: [u16; 7] = [0x1533, 0x1536, 0x1537, 0x1538, 0x157b, 0x157c, 0x1539];

/// Whether `device` needs the igb steps: receive buffer size in `SRRCTL`, queue 0 enabled in
/// `RXDCTL`/`TXDCTL`.
pub fn is_igb(device: u16) -> bool {
    DEVICES_IGB.contains(&device) || DEVICES_I210.contains(&device)
}

/// `SRRCTL` of queue 0: 2-KB buffers (BSIZEPACKET in KB), advanced one-buffer descriptors
/// (DESCTYPE 1) – what every igb takes (QEMU's 82576 knows no other).
pub const SRRCTL_ADV_2K: u32 = 2 | 1 << 25;

/// Words 8–15 of an advanced transmit data descriptor for a frame of `len` bytes:
/// `cmd_type_len` (DTYP data, DCMD EOP, IFCS, RS, DEXT) and `olinfo_status` (PAYLEN).
pub fn adv_tx(len: usize) -> u64 {
    let cmd = len as u32 & 0xffff | 3 << 20 | (1 | 2 | 8 | 0x20) << 24;
    cmd as u64 | ((len as u64) << 14) << 32
}

/// Status, error byte and length of an advanced receive descriptor written back: they lie where
/// [`super::e610::RxCheck::classify`] expects the legacy ones, at other offsets (8, 11, 12).
pub const ADV_RX: (usize, usize, usize) = (8, 11, 12);
/// `RXDCTL`/`TXDCTL`: the queue is enabled.
pub const QUEUE_ENABLE: u32 = 1 << 25;
/// PHY control (`BMCR`): autonegotiation on and restarted, full duplex, 1000 Mbit/s.
pub const BMCR_AUTONEG: u16 = 0x1340;

/// `MDIC` value that writes `data` to register `reg` of the internal PHY (address 1).
pub fn mdic_write(reg: u32, data: u16) -> u32 {
    data as u32 | (reg & 0x1f) << 16 | 1 << 21 | 1 << 26
}

/// A finished `MDIC` access: `Some(true)` done, `Some(false)` refused (error bit), `None` busy.
pub fn mdic_done(v: u32) -> Option<bool> {
    if v == u32::MAX {
        return Some(false);
    }
    (v & 1 << 28 != 0).then_some(v & 1 << 30 == 0)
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
