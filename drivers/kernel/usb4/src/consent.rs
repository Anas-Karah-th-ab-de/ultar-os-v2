//! Who gets a PCIe tunnel (OFFEN-PLAN 4.10). Over it a device reaches memory – as far as its IOMMU domain goes – and
//! names itself whatever it likes, so that the kernel starts the driver for that name. USB3 and DisplayPort are given to everybody;
//! PCIe only after a person said yes to this very device, known by the unique id of its router.
//!
//! The id is what the device says about itself. A copy of a dock somebody trusts would be let in as well: the yes is
//! a decision about ports and plugs, the protection behind it stays the IOMMU.

use crate::chan::Cfg;
use crate::cm::Cm;
use crate::regs::kind;
use crate::route::Route;
use crate::router::Router;
use crate::tunnel::Kind;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Which devices get a PCIe tunnel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    /// None.
    Never,
    /// Those a person allowed.
    #[default]
    Asked,
    /// Every one (checks on the bench).
    Always,
}

/// A device that has PCIe functions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Where it is.
    pub route: Route,
    /// Its unique id.
    pub uid: u64,
    /// Its vendor.
    pub vendor: u16,
    /// Its model.
    pub device: u16,
    /// What it calls itself (empty: nothing).
    pub name: String,
}

/// Most devices allowed at a time (a list that grows without end would be one somebody fills).
pub const ALLOWED_MOST: usize = 64;

impl Cm {
    /// Whether router `child` may have a PCIe tunnel.
    fn may(&self, child: Route) -> bool {
        match self.policy.pcie {
            Access::Never => false,
            Access::Always => true,
            Access::Asked => self
                .routers
                .get(&child)
                .is_some_and(|r| r.uid != 0 && self.allowed.contains(&r.uid)),
        }
    }

    /// Whether a PCIe tunnel leaves the host at its `n`-th USB4 port.
    pub fn pcie_at(&self, n: usize) -> bool {
        let down = self
            .routers
            .get(&Route::HOST)
            .and_then(|h| h.of_kind(kind::PCIE_DOWN).nth(n))
            .map(|a| a.num);
        down.is_some_and(|d| {
            self.tunnels
                .iter()
                .any(|t| t.kind == Kind::Pcie && t.src == (Route::HOST, d))
        })
    }

    fn has_pcie(&self, r: Route) -> bool {
        self.tunnels
            .iter()
            .any(|t| t.kind == Kind::Pcie && t.dst.0 == r)
    }

    /// The PCIe tunnel of `child`, if it may have one. Behind a device without one there is none either: its functions
    /// would hang from a switch nobody reaches.
    pub(crate) fn pcie_for(&mut self, c: &mut impl Cfg, child: Route) {
        let Some((parent, p)) = child.parent() else {
            return;
        };
        if self.has_pcie(child) || parent != Route::HOST && !self.has_pcie(parent) {
            return;
        }
        if self.may(child) {
            self.simple_tunnel(
                c,
                Kind::Pcie,
                (parent, p),
                child,
                (kind::PCIE_DOWN, kind::PCIE_UP),
            );
        } else if self.policy.pcie == Access::Asked {
            if let Some(w) = self.waiting().into_iter().find(|w| w.route == child) {
                self.note(format!(
                    "router {child} {:016x}: pcie waits for a yes",
                    w.uid
                ));
            }
        }
    }

    /// PCIe for every router, those near the host first.
    fn pcie_for_all(&mut self, c: &mut impl Cfg) {
        let mut all: Vec<Route> = self
            .routers
            .keys()
            .copied()
            .filter(|r| *r != Route::HOST)
            .collect();
        all.sort_by_key(|r| r.depth());
        all.into_iter().for_each(|r| self.pcie_for(c, r));
    }

    fn devices(&self, pick: impl Fn(&Router) -> bool) -> Vec<Device> {
        let routers = self
            .routers
            .values()
            .filter(|r| r.route != Route::HOST && r.of_kind(kind::PCIE_UP).next().is_some());
        let one = |r: &Router| Device {
            route: r.route,
            uid: r.uid,
            vendor: r.vendor,
            device: r.device,
            name: r.name.clone(),
        };
        routers.filter(|r| pick(r)).map(one).collect()
    }

    /// Devices somebody could say yes to.
    pub fn waiting(&self) -> Vec<Device> {
        self.devices(|r| {
            self.policy.pcie == Access::Asked
                && !self.has_pcie(r.route)
                && !self.allowed.contains(&r.uid)
        })
    }

    /// Devices with a PCIe tunnel.
    pub fn tunneled(&self) -> Vec<Device> {
        self.devices(|r| self.has_pcie(r.route))
    }

    /// The USB4 port of the host (counted) that `r` hangs from.
    pub fn host_port(&self, r: Route) -> Option<usize> {
        let host = self.routers.get(&Route::HOST)?;
        host.port_index(r.first()?)
    }

    /// The device `uid` may have PCIe, now and whenever it comes. `false`: no valid id, or the list is full.
    pub fn allow(&mut self, c: &mut impl Cfg, uid: u64) -> bool {
        if uid == 0
            || uid == u64::MAX
            || !self.allowed.contains(&uid) && self.allowed.len() >= ALLOWED_MOST
        {
            return false;
        }
        if !self.allowed.contains(&uid) {
            self.allowed.push(uid);
        }
        self.pcie_for_all(c);
        true
    }

    /// The device `uid` may not have PCIe any more; its tunnel and those behind it go.
    pub fn forbid(&mut self, c: &mut impl Cfg, uid: u64) {
        self.allowed.retain(|u| *u != uid);
        let tops: Vec<Route> = self
            .routers
            .values()
            .filter(|r| r.uid == uid && r.route != Route::HOST)
            .map(|r| r.route)
            .collect();
        self.drop_pcie(c, |r| tops.iter().any(|t| r.is_below(*t)));
    }

    /// Changes who gets PCIe, now and from here on.
    pub fn set_access(&mut self, c: &mut impl Cfg, access: Access) {
        self.policy.pcie = access;
        if access != Access::Always {
            let gone: Vec<Route> = self
                .routers
                .keys()
                .copied()
                .filter(|r| *r != Route::HOST && !self.may(*r))
                .collect();
            self.drop_pcie(c, |r| gone.iter().any(|t| r.is_below(*t)));
        }
        self.pcie_for_all(c);
    }

    fn drop_pcie(&mut self, c: &mut impl Cfg, pick: impl Fn(Route) -> bool) {
        self.drop_where(c, |t| t.kind == Kind::Pcie && pick(t.dst.0), &|_| false);
    }
}
