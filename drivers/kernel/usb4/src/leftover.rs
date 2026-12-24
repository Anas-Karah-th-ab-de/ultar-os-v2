//! What a manager before this one left in a router: tunnels the firmware built before the system started. This manager
//! does not know them – whom they serve, which hop ids they use –, and a PCIe tunnel among them would be one nobody
//! said yes to ([`crate::consent`]). So they go first: the protocol adapters off, then every path entry but the control
//! ones. What the devices need is built anew.

use crate::chan::Cfg;
use crate::ctl::Space;
use crate::error::Result;
use crate::regs::{kind, proto};
use crate::router::Router;

/// Hop ids below this belong to the control channel.
const FIRST: u16 = 8;

/// Takes down what is on in the router `r` (configured, adapters read); how many adapters were on.
pub fn clear(c: &mut impl Cfg, r: &Router) -> Result<usize> {
    let mut on = 0;
    for a in &r.adapters {
        let Some(cap) = a.proto_cap else { continue };
        // "on" is bit 31 for all of them, bit 30 the second part (USB3 valid, AUX)
        let bits = match a.kind {
            kind::PCIE_DOWN | kind::PCIE_UP => proto::PE,
            kind::USB3_DOWN | kind::USB3_UP => proto::PE | proto::USB3_V,
            kind::DP_IN | kind::DP_OUT => proto::DP_VE | proto::DP_AE,
            _ => continue,
        };
        if c.read1(r.route, Space::Adapter, a.num, cap + proto::CS_0)? & bits != 0 {
            c.modify(r.route, Space::Adapter, a.num, cap + proto::CS_0, bits, 0)?;
            on += 1;
        }
    }
    if on > 0 {
        for a in r.adapters.iter().filter(|a| a.kind != kind::NHI) {
            for hop in FIRST..=a.max_in_hop {
                c.write(r.route, Space::Path, a.num, hop * 2, &[0, 0])?;
            }
        }
    }
    Ok(on)
}
