//! A simulated USB4 fabric for the host tests: routers with real register contents that answer
//! control packets like the hardware, hot plug, link training and router operations.
#![cfg(test)]

pub mod build;
pub mod nhi;

use crate::chan::{Clock, Transport};
use crate::ctl::{ErrorCode, Frame, Packet, Space};
use crate::error::Result;
use crate::regs::{adapter, lane, router};
use crate::route::Route;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// One adapter.
#[derive(Clone, Debug, Default)]
pub struct SimAdapter {
    /// Adapter configuration space.
    pub space: Vec<u32>,
    /// Path configuration space.
    pub path: Vec<u32>,
    /// Offset of the lane capability.
    pub lane_cap: Option<u16>,
}

/// One router.
#[derive(Clone, Debug, Default)]
pub struct SimRouter {
    /// Router configuration space.
    pub space: Vec<u32>,
    /// Adapters by number.
    pub adapters: BTreeMap<u8, SimAdapter>,
    /// DP IN adapters taken by the manager.
    pub dp_taken: BTreeSet<u8>,
    /// Its DROM (empty: it cannot read one).
    pub drom: Vec<u8>,
}

/// The fabric.
pub struct Fabric {
    /// Routers; index 0 is the host.
    pub routers: Vec<SimRouter>,
    /// Links: (router, adapter) -> (router, adapter).
    pub links: BTreeMap<(usize, u8), (usize, u8)>,
    /// Frames to the manager.
    pub out: VecDeque<Frame>,
    /// Virtual time.
    pub now: u64,
    /// Lane adapters that become "up" at a time.
    pub training: Vec<(u64, usize, u8)>,
    /// Plug acknowledgements received: (route, adapter, unplug).
    pub acks: Vec<(Route, u8, bool)>,
    /// Requests handled.
    pub requests: u32,
    /// Every n-th frame to the routers is lost (0 = none).
    pub lose_every: u32,
}

impl Fabric {
    /// A fabric with only the host router.
    pub fn new(host: SimRouter) -> Fabric {
        Fabric {
            routers: vec![host],
            links: BTreeMap::new(),
            out: VecDeque::new(),
            now: 0,
            training: Vec::new(),
            acks: Vec::new(),
            requests: 0,
            lose_every: 0,
        }
    }

    /// Router index for a route, or the error the hardware would give.
    fn resolve(&self, route: Route) -> core::result::Result<usize, u8> {
        let mut at = 0usize;
        for lvl in 0..route.depth() {
            let p = ((route.0 >> (8 * lvl)) & 0xff) as u8;
            let a = self.routers[at]
                .adapters
                .get(&p)
                .ok_or(ErrorCode::NO_ADAPTER)?;
            if a.space[adapter::CS_4 as usize] & adapter::CS_4_LOCK != 0 {
                return Err(ErrorCode::LOCK);
            }
            if self.lane_state(at, p) != lane::State::Up {
                return Err(ErrorCode::NOT_CONNECTED);
            }
            at = self.links.get(&(at, p)).ok_or(ErrorCode::NOT_CONNECTED)?.0;
        }
        Ok(at)
    }

    /// Lane state of an adapter.
    pub fn lane_state(&self, r: usize, p: u8) -> lane::State {
        let a = &self.routers[r].adapters[&p];
        a.lane_cap.map_or(lane::State::Disabled, |c| {
            lane::state(a.space[(c + lane::CS_1) as usize])
        })
    }

    fn set_lane(&mut self, r: usize, p: u8, st: u32) {
        if let Some(a) = self.routers[r].adapters.get_mut(&p) {
            if let Some(c) = a.lane_cap {
                let v = &mut a.space[(c + lane::CS_1) as usize];
                *v = (*v & !(0xf << 26)) | st << 26;
            }
        }
    }

    /// Route of a router (by walking the links up).
    pub fn route_of(&self, r: usize) -> Route {
        if r == 0 {
            return Route::HOST;
        }
        let up = router::upstream(self.routers[r].space[1]);
        let (parent, port) = self.links[&(r, up)];
        self.route_of(parent).child(port).unwrap_or_default()
    }

