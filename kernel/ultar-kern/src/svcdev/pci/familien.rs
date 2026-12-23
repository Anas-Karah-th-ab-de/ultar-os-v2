//! Families of network cards in a device window (`window.rs`): one driver process takes more cards than
//! the two slots of its window hold. A window id with one of these device parts stands for exactly the
//! cards of that family – the ids the driver process knows – and for no other card of the vendor.
//!
//! Until 23.12.2026 the device part `ffff` stood for *every* network controller of the vendor: the
//! process for an old Intel LAN card could have bound the Wi-Fi card or the 10-GbE port. `ffff` names
//! nothing any more. `system/services/ultar-netztreiber/tests/fenster.rs` compares the lists with the drivers'
//! and the windows of the shipped services with this file.

/// Intel 8254x and the e1000e family (`ultar-netztreiber --e1000`).
pub const E1000: (u16, u16, &[u16]) = (0x8086, 0xfffc, &[
    0x100e, 0x100f, 0x1004, 0x1008, 0x1010, 0x1015, 0x1019, 0x101e, 0x1026, 0x1075, 0x1076, 0x1079, 0x107c, 0x105e, 0x105f, 0x10a4, 0x10b9,
    0x10d3, 0x10f6, 0x150c, 0x153a, 0x153b, 0x155a, 0x1559, 0x15a0, 0x15a1, 0x15a2, 0x15a3, 0x156f, 0x1570, 0x15b7, 0x15b8, 0x15b9, 0x15bb,
    0x15bc, 0x15bd, 0x15be, 0x15d6, 0x15d7, 0x15d8, 0x15e3, 0x0d4e, 0x0d4f, 0x0d4c, 0x0d4d, 0x15fb, 0x15fc, 0x1a1e, 0x1a1f,
]);
/// Intel 82576, I350, I210, I211 (`--igb`).
pub const IGB: (u16, u16, &[u16]) = (0x8086, 0xfffb, &[
    0x10c9, 0x10e6, 0x10e7, 0x10e8, 0x150a, 0x150d, 0x1518, 0x1526, 0x1521, 0x1522, 0x1523, 0x1524, 0x1533, 0x1536, 0x1537, 0x1538, 0x157b,
    0x157c, 0x1539,
]);
/// Intel 82599, X540, X550/X550EM, X552, X553, without the E610 (`--ixgbe`).
pub const IXGBE: (u16, u16, &[u16]) = (0x8086, 0xfffa, &[
    0x10f7, 0x10f8, 0x10f9, 0x10fb, 0x10fc, 0x1507, 0x1514, 0x1517, 0x151c, 0x1528, 0x154a, 0x154d, 0x1557, 0x1558, 0x1560, 0x1563, 0x15aa,
    0x15ab, 0x15ac, 0x15ad, 0x15ae, 0x15c2, 0x15c3, 0x15c4, 0x15c6, 0x15c7, 0x15c8, 0x15ce, 0x15d1, 0x15e4, 0x15e5,
]);
/// Intel Wi-Fi (`ultar-wlantreiber`, `ultar_iwl_pcie::cards::KNOWN`).
pub const WLAN: (u16, u16, &[u16]) = (0x8086, 0xfff9, &[0x272b, 0x2725, 0x2723, 0x7af0, 0x51f0, 0x7e40, 0xa840]);
/// Realtek RTL8168/8111, RTL8169, RTL8101 (`--rtl8168`).
pub const RTL8168: (u16, u16, &[u16]) = (0x10ec, 0xfff8, &[0x8136, 0x8161, 0x8167, 0x8168, 0x8169]);

const ALL: [(u16, u16, &[u16]); 5] = [E1000, IGB, IXGBE, WLAN, RTL8168];

/// Whether window id `id` names a family the network card `vendor:device` belongs to.
pub fn covers(id: u32, vendor: u16, device: u16) -> bool {
    ALL.iter().any(|(v, part, devices)| *v == vendor && id == (*v as u32) << 16 | *part as u32 && devices.contains(&device))
}
