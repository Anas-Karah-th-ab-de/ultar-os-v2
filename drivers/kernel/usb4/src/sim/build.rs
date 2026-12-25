//! Routers for the simulation: the Beelink's host router as read on server3 (30.11.2026) and a
//! USB4 dock with a USB3 hub, a PCIe device and a DP OUT.
#![cfg(test)]

use super::{SimAdapter, SimRouter};
use crate::regs::kind;

/// Size of an adapter configuration space in the simulation (dwords).
const ADP_DWORDS: usize = 0x100;

/// Capability chain: (offset, id, extra bits of the header) in order.
fn adapter(
    num: u8,
    typ: u32,
    cs1_extra: u32,
    cs4: u32,
    cs5: u32,
    caps: &[(u16, u8, u32)],
) -> SimAdapter {
    let mut s = vec![0u32; ADP_DWORDS];
    s[0] = 0x15ea_8087;
    s[1] = cs1_extra | caps.first().map_or(0, |c| c.0 as u32);
    s[2] = 0x0100_0000 | typ;
    s[3] = 0x8000_0000 | (num as u32) << 20;
    s[4] = cs4;
    s[5] = cs5;
    let mut lane_cap = None;
    for (i, &(off, id, extra)) in caps.iter().enumerate() {
        let next = caps.get(i + 1).map_or(0, |c| c.0 as u32);
        s[off as usize] = extra | (id as u32) << 8 | next;
        if id == crate::regs::cap::LANE {
            lane_cap = Some(off);
            // lane CS_1 without partner, as read on the Beelink
            s[off as usize + 1] = 0x5c18_001c;
        }
    }
    let hops = crate::regs::adapter::max_in_hop(cs5) as usize + 1;
    SimAdapter {
        space: s,
        path: vec![0; hops * 2],
        lane_cap,
    }
}

/// A lane adapter; `usb4` adds the USB4 port capability (lane 0 of a port).
fn lane_adapter(num: u8, usb4: bool) -> SimAdapter {
    let lane = (0x36, 0x01, 0x1c3c_0000);
    let caps: Vec<(u16, u8, u32)> = if usb4 {
        vec![(0x0a, 0x03, 0), (0x9c, 0x06, 0), lane, (0x3e, 0x05, 0)]
    } else {
        vec![(0x0a, 0x03, 0), lane, (0x3e, 0x05, 0)]
    };
    adapter(
        num,
        kind::LANE,
        0x0008_1000,
        0x83c0_0000,
        0x0000_9813,
        &caps,
    )
}

fn proto_adapter(num: u8, typ: u32, cap: u16, cs4: u32, cs5: u32) -> SimAdapter {
    adapter(
        num,
        typ,
        0x0008_0200,
        cs4,
        cs5,
        &[(cap, 0x04, 0), (cap + 1, 0x05, 0)],
    )
}

fn router(cs0: u32, cs1: u32, adapters: Vec<(u8, SimAdapter)>) -> SimRouter {
    let mut s = vec![0u32; 32];
    s[0] = cs0;
    s[1] = cs1;
    s[4] = 0x2000_10ff;
    s[6] = 0x0100_0000;
    SimRouter {
        space: s,
        adapters: adapters.into_iter().collect(),
        ..SimRouter::default()
    }
}

/// The Beelink GTi15 Ultra's host router (domain 0): lanes 1-4, DP IN 5/6, NHI 7, PCIe down
/// 8/9, USB3 down 12/13; adapters 10 and 11 inactive.
pub fn beelink_host() -> SimRouter {
    let mut a: Vec<(u8, SimAdapter)> = (1..=4).map(|n| (n, lane_adapter(n, n % 2 == 1))).collect();
    for n in [5, 6] {
        a.push((
            n,
            proto_adapter(n, kind::DP_IN, 0x39, 0x0100_000d, 0x0000_4809),
        ));
    }
    a.push((
        7,
        adapter(
            7,
            kind::NHI,
            0x0008_1000,
            0x01c0_0000,
            0x0580_580b,
            &[(0x3e, 0x05, 0)],
        ),
    ));
    for n in [8, 9] {
        a.push((
            n,
            proto_adapter(n, kind::PCIE_DOWN, 0x39, 0x0080_0000, 0x0000_4008),
        ));
    }
    for n in [10, 11] {
        a.push((n, adapter(n, kind::INACTIVE, 0, 0, 0, &[])));
    }
    for n in [12, 13] {
        a.push((
            n,
            proto_adapter(n, kind::USB3_DOWN, 0x0a, 0x0080_0000, 0x0000_4008),
        ));
    }
    let mut r = router(0x7ec2_8087, 0x1003_471b, a);
    // DP IN local capabilities (some link rate/lane bits)
    for n in [5u8, 6] {
        if let Some(ad) = r.adapters.get_mut(&n) {
            ad.space[0x39 + 4] = 0x0011_0e44;
        }
    }
    r
}

/// A USB4 dock: upstream lanes 1/2, downstream lanes 3/4, DP OUT 5 (with a monitor when
/// `monitor`), PCIe up 8, USB3 up 9; highest adapter 9, depth 1.
pub fn dock(monitor: bool) -> SimRouter {
    let mut a: Vec<(u8, SimAdapter)> = (1..=4).map(|n| (n, lane_adapter(n, n % 2 == 1))).collect();
    let mut dp = proto_adapter(5, kind::DP_OUT, 0x39, 0x0100_000d, 0x0000_4809);
    dp.space[0x39 + 4] = 0x0011_0d44;
    if monitor {
        dp.space[0x39 + 2] |= crate::regs::proto::DP_HPD;
    }
    a.push((5, dp));
    for n in [6, 7] {
        a.push((n, adapter(n, kind::INACTIVE, 0, 0, 0, &[])));
    }
    a.push((
        8,
        proto_adapter(8, kind::PCIE_UP, 0x39, 0x0080_0000, 0x0000_4008),
    ));
    a.push((
        9,
        proto_adapter(9, kind::USB3_UP, 0x0a, 0x0080_0000, 0x0000_4008),
    ));
    // vendor 8087, device 0x5786; upstream 1, highest adapter 9, depth 1, revision 0x10
    let mut r = router(0x5786_8087, 0x1010_0100 | 9 << 14 | 0x1b, a);
    static NEXT: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0x8087_5786_0000_0001);
    r.drom = crate::drom::made(
        3,
        &[
            (1, b"Example Corp\0"),
            (2, b"Dock with a long name for two reads and more\0"),
            (0x81, &[0; 40]),
        ],
    );
    r.set_uid(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    r
}

impl SimRouter {
    /// Its unique id.
    pub fn uid(&self) -> u64 {
        self.space[7] as u64 | (self.space[8] as u64) << 32
    }

    /// Gives it another one.
    pub fn set_uid(&mut self, uid: u64) {
        (self.space[7], self.space[8]) = (uid as u32, (uid >> 32) as u32);
    }
}