    /// Plugs router `child` (its upstream lanes) into lanes `port`, `port + 1` of `parent`; the
    /// link trains for `train_us`.
    pub fn plug(&mut self, parent: usize, port: u8, child: usize, train_us: u64) {
        let up = router::upstream(self.routers[child].space[1]);
        for i in 0..2 {
            self.links.insert((parent, port + i), (child, up + i));
            self.links.insert((child, up + i), (parent, port + i));
            self.set_lane(parent, port + i, 1);
            self.set_lane(child, up + i, 1);
            self.training.push((self.now + train_us, parent, port + i));
            self.training.push((self.now + train_us, child, up + i));
        }
        let route = self.route_of(parent);
        self.out.push_back(
            Packet::Event {
                route,
                port,
                unplug: false,
            }
            .encode(true),
        );
    }

    /// Pulls whatever hangs on lanes `port`, `port + 1` of `parent`.
    pub fn unplug(&mut self, parent: usize, port: u8) {
        let route = self.route_of(parent);
        for i in 0..2 {
            if let Some((ch, cp)) = self.links.remove(&(parent, port + i)) {
                self.links.remove(&(ch, cp));
            }
            self.set_lane(parent, port + i, 7);
            let a = self.routers[parent]
                .adapters
                .get_mut(&(port + i))
                .map(|a| &mut a.space);
            if let Some(s) = a {
                s[adapter::CS_4 as usize] |= adapter::CS_4_LOCK;
            }
        }
        self.out.push_back(
            Packet::Event {
                route,
                port,
                unplug: true,
            }
            .encode(true),
        );
    }

    /// Lets time pass: links finish training.
    pub fn advance(&mut self, us: u64) {
        self.now += us;
        let now = self.now;
        let done: Vec<(u64, usize, u8)> = self
            .training
            .iter()
            .copied()
            .filter(|t| t.0 <= now)
            .collect();
        self.training.retain(|t| t.0 > now);
        for (_, r, p) in done {
            if self.links.contains_key(&(r, p)) {
                self.set_lane(r, p, 2);
            }
        }
    }

    /// Path entry of a router adapter (two dwords at the hop id).
    pub fn hop(&self, r: usize, p: u8, hop: u16) -> [u32; 2] {
        let a = &self.routers[r].adapters[&p];
        [a.path[hop as usize * 2], a.path[hop as usize * 2 + 1]]
    }

    fn reply(&mut self, p: Packet) {
        self.out.push_back(p.encode(true));
    }

    fn error(&mut self, route: Route, code: u8, port: u8) {
        self.reply(Packet::Error {
            route,
            code,
            port,
            pg: 0,
        });
    }

    /// Handles one frame from the manager.
    pub fn handle(&mut self, f: &Frame) {
        self.requests += 1;
        if self.lose_every != 0 && self.requests.is_multiple_of(self.lose_every) {
            return;
        }
        let Ok(p) = Packet::decode(f, true) else {
            return;
        };
        if !self.answers(&p) {
            return;
        }
        match p {
            Packet::ReadReq { route, addr } => match self.resolve(route) {
                Err(code) => self.error(route, code, addr.port),
                Ok(r) => match self.space(r, addr.space, addr.port) {
                    None => self.error(route, ErrorCode::NO_ADAPTER, addr.port),
                    Some(s) => {
                        let (o, n) = (addr.offset as usize, addr.len as usize);
                        match s.get(o..o + n) {
                            Some(d) => {
                                let data = d.to_vec();
                                self.reply(Packet::ReadResp { route, addr, data })
                            }
                            None => self.error(route, ErrorCode::ADDRESS, addr.port),
                        }
                    }
                },
            },
            Packet::WriteReq { route, addr, data } => self.write(route, addr, &data),
            Packet::Error {
                route,
                code: ErrorCode::PLUG_ACK,
                port,
                pg,
            } => self.acks.push((route, port, pg == 3)),
            _ => {}
        }
    }

