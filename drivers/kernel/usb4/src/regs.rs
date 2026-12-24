//! Register layout of the configuration spaces (USB4 specification, chapter "Configuration
//! Spaces"). Offsets are in dwords. Values in the comments were read on the Beelink's host router
//! (server3, 30.11.2026) and are the test data of the simulation.

/// Router configuration space.
pub mod router {
    /// Vendor id (15:0), device id (31:16). Beelink host router: `0x7ec28087`.
    pub const CS_0: u16 = 0;
    /// Next capability (7:0), upstream adapter (13:8), highest adapter number (19:14), depth
    /// (22:20), revision (31:24). Beelink: `0x1003471b` (upstream 7, highest 13).
    pub const CS_1: u16 = 1;
    /// Topology id, low dword.
    pub const CS_2: u16 = 2;
    /// Topology id, high part (22:0); bit 31: topology id valid.
    pub const CS_3: u16 = 3;
    /// Notification timeout (7:0), USB4 version of the connection manager (15:8), USB4 version of
    /// the router (31:24).
    pub const CS_4: u16 = 4;
    /// Router control: tunneling on bits and configuration valid.
    pub const CS_5: u16 = 5;
    /// Router status: router ready, configuration ready.
    pub const CS_6: u16 = 6;
    /// Unique id of the router (two dwords, the low one first).
    pub const CS_7: u16 = 7;
    /// First data dword of a router operation (16 dwords).
    pub const CS_9: u16 = 9;
    /// Metadata of a router operation.
    pub const CS_25: u16 = 25;
    /// Opcode (15:0), status (29:24), not supported (30), operation valid (31).
    pub const CS_26: u16 = 26;

    /// [`CS_3`]: topology id valid.
    pub const CS_3_VALID: u32 = 1 << 31;
    /// [`CS_5`]: PCIe tunneling on.
    pub const CS_5_PTO: u32 = 1 << 24;
    /// [`CS_5`]: USB3 tunneling on.
    pub const CS_5_UTO: u32 = 1 << 25;
    /// [`CS_5`]: configuration valid.
    pub const CS_5_CV: u32 = 1 << 31;
    /// [`CS_6`]: router ready.
    pub const CS_6_RR: u32 = 1 << 24;
    /// [`CS_6`]: configuration ready.
    pub const CS_6_CR: u32 = 1 << 25;
    /// [`CS_26`]: operation not supported.
    pub const CS_26_ONS: u32 = 1 << 30;
    /// [`CS_26`]: operation valid (set by the manager, cleared by the router when done).
    pub const CS_26_OV: u32 = 1 << 31;

    /// USB4 version 1.0 as the manager writes it into [`CS_4`].
    pub const CMUV_1_0: u32 = 0x10;

    /// Router operation: is this DP IN adapter free for the manager?
    pub const OP_QUERY_DP_RESOURCE: u16 = 0x10;
    /// Router operation: take the DP IN adapter for the manager.
    pub const OP_ALLOC_DP_RESOURCE: u16 = 0x11;
    /// Router operation: give the DP IN adapter back.
    pub const OP_DEALLOC_DP_RESOURCE: u16 = 0x12;
    /// Router operation: read the DROM (metadata: dword 14:2, how many 18:15, 0 = 16; the data from [`CS_9`] on).
    pub const OP_DROM_READ: u16 = 0x24;

    /// Upstream adapter from [`CS_1`].
    pub fn upstream(cs1: u32) -> u8 {
        ((cs1 >> 8) & 0x3f) as u8
    }

    /// Highest adapter number from [`CS_1`].
    pub fn max_adapter(cs1: u32) -> u8 {
        ((cs1 >> 14) & 0x3f) as u8
    }

    /// Depth from [`CS_1`].
    pub fn depth(cs1: u32) -> u8 {
        ((cs1 >> 20) & 7) as u8
    }
}

/// Adapter configuration space.
pub mod adapter {
    /// Vendor id (15:0), device id (31:16).
    pub const CS_0: u16 = 0;
    /// Next capability (7:0).
    pub const CS_1: u16 = 1;
    /// Adapter type (23:0).
    pub const CS_2: u16 = 2;
    /// Adapter number (25:20).
    pub const CS_3: u16 = 3;
    /// Flow-control buffers (9:0), total buffers (29:20), lock (31).
    pub const CS_4: u16 = 4;
    /// Highest input hop id (10:0), highest output hop id (21:11), hot plug disabled (31).
    pub const CS_5: u16 = 5;

    /// [`CS_4`]: the adapter is locked (lane adapters after reset).
    pub const CS_4_LOCK: u32 = 1 << 31;

