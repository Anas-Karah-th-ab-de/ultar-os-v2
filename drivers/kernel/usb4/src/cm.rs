//! The software connection manager: finds routers, configures them and builds tunnels.
//!
//! [`Cm::start`] configures the host router and enumerates what is already plugged in;
//! [`Cm::poll`] handles hot plug events afterwards. For every router below the host it builds a
//! USB3 tunnel, a PCIe tunnel when [`Policy::pcie`] allows it (PCIe gives the device DMA access: only after
//! a person said yes, [`crate::consent`]) and a DisplayPort tunnel for every DP OUT adapter with a monitor.

use crate::chan::Cfg;
use crate::consent::Access;
use crate::ctl::Space;
use crate::error::{Error, Result};
use crate::hopid::Hops;
use crate::ops;
use crate::regs::{adapter, kind, lane, port, proto, router};
use crate::route::Route;
use crate::router::Router;
use crate::tunnel::{Kind, Topo, Tunnel};
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// How long a lane may train before the router behind it is given up.
pub const LANE_UP_US: u64 = 1_000_000;
/// How long a router may take to report "configuration ready".
pub const CONFIG_READY_US: u64 = 500_000;
/// How long reading, clearing (`leftover`: some two thousand writes) and configuring a new router
/// may take in all. One that answers each request just before its time is over would keep the core
/// that looks at USB4 for minutes, and with it the pointer; the watchdog then restarts the machine.
pub const MEET_US: u64 = 10_000_000;
/// Lines kept in [`Cm::log`].
pub const LOG_LINES: usize = 64;

/// Which tunnels the manager builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    /// USB3 tunnels.
    pub usb3: bool,
    /// Who gets a PCIe tunnel (DMA access for the device).
    pub pcie: Access,
    /// DisplayPort tunnels.
    pub dp: bool,
}

/// The manager of one domain (one host router).
pub struct Cm {
    /// Known routers by route.
    pub routers: Topo,
    /// Tunnels built.
    pub tunnels: Vec<Tunnel>,
    /// Tunnel policy.
    pub policy: Policy,
    /// Unique ids of the devices a person allowed PCIe ([`Access::Asked`]).
    pub allowed: Vec<u64>,
    pub(crate) hops: Hops,
    /// Recent events, newest last.
    pub log: VecDeque<String>,
}

impl Cm {
    /// A manager that has not started yet.
    pub fn new(policy: Policy) -> Cm {
        Cm {
            routers: Topo::new(),
            tunnels: Vec::new(),
            policy,
            allowed: Vec::new(),
            hops: Hops::default(),
            log: VecDeque::new(),
        }
    }

    /// Notes a line.
    pub fn note(&mut self, s: String) {
        if self.log.len() == LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(s);
    }

    /// Configures the host router and enumerates everything already connected.
    pub fn start(&mut self, c: &mut impl Cfg) -> Result<()> {
        let mut host = Router::read_header(c, Route::HOST)?;
        configure(c, Route::HOST, false)?;
        host.read_adapters(c)?;
        self.clear(c, &host)?;
        self.note(format!(
            "host router {:04x}:{:04x}, USB4 {}.{}, {} adapters",
            host.vendor,
            host.device,
            host.usb4v >> 4,
            host.usb4v & 0xf,
            host.adapters.len()
        ));
        self.routers.insert(Route::HOST, host);
        self.scan(c, Route::HOST);
        Ok(())
    }

    /// Tunnels of the firmware go before this manager builds its own.
    fn clear(&mut self, c: &mut impl Cfg, r: &Router) -> Result<()> {
        let on = crate::leftover::clear(c, r)?;
        if on > 0 {
            self.note(format!(
                "router {}: {on} adapters were on before the start, now off",
                r.route
            ));
        }
        Ok(())
    }

    /// Enumerates the routers behind every downstream port of `r` whose link is up.
    fn scan(&mut self, c: &mut impl Cfg, r: Route) {
        let Some(rt) = self.routers.get(&r) else {
            return;
        };
        let ports: Vec<u8> = rt.downstream_ports().map(|a| a.num).collect();
        for p in ports {
            let up = self.routers.get(&r).map(|rt| rt.lane_state(c, p));
            if matches!(up, Some(Ok(lane::State::Up))) {
                if let Err(e) = self.enumerate(c, r, p) {
                    self.note(format!("{r}:{p}: router not enumerated: {e}"));
                }
            }
        }
    }

    /// Lane 0 of the USB4 port that lane adapter `num` of `r` belongs to.
    pub(crate) fn lane0(&self, r: Route, num: u8) -> Option<u8> {
        let rt = self.routers.get(&r)?;
        let a = rt.adapter(num)?;
        if a.kind != kind::LANE {
            return None;
        }
        if a.usb4_cap.is_some() {
            return Some(num);
        }
        rt.adapter(num.checked_sub(1)?)
            .filter(|p| p.usb4_cap.is_some())
            .map(|p| p.num)
    }

