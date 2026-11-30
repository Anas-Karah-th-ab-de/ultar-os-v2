//! Tunnels: USB3, PCIe and DisplayPort traffic carried over USB4 links.
//!
//! A tunnel joins a protocol adapter on one router with its partner on another: USB3 and PCIe
//! from a downstream adapter of the parent router to the upstream adapter of the router below,
//! DisplayPort from a DP IN adapter of the host router to a DP OUT adapter anywhere below. Each
//! direction is a [`Path`]; DisplayPort has three (video, AUX out, AUX back).

use crate::chan::Cfg;
use crate::ctl::Space;
use crate::error::{Error, Result};
use crate::hopid::{fixed, Hops};
use crate::ops;
use crate::path::{Link, Params, Path};
use crate::regs::{proto, router};
use crate::route::Route;
use crate::router::Router;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

/// Scheduling of PCIe paths.
pub const PCIE: Params = Params {
    priority: 3,
    weight: 1,
    credits: 16,
};
/// Scheduling of USB3 paths.
pub const USB3: Params = Params {
    priority: 3,
    weight: 2,
    credits: 14,
};
/// Scheduling of the DP main link.
pub const DP_VIDEO: Params = Params {
    priority: 1,
    weight: 1,
    credits: 12,
};
/// Scheduling of DP AUX.
pub const DP_AUX: Params = Params {
    priority: 2,
    weight: 1,
    credits: 1,
};

/// What a tunnel carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// USB 3 (SuperSpeed) to the dock's hub.
    Usb3,
    /// PCIe (devices in the dock or behind it).
    Pcie,
    /// DisplayPort to a monitor.
    Dp,
}

impl Kind {
    /// Name for reports.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Usb3 => "usb3",
            Kind::Pcie => "pcie",
            Kind::Dp => "dp",
        }
    }
}

/// The routers the manager knows.
pub type Topo = BTreeMap<Route, Router>;

/// One tunnel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tunnel {
    /// Kind.
    pub kind: Kind,
    /// Source adapter (downstream adapter, DP IN).
    pub src: (Route, u8),
    /// Destination adapter (upstream adapter, DP OUT).
    pub dst: (Route, u8),
    /// Paths.
    pub paths: Vec<Path>,
    /// Protocol adapters enabled.
    pub active: bool,
}

/// Links from `top` down to `below` (a router under it).
pub fn links_down(t: &Topo, top: Route, below: Route) -> Result<Vec<Link>> {
    let mut steps = Vec::new();
    let mut r = below;
    while r != top {
        let (parent, port) = r.parent().ok_or(Error::NoAdapter)?;
        let p = t.get(&parent).ok_or(Error::NoAdapter)?;
        let ch = t.get(&r).ok_or(Error::NoAdapter)?;
        let out = p.adapter(port).ok_or(Error::NoAdapter)?;
        let inp = ch.adapter(ch.upstream).ok_or(Error::NoAdapter)?;
        steps.push(Link {
            from: parent,
            out: port,
            out_max: out.max_out_hop,
            to: r,
            inp: ch.upstream,
            in_max: inp.max_in_hop,
        });
        r = parent;
    }
    steps.reverse();
    Ok(steps)
}

/// The same links walked upwards.
pub fn links_up(t: &Topo, top: Route, below: Route) -> Result<Vec<Link>> {
    let mut v: Vec<Link> = links_down(t, top, below)?
        .into_iter()
        .map(|l| {
            let back_out = t
                .get(&l.to)
                .and_then(|r| r.adapter(l.inp))
                .map_or(0, |a| a.max_out_hop);
            let back_in = t
                .get(&l.from)
                .and_then(|r| r.adapter(l.out))
                .map_or(0, |a| a.max_in_hop);
            Link {
                from: l.to,
                out: l.inp,
                out_max: back_out,
                to: l.from,
                inp: l.out,
                in_max: back_in,
            }
        })
        .collect();
    v.reverse();
    Ok(v)
}

/// Lowers each hop's credits to the buffers of its ingress adapter.
fn fit_credits(t: &Topo, p: &mut Path) {
    for h in &mut p.hops {
        let have = t
            .get(&h.route)
            .and_then(|r| r.adapter(h.in_port))
            .map_or(0, |a| a.buffers);
        if have != 0 {
            h.credits = h.credits.min(have.min(127) as u8);
        }
    }
}

fn plan(
    t: &Topo,
    ids: &mut Hops,
    name: &'static str,
    from: (Route, u8, u16),
    to: (Route, u8, u16),
    params: Params,
) -> Result<Path> {
    let links = if from.0 == to.0 {
        Vec::new()
    } else if to.0.depth() > from.0.depth() {
        links_down(t, from.0, to.0)?
    } else {
        links_up(t, to.0, from.0)?
    };
    let mut p = Path::plan(name, from, &links, (to.1, to.2), params, ids)?;
    fit_credits(t, &mut p);
    Ok(p)
}

impl Tunnel {
    /// Plans a USB3 or PCIe tunnel between `down` (parent) and `up` (child).
    pub fn plan_simple(
        t: &Topo,
        ids: &mut Hops,
        kind: Kind,
        down: (Route, u8),
        up: (Route, u8),
    ) -> Result<Tunnel> {
        let (hop, params, names) = match kind {
            Kind::Usb3 => (fixed::USB3, USB3, ["usb3 down", "usb3 up"]),
            Kind::Pcie => (fixed::PCIE, PCIE, ["pcie down", "pcie up"]),
            Kind::Dp => return Err(Error::Unsupported),
        };
        let a = plan(
            t,
            ids,
            names[0],
            (down.0, down.1, hop),
            (up.0, up.1, hop),
            params,
        )?;
        let b = match plan(
            t,
            ids,
            names[1],
            (up.0, up.1, hop),
            (down.0, down.1, hop),
            params,
        ) {
            Ok(b) => b,
            Err(e) => {
                a.free(ids);
                return Err(e);
            }
        };
        Ok(Tunnel {
            kind,
            src: down,
            dst: up,
            paths: alloc::vec![a, b],
            active: false,
        })
    }