    /// Adapter type of [`CS_2`].
    pub fn kind(cs2: u32) -> u32 {
        cs2 & 0x00ff_ffff
    }

    /// Total buffers from [`CS_4`].
    pub fn total_buffers(cs4: u32) -> u16 {
        ((cs4 >> 20) & 0x3ff) as u16
    }

    /// Highest input hop id from [`CS_5`].
    pub fn max_in_hop(cs5: u32) -> u16 {
        (cs5 & 0x7ff) as u16
    }

    /// Highest output hop id from [`CS_5`].
    pub fn max_out_hop(cs5: u32) -> u16 {
        ((cs5 >> 11) & 0x7ff) as u16
    }
}

/// Adapter types ([`adapter::CS_2`]).
pub mod kind {
    /// Not used.
    pub const INACTIVE: u32 = 0;
    /// Lane adapter (one lane of a USB4 port).
    pub const LANE: u32 = 0x00_0001;
    /// Host interface adapter (the NHI).
    pub const NHI: u32 = 0x00_0002;
    /// DisplayPort IN (the source side, on the host router).
    pub const DP_IN: u32 = 0x0e_0101;
    /// DisplayPort OUT (the sink side, on docks and monitors).
    pub const DP_OUT: u32 = 0x0e_0102;
    /// PCIe downstream adapter.
    pub const PCIE_DOWN: u32 = 0x10_0101;
    /// PCIe upstream adapter.
    pub const PCIE_UP: u32 = 0x10_0102;
    /// USB3 downstream adapter.
    pub const USB3_DOWN: u32 = 0x20_0101;
    /// USB3 upstream adapter.
    pub const USB3_UP: u32 = 0x20_0102;
}

/// Capability ids and header.
pub mod cap {
    /// Lane adapter capability.
    pub const LANE: u8 = 0x01;
    /// Time management unit.
    pub const TMU: u8 = 0x03;
    /// Adapter-specific capability of protocol adapters.
    pub const ADAPTER: u8 = 0x04;
    /// Vendor-specific capability.
    pub const VENDOR: u8 = 0x05;
    /// USB4 port capability.
    pub const USB4_PORT: u8 = 0x06;

    /// Next pointer of a capability header.
    pub fn next(h: u32) -> u16 {
        (h & 0xff) as u16
    }

    /// Id of a capability header.
    pub fn id(h: u32) -> u8 {
        ((h >> 8) & 0xff) as u8
    }
}

/// Lane adapter capability (relative offsets).
pub mod lane {
    /// Supported speeds (19:16) and widths (25:20).
    pub const CS_0: u16 = 0;
    /// Target and current speed/width, lane disable, lane bonding, adapter state (29:26).
    pub const CS_1: u16 = 1;
    /// [`CS_1`]: lane disabled.
    pub const CS_1_LD: u32 = 1 << 14;

    /// Adapter state of [`CS_1`].
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum State {
        /// Disabled.
        Disabled,
        /// Training.
        Training,
        /// Link up (CL0).
        Up,
        /// Low power states (CL0s, CL1, CL2).
        LowPower,
        /// No partner.
        Unplugged,
        /// A value the specification does not name.
        Other(u8),
    }

    /// State field of [`CS_1`]. Beelink lane 1 without a partner: `0x5c18001c` = unplugged.
    pub fn state(cs1: u32) -> State {
        match ((cs1 >> 26) & 0xf) as u8 {
            0 => State::Disabled,
            1 => State::Training,
            2 => State::Up,
            3..=6 => State::LowPower,
            7 => State::Unplugged,
            v => State::Other(v),
        }
    }

    /// Current speed (generation code) of [`CS_1`].
    pub fn speed(cs1: u32) -> u8 {
        ((cs1 >> 16) & 0xf) as u8
    }

    /// Current width of [`CS_1`] (1 = single lane, 2 = dual lane).
    pub fn width(cs1: u32) -> u8 {
        ((cs1 >> 20) & 0x3f) as u8
    }
}

/// USB4 port capability (relative offsets).
pub mod port {
    /// Port control: port configured (3).
    pub const CS_19: u16 = 19;
    /// [`CS_19`]: the USB4 port is configured.
    pub const CS_19_PC: u32 = 1 << 3;
}

