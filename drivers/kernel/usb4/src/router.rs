//! Reading a router: its header and every adapter with its capabilities.

use crate::chan::Cfg;
use crate::ctl::{ErrorCode, Space};
use crate::error::{Error, Result};
use crate::regs::{adapter, cap, kind, lane, router};
use crate::route::Route;
use alloc::string::String;
use alloc::vec::Vec;

/// Most capabilities followed in one list (protects against loops).
const MAX_CAPS: usize = 16;

/// One adapter of a router.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    /// Adapter number.
    pub num: u8,
    /// Type ([`crate::regs::kind`]).
    pub kind: u32,
    /// Offset of the lane adapter capability.
    pub lane_cap: Option<u16>,
    /// Offset of the USB4 port capability (lane 0 of a USB4 port).
    pub usb4_cap: Option<u16>,
    /// Offset of the adapter-specific capability (protocol adapters).
    pub proto_cap: Option<u16>,
    /// Highest input hop id.
    pub max_in_hop: u16,
    /// Highest output hop id.
    pub max_out_hop: u16,
    /// Total buffers.
    pub buffers: u16,
    /// Locked (lane adapters after reset).
    pub locked: bool,
}

/// One router.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Router {
    /// Route string.
    pub route: Route,
    /// Vendor id.
    pub vendor: u16,
    /// Device id.
    pub device: u16,
    /// Upstream adapter.
    pub upstream: u8,
    /// USB4 version of the router (0x10 = 1.0, 0x20 = 2.0).
    pub usb4v: u8,
    /// Its unique id (0: it named none).
    pub uid: u64,
    /// Maker and model, as it names them ([`crate::drom`]; empty: it does not).
    pub name: String,
    /// Adapters that exist (inactive ones are left out).
    pub adapters: Vec<Adapter>,
}

impl Router {
    /// Adapter by number.
    pub fn adapter(&self, num: u8) -> Option<&Adapter> {
        self.adapters.iter().find(|a| a.num == num)
    }

    /// Adapters of one type, by number.
    pub fn of_kind(&self, k: u32) -> impl Iterator<Item = &Adapter> {
        self.adapters.iter().filter(move |a| a.kind == k)
    }

    /// Lane 0 adapters of the USB4 ports facing away from the host, in order.
    pub fn downstream_ports(&self) -> impl Iterator<Item = &Adapter> {
        let up = self.upstream;
        self.adapters
            .iter()
            .filter(move |a| a.usb4_cap.is_some() && a.num != up && a.num != up.wrapping_sub(1))
    }

    /// Index of the USB4 port whose lane 0 is `num` among [`Router::downstream_ports`]; the n-th
    /// USB3 and PCIe downstream adapters belong to the n-th port.
    pub fn port_index(&self, num: u8) -> Option<usize> {
        self.downstream_ports().position(|a| a.num == num)
    }

    /// Reads header and adapters of a configured router.
    pub fn read(c: &mut impl Cfg, route: Route) -> Result<Router> {
        let mut r = Router::read_header(c, route)?;
        r.read_adapters(c)?;
        Ok(r)
    }

    /// Reads the router configuration space only. A router that is not configured yet (no valid
    /// topology id) answers nothing else: the Beelink's host router dropped adapter and path
    /// reads until then (30.11.2026).
    pub fn read_header(c: &mut impl Cfg, route: Route) -> Result<Router> {
        let h = c.read(route, Space::Router, 0, router::CS_0, 5)?;
        Ok(Router {
            route,
            vendor: h[0] as u16,
            device: (h[0] >> 16) as u16,
            upstream: router::upstream(h[1]),
            usb4v: (h[4] >> 24) as u8,
            uid: 0,
            name: String::new(),
            adapters: Vec::new(),
        })
    }

    /// Reads the unique id and every adapter (after the router was configured).
    pub fn read_adapters(&mut self, c: &mut impl Cfg) -> Result<()> {
        let id = c.read(self.route, Space::Router, 0, router::CS_7, 2)?;
        self.uid = match (id[0] as u64) | (id[1] as u64) << 32 {
            u64::MAX => 0,
            uid => uid,
        };
        let cs1 = c.read1(self.route, Space::Router, 0, router::CS_1)?;
        self.adapters.clear();
        for num in 1..=router::max_adapter(cs1) {
            if let Some(a) = read_adapter(c, self.route, num)? {
                self.adapters.push(a);
            }
        }
        Ok(())
    }

    /// Lane state of a lane adapter.
    pub fn lane_state(&self, c: &mut impl Cfg, num: u8) -> Result<lane::State> {
        let a = self.adapter(num).ok_or(Error::NoAdapter)?;
        let at = a.lane_cap.ok_or(Error::NoAdapter)?;
        Ok(lane::state(c.read1(
            self.route,
            Space::Adapter,
            num,
            at + lane::CS_1,
        )?))
    }
}

/// One adapter, `None` when it does not exist or is inactive.
fn read_adapter(c: &mut impl Cfg, route: Route, num: u8) -> Result<Option<Adapter>> {
    let h = match c.read(route, Space::Adapter, num, adapter::CS_0, 6) {
        Ok(h) => h,
        Err(Error::Router(ErrorCode::NO_ADAPTER | ErrorCode::ADDRESS)) => return Ok(None),
        Err(e) => return Err(e),
    };
    let k = adapter::kind(h[2]);
    if k == kind::INACTIVE {
        return Ok(None);
    }
    let mut a = Adapter {
        num,
        kind: k,
        lane_cap: None,
        usb4_cap: None,
        proto_cap: None,
        max_in_hop: adapter::max_in_hop(h[5]),
        max_out_hop: adapter::max_out_hop(h[5]),
        buffers: adapter::total_buffers(h[4]),
        locked: h[4] & adapter::CS_4_LOCK != 0,
    };
    let mut at = cap::next(h[1]);
    for _ in 0..MAX_CAPS {
        if at == 0 {
            break;
        }
        let ch = c.read1(route, Space::Adapter, num, at)?;
        match cap::id(ch) {
            cap::LANE => a.lane_cap = Some(at),
            cap::USB4_PORT => a.usb4_cap = Some(at),
            cap::ADAPTER => a.proto_cap = Some(at),
            _ => {}
        }
        at = cap::next(ch);
    }
    Ok(Some(a))
}