    /// Plans a DisplayPort tunnel from DP IN `inp` to DP OUT `out`.
    pub fn plan_dp(t: &Topo, ids: &mut Hops, inp: (Route, u8), out: (Route, u8)) -> Result<Tunnel> {
        let mut paths = Vec::new();
        let plans = [
            ("dp video", inp, out, fixed::DP_VIDEO, DP_VIDEO),
            ("dp aux out", inp, out, fixed::DP_AUX, DP_AUX),
            ("dp aux back", out, inp, fixed::DP_AUX, DP_AUX),
        ];
        for (name, a, b, hop, params) in plans {
            match plan(t, ids, name, (a.0, a.1, hop), (b.0, b.1, hop), params) {
                Ok(p) => paths.push(p),
                Err(e) => {
                    paths.iter().for_each(|p: &Path| p.free(ids));
                    return Err(e);
                }
            }
        }
        Ok(Tunnel {
            kind: Kind::Dp,
            src: inp,
            dst: out,
            paths,
            active: false,
        })
    }

    /// Writes the paths and enables the protocol adapters.
    pub fn activate(&mut self, c: &mut impl Cfg, t: &Topo) -> Result<()> {
        if self.kind == Kind::Dp {
            dp_prepare(c, t, self.src, self.dst)?;
        }
        for p in &mut self.paths {
            p.activate(c)?;
        }
        for end in [self.src, self.dst] {
            enable(c, t, self.kind, end, true)?;
        }
        self.active = true;
        Ok(())
    }

    /// Disables the adapters and clears the paths; routers in `gone` are skipped.
    pub fn deactivate(&mut self, c: &mut impl Cfg, t: &Topo, gone: &dyn Fn(Route) -> bool) {
        for end in [self.src, self.dst] {
            if !gone(end.0) {
                let _ = enable(c, t, self.kind, end, false);
            }
        }
        for p in &mut self.paths {
            p.deactivate(c, gone);
        }
        if self.kind == Kind::Dp && !gone(self.src.0) {
            let _ = ops::run(
                c,
                self.src.0,
                router::OP_DEALLOC_DP_RESOURCE,
                self.src.1 as u32,
            );
        }
        self.active = false;
    }

    /// Gives the hop ids back.
    pub fn free(&self, ids: &mut Hops) {
        self.paths.iter().for_each(|p| p.free(ids));
    }

    /// Whether the tunnel touches a router.
    pub fn touches(&self, r: Route) -> bool {
        self.paths
            .iter()
            .any(|p| p.hops.iter().any(|h| h.route == r))
    }
}

fn proto_cap(t: &Topo, at: (Route, u8)) -> Result<u16> {
    t.get(&at.0)
        .and_then(|r| r.adapter(at.1))
        .and_then(|a| a.proto_cap)
        .ok_or(Error::NoAdapter)
}

/// Turns the protocol side of an adapter on or off.
fn enable(c: &mut impl Cfg, t: &Topo, kind: Kind, at: (Route, u8), on: bool) -> Result<()> {
    let cap = proto_cap(t, at)?;
    let bits = match kind {
        Kind::Pcie => proto::PE,
        Kind::Usb3 => proto::PE | proto::USB3_V,
        Kind::Dp => proto::DP_VE | proto::DP_AE,
    };
    let (clear, set) = if on { (0, bits) } else { (bits, 0) };
    c.modify(at.0, Space::Adapter, at.1, cap + proto::CS_0, clear, set)
        .map(|_| ())
}

/// DP before the paths: take the DP IN for the manager, exchange the capabilities of both ends,
/// tell both adapters their hop ids.
fn dp_prepare(c: &mut impl Cfg, t: &Topo, inp: (Route, u8), out: (Route, u8)) -> Result<()> {
    ops::run(c, inp.0, router::OP_ALLOC_DP_RESOURCE, inp.1 as u32)?;
    let ci = proto_cap(t, inp)?;
    let co = proto_cap(t, out)?;
    let in_cap = c.read1(inp.0, Space::Adapter, inp.1, ci + proto::DP_LOCAL_CAP)?;
    let out_cap = c.read1(out.0, Space::Adapter, out.1, co + proto::DP_LOCAL_CAP)?;
    c.write(
        inp.0,
        Space::Adapter,
        inp.1,
        ci + proto::DP_REMOTE_CAP,
        &[out_cap],
    )?;
    c.write(
        out.0,
        Space::Adapter,
        out.1,
        co + proto::DP_REMOTE_CAP,
        &[in_cap],
    )?;
    for (at, cap) in [(inp, ci), (out, co)] {
        let video = (fixed::DP_VIDEO as u32) << 16;
        c.modify(
            at.0,
            Space::Adapter,
            at.1,
            cap + proto::CS_0,
            0x07ff << 16,
            video,
        )?;
        let aux = fixed::DP_AUX as u32 | (fixed::DP_AUX as u32) << 11;
        c.modify(
            at.0,
            Space::Adapter,
            at.1,
            cap + proto::DP_CS_1,
            0x003f_ffff,
            aux,
        )?;
    }
    Ok(())
}