/// Adapter-specific capability of protocol adapters (relative offsets).
pub mod proto {
    /// PCIe: path enable (31). USB3: valid (30), path enable (31). DP: video hop id (26:16), AUX
    /// enable (30), video enable (31).
    pub const CS_0: u16 = 0;
    /// DP: AUX TX hop id (10:0), AUX RX hop id (21:11).
    pub const DP_CS_1: u16 = 1;
    /// DP: hot plug detect (6) on DP IN and DP OUT.
    pub const DP_CS_2: u16 = 2;
    /// DP: the adapter's own capabilities (link rate, lanes).
    pub const DP_LOCAL_CAP: u16 = 4;
    /// DP: the capabilities of the other end, written by the manager.
    pub const DP_REMOTE_CAP: u16 = 5;

    /// [`CS_0`]: path enable (PCIe, USB3).
    pub const PE: u32 = 1 << 31;
    /// [`CS_0`]: valid (USB3).
    pub const USB3_V: u32 = 1 << 30;
    /// [`CS_0`]: video enable (DP).
    pub const DP_VE: u32 = 1 << 31;
    /// [`CS_0`]: AUX enable (DP).
    pub const DP_AE: u32 = 1 << 30;
    /// [`DP_CS_2`]: hot plug detect.
    pub const DP_HPD: u32 = 1 << 6;
}

/// One entry of a path configuration space (two dwords at `2 * in_hop`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HopEntry {
    /// Hop id on the next link (or the out hop of the last adapter).
    pub next_hop: u16,
    /// Adapter the packets leave through.
    pub out_port: u8,
    /// Buffers granted to this hop.
    pub credits: u8,
    /// The entry is in use.
    pub enable: bool,
    /// Weight for the scheduler.
    pub weight: u8,
    /// Priority (0..=7).
    pub priority: u8,
    /// Flow control on the ingress side.
    pub ingress_fc: bool,
    /// Flow control on the egress side.
    pub egress_fc: bool,
}

impl HopEntry {
    /// The two dwords.
    pub fn encode(&self) -> [u32; 2] {
        let d0 = (self.next_hop as u32 & 0x7ff)
            | (self.out_port as u32 & 0x3f) << 11
            | (self.credits as u32 & 0x7f) << 17
            | (self.enable as u32) << 31;
        let d1 = (self.weight as u32 & 0xf)
            | (self.priority as u32 & 7) << 8
            | (self.ingress_fc as u32) << 24
            | (self.egress_fc as u32) << 25;
        [d0, d1]
    }

    /// From the two dwords.
    pub fn decode(d: [u32; 2]) -> HopEntry {
        HopEntry {
            next_hop: (d[0] & 0x7ff) as u16,
            out_port: ((d[0] >> 11) & 0x3f) as u8,
            credits: ((d[0] >> 17) & 0x7f) as u8,
            enable: d[0] & (1 << 31) != 0,
            weight: (d[1] & 0xf) as u8,
            priority: ((d[1] >> 8) & 7) as u8,
            ingress_fc: d[1] & (1 << 24) != 0,
            egress_fc: d[1] & (1 << 25) != 0,
        }
    }
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn beelink_readout_decodes() {
        assert_eq!(router::upstream(0x1003_471b), 7);
        assert_eq!(router::max_adapter(0x1003_471b), 13);
        assert_eq!(router::depth(0x1003_471b), 0);
        assert_eq!(adapter::kind(0x0100_0001), kind::LANE);
        assert_eq!(adapter::kind(0x010e_0101), kind::DP_IN);
        assert_eq!(adapter::kind(0x0100_0002), kind::NHI);
        assert_eq!(adapter::kind(0x0110_0101), kind::PCIE_DOWN);
        assert_eq!(adapter::kind(0x0120_0101), kind::USB3_DOWN);
        assert_eq!(adapter::total_buffers(0x83c0_0000), 60);
        assert_ne!(0x83c0_0000 & adapter::CS_4_LOCK, 0);
        assert_eq!(adapter::max_in_hop(0x9813), 19);
        assert_eq!(adapter::max_out_hop(0x9813), 19);
        assert_eq!(lane::state(0x5c18_001c), lane::State::Unplugged);
        assert_eq!(cap::id(0x1c3c_013e), cap::LANE);
        assert_eq!(cap::next(0x1c3c_013e), 0x3e);
    }

    #[test]
    fn control_path_entry_of_lane_1() {
        // path space of lane adapter 1, hop 1 (Beelink, Linux running): to the control adapter
        let e = HopEntry::decode([0x8004_0001, 0x2100_0001]);
        assert!(e.enable);
        assert_eq!((e.next_hop, e.out_port, e.credits, e.weight), (1, 0, 2, 1));
        assert!(e.ingress_fc && !e.egress_fc);
        let back = e.encode();
        assert_eq!(back[0], 0x8004_0001);
        // bit 29 of the second dword is not modelled
        assert_eq!(back[1], 0x0100_0001);
    }
}
