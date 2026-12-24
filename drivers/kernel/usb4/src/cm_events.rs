//! The connection manager's reactions: hot plug and unplug, the PCIe switch, stopping.

use crate::chan::{Cfg, Chan, Clock, Notice};
use crate::cm::Cm;
use crate::nhi::{Dma, Link, Regs};
use crate::regs::kind;
use crate::route::Route;
use crate::tunnel::{Kind, Tunnel};
use alloc::format;
use alloc::vec::Vec;

impl Cm {
    /// Handles everything the routers reported since the last call.
    pub fn poll(&mut self, c: &mut impl Cfg) {
        for n in c.notices() {
            match n {
                Notice::Plug {
                    route,
                    port,
                    unplug,
                } => {
                    let _ = c.ack_plug(route, port, unplug);
                    self.on_plug(c, route, port, unplug);
                }
                Notice::Error { route, code, port } => self.note(format!(
                    "{route}:{port}: {}",
                    crate::ctl::ErrorCode::name(code)
                )),
            }
        }
    }

    fn on_plug(&mut self, c: &mut impl Cfg, r: Route, p: u8, unplug: bool) {
        let k = self
            .routers
            .get(&r)
            .and_then(|rt| rt.adapter(p))
            .map(|a| a.kind);
        match (k, unplug) {
            (Some(kind::LANE), false) => {
                if let Some(l0) = self.lane0(r, p) {
                    if let Err(e) = self.enumerate(c, r, l0) {
                        self.note(format!("{r}:{l0}: router not enumerated: {e}"));
                    }
                }
            }
            (Some(kind::LANE), true) => {
                if let Some(child) = self.lane0(r, p).and_then(|l0| r.child(l0)) {
                    self.remove(c, child);
                }
            }
            (Some(kind::DP_IN | kind::DP_OUT), false) => self.dp_tunnels(c),
            (Some(kind::DP_IN | kind::DP_OUT), true) => self.drop_where(
                c,
                |t| t.kind == Kind::Dp && (t.src == (r, p) || t.dst == (r, p)),
                &|_| false,
            ),
            _ => self.note(format!(
                "{r}:{p}: {} event ignored",
                if unplug { "unplug" } else { "plug" }
            )),
        }
    }

    /// Tears down tunnels matching `pick`; routers in `gone` are not written.
    fn drop_where(
        &mut self,
        c: &mut impl Cfg,
        pick: impl Fn(&Tunnel) -> bool,
        gone: &dyn Fn(Route) -> bool,
    ) {
        let mut keep = Vec::new();
        for mut t in core::mem::take(&mut self.tunnels) {
            if pick(&t) {
                t.deactivate(c, &self.routers, gone);
                t.free(&mut self.hops);
                self.note(format!(
                    "{} tunnel {}:{} -> {}:{} off",
                    t.kind.name(),
                    t.src.0,
                    t.src.1,
                    t.dst.0,
                    t.dst.1
                ));
            } else {
                keep.push(t);
            }
        }
        self.tunnels = keep;
    }

    /// A router and everything below it is gone.
    fn remove(&mut self, c: &mut impl Cfg, top: Route) {
        let below = |r: Route| {
            let mut x = r;
            loop {
                if x == top {
                    return true;
                }
                match x.parent() {
                    Some((p, _)) => x = p,
                    None => return false,
                }
            }
        };
        let gone: Vec<Route> = self.routers.keys().copied().filter(|&r| below(r)).collect();
        self.drop_where(c, |t| gone.iter().any(|&r| t.touches(r)), &below);
        for r in gone {
            self.routers.remove(&r);
            self.hops.forget_router(r);
            self.note(format!("router {r} gone"));
        }
        if self.policy.dp {
            self.dp_tunnels(c);
        }
    }

    /// Turns PCIe tunnels on (builds them for every router) or off.
    pub fn set_pcie(&mut self, c: &mut impl Cfg, on: bool) {
        self.policy.pcie = on;
        if !on {
            self.drop_where(c, |t| t.kind == Kind::Pcie, &|_| false);
            return;
        }
        let children: Vec<Route> = self
            .routers
            .keys()
            .copied()
            .filter(|&r| r != Route::HOST)
            .collect();
        for ch in children {
            if let Some((parent, p)) = ch.parent() {
                self.simple_tunnel(
                    c,
                    Kind::Pcie,
                    (parent, p),
                    ch,
                    (kind::PCIE_DOWN, kind::PCIE_UP),
                );
            }
        }
    }

    /// Tears down every tunnel (driver stops).
    pub fn stop(&mut self, c: &mut impl Cfg) {
        self.drop_where(c, |_| true, &|_| false);
    }

    /// Takes the domain behind a host interface down: every tunnel, then the rings. `true`: the interface confirmed that
    /// its rings are off (or is gone), so their memory may go back.
    pub fn shut_down<R: Regs, M: Dma, C: Clock>(&mut self, c: &mut Chan<Link<R, M>, C>) -> bool {
        if !c.t.away() {
            self.stop(c);
        }
        c.t.stop()
    }
}