    /// Waits for the link, unlocks the port, reads and configures the router behind it, builds
    /// its tunnels and goes on below it.
    pub(crate) fn enumerate(&mut self, c: &mut impl Cfg, parent: Route, p: u8) -> Result<()> {
        let child = parent.child(p).ok_or(Error::Unsupported)?;
        if self.routers.contains_key(&child) {
            return Ok(());
        }
        self.wait_lane_up(c, parent, p)?;
        c.limit(Some(MEET_US));
        let met = self.meet(c, parent, p, child);
        c.limit(None);
        let rt = met?;
        self.note(format!(
            "router {child} ({:04x}:{:04x}, USB4 {}.{}) on {parent}:{p}",
            rt.vendor,
            rt.device,
            rt.usb4v >> 4,
            rt.usb4v & 0xf
        ));
        self.routers.insert(child, rt);
        self.tunnels_for(c, parent, p, child);
        self.scan(c, child);
        Ok(())
    }

    /// Unlocks port `p` of `parent`, reads and configures the router `child` behind it.
    fn meet(&mut self, c: &mut impl Cfg, parent: Route, p: u8, child: Route) -> Result<Router> {
        unlock(c, parent, p)?;
        let mut rt = Router::read_header(c, child)?;
        configure(c, child, true)?;
        rt.read_adapters(c)?;
        self.clear(c, &rt)?;
        if rt.of_kind(kind::PCIE_UP).next().is_some() {
            rt.name = crate::drom::name(c, child).unwrap_or_default();
        }
        let up = rt.upstream;
        let up_cap = rt.adapter(up).and_then(|a| a.usb4_cap);
        if let Some(pc) = self
            .routers
            .get(&parent)
            .and_then(|r| r.adapter(p))
            .and_then(|a| a.usb4_cap)
        {
            c.modify(
                parent,
                Space::Adapter,
                p,
                pc + port::CS_19,
                0,
                port::CS_19_PC,
            )?;
        }
        if let Some(uc) = up_cap {
            c.modify(
                child,
                Space::Adapter,
                up,
                uc + port::CS_19,
                0,
                port::CS_19_PC,
            )?;
        }
        Ok(rt)
    }

    fn wait_lane_up(&mut self, c: &mut impl Cfg, r: Route, p: u8) -> Result<()> {
        let end = c.now_us() + LANE_UP_US;
        loop {
            let st = self
                .routers
                .get(&r)
                .ok_or(Error::NoAdapter)?
                .lane_state(c, p)?;
            if st == lane::State::Up {
                return Ok(());
            }
            if c.now_us() >= end {
                return Err(Error::NotReady);
            }
            c.delay_us(10_000);
        }
    }

    /// Builds and activates a tunnel; failures are logged.
    fn add_tunnel(&mut self, c: &mut impl Cfg, mut t: Tunnel) {
        match t.activate(c, &self.routers) {
            Ok(()) => {
                self.note(format!(
                    "{} tunnel {}:{} -> {}:{} on",
                    t.kind.name(),
                    t.src.0,
                    t.src.1,
                    t.dst.0,
                    t.dst.1
                ));
                self.tunnels.push(t);
            }
            Err(e) => {
                let routers = &self.routers;
                t.deactivate(c, routers, &|_| false);
                t.free(&mut self.hops);
                self.note(format!(
                    "{} tunnel {}:{} -> {}:{} failed: {e}",
                    t.kind.name(),
                    t.src.0,
                    t.src.1,
                    t.dst.0,
                    t.dst.1
                ));
            }
        }
    }

    /// USB3, PCIe and DP tunnels for a new router `child` on port `p` of `parent`.
    fn tunnels_for(&mut self, c: &mut impl Cfg, parent: Route, p: u8, child: Route) {
        if self.policy.usb3 {
            self.simple_tunnel(
                c,
                Kind::Usb3,
                (parent, p),
                child,
                (kind::USB3_DOWN, kind::USB3_UP),
            );
        }
        self.pcie_for(c, child);
        if self.policy.dp {
            self.dp_tunnels(c);
        }
    }