    /// A router without a valid topology id answers only its router space (like the hardware:
    /// adapter and path requests are dropped without an answer).
    fn answers(&self, p: &Packet) -> bool {
        let (route, addr) = match p {
            Packet::ReadReq { route, addr } | Packet::WriteReq { route, addr, .. } => {
                (*route, *addr)
            }
            _ => return true,
        };
        if addr.space == Space::Router {
            return true;
        }
        match self.resolve(route) {
            Ok(r) => self.routers[r].space[router::CS_3 as usize] & router::CS_3_VALID != 0,
            Err(_) => true,
        }
    }

    fn space(&mut self, r: usize, s: Space, port: u8) -> Option<&mut Vec<u32>> {
        let rt = &mut self.routers[r];
        match s {
            Space::Router => Some(&mut rt.space),
            Space::Adapter => rt.adapters.get_mut(&port).map(|a| &mut a.space),
            Space::Path => rt.adapters.get_mut(&port).map(|a| &mut a.path),
            Space::Counters => None,
        }
    }

    fn write(&mut self, route: Route, addr: crate::ctl::Addr, data: &[u32]) {
        let r = match self.resolve(route) {
            Ok(r) => r,
            Err(code) => return self.error(route, code, addr.port),
        };
        let o = addr.offset as usize;
        let Some(s) = self.space(r, addr.space, addr.port) else {
            return self.error(route, ErrorCode::NO_ADAPTER, addr.port);
        };
        let Some(dst) = s.get_mut(o..o + data.len()) else {
            return self.error(route, ErrorCode::ADDRESS, addr.port);
        };
        dst.copy_from_slice(data);
        if addr.space == Space::Router {
            self.router_side_effects(r);
        }
        self.reply(Packet::WriteResp { route, addr });
    }

    /// Configuration valid -> configuration ready; operation valid -> run the operation.
    fn router_side_effects(&mut self, r: usize) {
        let rt = &mut self.routers[r];
        if rt.space[router::CS_5 as usize] & router::CS_5_CV != 0 {
            rt.space[router::CS_6 as usize] |= router::CS_6_CR;
        }
        let op = rt.space[router::CS_26 as usize];
        if op & router::CS_26_OV == 0 {
            return;
        }
        let meta = rt.space[router::CS_25 as usize];
        let dp = meta as u8;
        let status: u32 = match op as u16 {
            router::OP_QUERY_DP_RESOURCE => (rt.dp_taken.contains(&dp)) as u32,
            router::OP_ALLOC_DP_RESOURCE => (!rt.dp_taken.insert(dp)) as u32,
            router::OP_DEALLOC_DP_RESOURCE => (!rt.dp_taken.remove(&dp)) as u32,
            router::OP_DROM_READ if !rt.drom.is_empty() => {
                let (at, n) = (
                    (meta >> 2 & 0x1fff) as usize * 4,
                    (meta >> 15 & 0xf) as usize,
                );
                for i in 0..if n == 0 { 16 } else { n } {
                    let b = |k: usize| rt.drom.get(at + i * 4 + k).copied().unwrap_or(0xff);
                    rt.space[router::CS_9 as usize + i] =
                        u32::from_le_bytes([b(0), b(1), b(2), b(3)]);
                }
                0
            }
            _ => {
                rt.space[router::CS_26 as usize] = router::CS_26_ONS;
                return;
            }
        };
        rt.space[router::CS_26 as usize] = (op & 0xffff) | status << 24;
    }
}

/// The fabric as transport and clock for a [`crate::chan::Chan`].
pub struct SimLink(pub std::rc::Rc<std::cell::RefCell<Fabric>>);

impl Transport for SimLink {
    fn send(&mut self, f: &Frame) -> Result<()> {
        self.0.borrow_mut().handle(f);
        Ok(())
    }

    fn recv(&mut self) -> Option<Result<Frame>> {
        self.0.borrow_mut().out.pop_front().map(Ok)
    }
}

impl Clock for SimLink {
    fn now_us(&mut self) -> u64 {
        self.0.borrow().now
    }

    fn delay_us(&mut self, us: u32) {
        self.0.borrow_mut().advance(us as u64);
    }
}
