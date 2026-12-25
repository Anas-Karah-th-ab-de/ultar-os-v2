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

#[cfg(test)]
mod tests {
    use crate::chan::{Chan, Transport};
    use crate::cm::{Cm, Policy, MEET_US};
    use crate::consent::Access;
    use crate::ctl::Packet;
    use crate::error::Result;
    use crate::route::Route;
    use crate::sim::build::{beelink_host, dock};
    use crate::sim::{Fabric, SimLink};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// The simulated fabric; the routers behind the host take `late` microseconds for each answer.
    struct Late {
        link: SimLink,
        late: Rc<Cell<u64>>,
        ready: u64,
    }

    impl Transport for Late {
        fn send(&mut self, f: &crate::ctl::Frame) -> Result<()> {
            let to = match Packet::decode(f, true) {
                Ok(Packet::ReadReq { route, .. } | Packet::WriteReq { route, .. }) => route,
                _ => Route::HOST,
            };
            if to != Route::HOST {
                self.ready = self.link.0.borrow().now + self.late.get();
            }
            self.link.send(f)
        }

        fn recv(&mut self) -> Option<Result<crate::ctl::Frame>> {
            let now = self.link.0.borrow().now;
            if now < self.ready {
                return None;
            }
            self.link.recv()
        }
    }

    #[test]
    fn a_router_that_takes_its_time_for_every_answer_is_given_up() {
        let f = Rc::new(RefCell::new(Fabric::new(beelink_host())));
        let late = Rc::new(Cell::new(0));
        let link = Late {
            link: SimLink(f.clone()),
            late: late.clone(),
            ready: 0,
        };
        let mut c = Chan::new(link, SimLink(f.clone()));
        let policy = |pcie| Policy {
            usb3: true,
            pcie,
            dp: true,
        };
        // the firmware's manager left the tunnels of a dock behind
        f.borrow_mut().routers.push(dock(true));
        f.borrow_mut().plug(0, 1, 1, 10_000);
        let mut before = Cm::new(policy(Access::Always));
        before.start(&mut c).unwrap();
        before.poll(&mut c);
        assert_eq!(before.tunnels.len(), 3, "{:?}", before.log);
        // it names as many hop ids as there are, and from now on answers just in time, for any time it is given
        for a in f.borrow_mut().routers[1].adapters.values_mut() {
            a.space[5] |= 0x7ff;
            a.path.resize(0x800 * 2, 0);
        }
        let mut slow = |time, most| {
            late.set(time);
            let from = f.borrow().now;
            let mut cm = Cm::new(policy(Access::Asked));
            cm.start(&mut c).unwrap();
            let took = f.borrow().now - from;
            assert!(took < most, "{time}: {took} us, {:?}", cm.log);
            assert_eq!(cm.routers.len(), 1, "{:?}", cm.log);
            cm
        };
        slow(900_000, MEET_US / 3);
        let mut cm = slow(99_000, MEET_US + 1_000_000);
        // another one is met as ever, and so is this one once it answers
        late.set(0);
        f.borrow_mut().routers.push(dock(false));
        f.borrow_mut().plug(0, 3, 2, 10_000);
        cm.poll(&mut c);
        assert_eq!(cm.routers.len(), 2, "{:?}", cm.log);
        let mut again = Cm::new(policy(Access::Asked));
        again.start(&mut c).unwrap();
        assert_eq!(again.routers.len(), 3, "{:?}", again.log);
    }
}