    /// The `n`-th downstream adapter of a kind on `parent` (n = index of the USB4 port) to the
    /// first upstream adapter of that kind on `child`.
    pub(crate) fn simple_tunnel(
        &mut self,
        c: &mut impl Cfg,
        k: Kind,
        at: (Route, u8),
        child: Route,
        kinds: (u32, u32),
    ) {
        let (parent, p) = at;
        let Some(prt) = self.routers.get(&parent) else {
            return;
        };
        let Some(crt) = self.routers.get(&child) else {
            return;
        };
        let down = prt
            .port_index(p)
            .and_then(|i| prt.of_kind(kinds.0).nth(i))
            .map(|a| a.num);
        let up = crt.of_kind(kinds.1).next().map(|a| a.num);
        let (Some(down), Some(up)) = (down, up) else {
            return;
        };
        if self
            .tunnels
            .iter()
            .any(|t| t.src == (parent, down) || t.dst == (child, up))
        {
            return;
        }
        match Tunnel::plan_simple(
            &self.routers,
            &mut self.hops,
            k,
            (parent, down),
            (child, up),
        ) {
            Ok(t) => self.add_tunnel(c, t),
            Err(e) => self.note(format!("{} tunnel for {child}: {e}", k.name())),
        }
    }

    /// Pairs every DP OUT with a monitor (hot plug detect) with a free DP IN of the host.
    pub(crate) fn dp_tunnels(&mut self, c: &mut impl Cfg) {
        loop {
            let used =
                |t: &Tunnel, a: (Route, u8)| t.kind == Kind::Dp && (t.src == a || t.dst == a);
            let outs = self.dp_adapters(kind::DP_OUT, |a| !self.tunnels.iter().any(|t| used(t, a)));
            let ins = self.dp_adapters(kind::DP_IN, |a| {
                a.0 == Route::HOST && !self.tunnels.iter().any(|t| used(t, a))
            });
            let Some(out) = outs.into_iter().find(|&o| hpd(c, &self.routers, o)) else {
                return;
            };
            let Some(inp) = ins
                .into_iter()
                .find(|i| ops::run(c, i.0, router::OP_QUERY_DP_RESOURCE, i.1 as u32).is_ok())
            else {
                self.note(format!("dp: no free DP IN for {}:{}", out.0, out.1));
                return;
            };
            let before = self.tunnels.len();
            match Tunnel::plan_dp(&self.routers, &mut self.hops, inp, out) {
                Ok(t) => self.add_tunnel(c, t),
                Err(e) => self.note(format!("dp tunnel for {}:{}: {e}", out.0, out.1)),
            }
            if self.tunnels.len() == before {
                return;
            }
        }
    }

    fn dp_adapters(&self, k: u32, keep: impl Fn((Route, u8)) -> bool) -> Vec<(Route, u8)> {
        self.routers
            .values()
            .flat_map(|r| r.of_kind(k).map(move |a| (r.route, a.num)))
            .filter(|&a| keep(a))
            .collect()
    }
}

/// Whether a DP adapter sees a monitor.
fn hpd(c: &mut impl Cfg, t: &Topo, at: (Route, u8)) -> bool {
    let Some(cap) = t
        .get(&at.0)
        .and_then(|r| r.adapter(at.1))
        .and_then(|a| a.proto_cap)
    else {
        return false;
    };
    c.read1(at.0, Space::Adapter, at.1, cap + proto::DP_CS_2)
        .is_ok_and(|v| v & proto::DP_HPD != 0)
}

/// Clears the lock of both lane adapters of a USB4 port (lane 0 is `p`).
fn unlock(c: &mut impl Cfg, r: Route, p: u8) -> Result<()> {
    c.modify(r, Space::Adapter, p, adapter::CS_4, adapter::CS_4_LOCK, 0)?;
    let second = c.read(r, Space::Adapter, p + 1, adapter::CS_2, 1);
    if second.is_ok_and(|v| v.first().is_some_and(|&k| adapter::kind(k) == kind::LANE)) {
        c.modify(
            r,
            Space::Adapter,
            p + 1,
            adapter::CS_4,
            adapter::CS_4_LOCK,
            0,
        )?;
    }
    Ok(())
}

/// Writes the topology id and the manager's USB4 version; a device router also gets tunneling
/// on and "configuration valid", then the manager waits for "configuration ready".
fn configure(c: &mut impl Cfg, r: Route, device: bool) -> Result<()> {
    let cs4 = c.read1(r, Space::Router, 0, router::CS_4)?;
    let cs4 = (cs4 & !0xff00) | router::CMUV_1_0 << 8;
    c.write(
        r,
        Space::Router,
        0,
        router::CS_2,
        &[r.lo(), r.hi() | router::CS_3_VALID, cs4],
    )?;
    if !device {
        return Ok(());
    }
    let on = router::CS_5_PTO | router::CS_5_UTO;
    c.modify(r, Space::Router, 0, router::CS_5, 0, on)?;
    c.modify(r, Space::Router, 0, router::CS_5, 0, router::CS_5_CV)?;
    let end = c.now_us() + CONFIG_READY_US;
    loop {
        if c.read1(r, Space::Router, 0, router::CS_6)? & router::CS_6_CR != 0 {
            return Ok(());
        }
        if c.now_us() >= end {
            return Err(Error::NotReady);
        }
        c.delay_us(1000);
    }
}
