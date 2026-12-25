//! End-to-end tests: connection manager over the control channel against the simulated fabric
//! (directly and through the simulated host interface rings).
#![cfg(test)]

use crate::chan::{Cfg, Chan};
use crate::cm::{Cm, Policy};
use crate::consent::{Access, Device};
use crate::ctl::{ErrorCode, Space};
use crate::error::Error;
use crate::hopid::fixed;
use crate::nhi::{ring_bytes, Link};
use crate::regs::{proto, router, HopEntry};
use crate::route::Route;
use crate::sim::build::{beelink_host, dock};
use crate::sim::nhi::{Mem, NhiRegs, SimNhi};
use crate::sim::{Fabric, SimLink};
use crate::tunnel::Kind;
use std::cell::RefCell;
use std::rc::Rc;

type Fab = Rc<RefCell<Fabric>>;

fn setup() -> (Fab, Chan<SimLink, SimLink>) {
    let f = Rc::new(RefCell::new(Fabric::new(beelink_host())));
    let ch = Chan::new(SimLink(f.clone()), SimLink(f.clone()));
    (f, ch)
}

const DEFAULT: Policy = Policy {
    usb3: true,
    pcie: Access::Asked,
    dp: true,
};

fn add_dock(f: &Fab, monitor: bool) -> usize {
    let mut fb = f.borrow_mut();
    fb.routers.push(dock(monitor));
    fb.routers.len() - 1
}

fn entry(f: &Fab, r: usize, p: u8, hop: u16) -> HopEntry {
    HopEntry::decode(f.borrow().hop(r, p, hop))
}

fn adp(f: &Fab, r: usize, p: u8, off: usize) -> u32 {
    f.borrow().routers[r].adapters[&p].space[off]
}

#[test]
fn start_configures_the_host_router() {
    let (f, mut c) = setup();
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    let host = &cm.routers[&Route::HOST];
    assert_eq!(
        (host.vendor, host.device, host.upstream, host.usb4v),
        (0x8087, 0x7ec2, 7, 0x20)
    );
    // adapters 10 and 11 are inactive; 1-9, 12, 13 are there
    let nums: Vec<u8> = host.adapters.iter().map(|a| a.num).collect();
    assert_eq!(nums, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 13]);
    let ports: Vec<u8> = host.downstream_ports().map(|a| a.num).collect();
    assert_eq!(ports, vec![1, 3]);
    let s = &f.borrow().routers[0].space;
    assert_eq!(s[router::CS_3 as usize], router::CS_3_VALID);
    assert_eq!((s[router::CS_4 as usize] >> 8) & 0xff, 0x10);
    assert_eq!(
        s[router::CS_5 as usize],
        0,
        "the host router's control is left alone"
    );
    assert!(cm.tunnels.is_empty());
}

#[test]
fn dock_with_monitor_gets_usb3_and_dp_tunnels() {
    let (f, mut c) = setup();
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    let d = add_dock(&f, true);
    f.borrow_mut().plug(0, 1, d, 30_000);
    cm.poll(&mut c);
    assert_eq!(f.borrow().acks, vec![(Route::HOST, 1, false)]);
    let child = Route(1);
    assert_eq!(cm.routers[&child].device, 0x5786);
    let kinds: Vec<Kind> = cm.tunnels.iter().map(|t| t.kind).collect();
    assert_eq!(kinds, vec![Kind::Usb3, Kind::Dp]);
    // the dock is configured: topology id 1, tunneling on, configuration valid and ready
    let s = f.borrow().routers[d].space.clone();
    assert_eq!(s[router::CS_2 as usize], 1);
    let on = router::CS_5_CV | router::CS_5_PTO | router::CS_5_UTO;
    assert_eq!(s[router::CS_5 as usize] & on, on);
    assert_ne!(s[router::CS_6 as usize] & router::CS_6_CR, 0);
    // USB4 ports configured on both ends, lanes unlocked
    assert_ne!(adp(&f, 0, 1, 0x9c + 19) & 8, 0);
    assert_ne!(adp(&f, d, 1, 0x9c + 19) & 8, 0);
    assert_eq!(adp(&f, 0, 1, 4) >> 31, 0);
    assert_eq!(adp(&f, 0, 2, 4) >> 31, 0);
    usb3_paths_are_written(&f, d);
    dp_is_set_up(&f, d);
}

fn usb3_paths_are_written(f: &Fab, d: usize) {
    // down: host USB3 down 12 hop 8 -> lane 1 -> dock lane 1 -> dock USB3 up 9 hop 8
    let a = entry(f, 0, 12, fixed::USB3);
    assert!(a.enable);
    assert_eq!(a.out_port, 1);
    let b = entry(f, d, 1, a.next_hop);
    assert!(b.enable);
    assert_eq!((b.out_port, b.next_hop), (9, fixed::USB3));
    // credits fitted to the 8 buffers of the protocol adapters, 14 on the lane
    assert_eq!((a.credits, b.credits), (8, 14));
    assert_eq!((a.priority, a.weight), (3, 2));
    // up
    let c = entry(f, d, 9, fixed::USB3);
    assert_eq!(c.out_port, 1);
    let e = entry(f, 0, 1, c.next_hop);
    assert_eq!((e.out_port, e.next_hop), (12, fixed::USB3));
    let pe = proto::PE | proto::USB3_V;
    assert_eq!(adp(f, 0, 12, 0x0a) & pe, pe);
    assert_eq!(adp(f, d, 9, 0x0a) & pe, pe);
}

fn dp_is_set_up(f: &Fab, d: usize) {
    assert!(f.borrow().routers[0].dp_taken.contains(&5));
    let on = proto::DP_VE | proto::DP_AE;
    for (r, p) in [(0usize, 5u8), (d, 5)] {
        let cs0 = adp(f, r, p, 0x39);
        assert_eq!(cs0 & on, on);
        assert_eq!((cs0 >> 16) & 0x7ff, fixed::DP_VIDEO as u32);
        assert_eq!(adp(f, r, p, 0x39 + 1) & 0x3f_ffff, 8 | 8 << 11);
    }
    // capabilities exchanged
    assert_eq!(adp(f, 0, 5, 0x39 + 5), 0x0011_0d44);
    assert_eq!(adp(f, d, 5, 0x39 + 5), 0x0011_0e44);
    let v = entry(f, 0, 5, fixed::DP_VIDEO);
    assert_eq!((v.out_port, v.priority), (1, 1));
    let w = entry(f, d, 1, v.next_hop);
    assert_eq!((w.out_port, w.next_hop), (5, fixed::DP_VIDEO));
}

#[test]
fn unplug_tears_everything_down() {
    let (f, mut c) = setup();
    let mut cm = Cm::new(Policy {
        pcie: Access::Always,
        ..DEFAULT
    });
    cm.start(&mut c).unwrap();
    let d = add_dock(&f, true);
    f.borrow_mut().plug(0, 1, d, 10_000);
    cm.poll(&mut c);
    assert_eq!(cm.tunnels.len(), 3);
    let pcie = entry(&f, 0, 8, fixed::PCIE);
    assert_eq!(pcie.out_port, 1);
    assert_ne!(adp(&f, 0, 8, 0x39) & proto::PE, 0);
    f.borrow_mut().unplug(0, 1);
    cm.poll(&mut c);
    assert!(cm.tunnels.is_empty());
    assert_eq!(cm.routers.len(), 1);
    for (p, hop) in [
        (12u8, fixed::USB3),
        (8, fixed::PCIE),
        (5, fixed::DP_VIDEO),
        (5, fixed::DP_AUX),
    ] {
        assert_eq!(f.borrow().hop(0, p, hop), [0, 0], "adapter {p}");
    }
    assert_eq!(adp(&f, 0, 12, 0x0a) & proto::PE, 0);
    assert!(f.borrow().routers[0].dp_taken.is_empty());
    assert_eq!(f.borrow().acks.last(), Some(&(Route::HOST, 1, true)));
    // plugged again (other port): the second USB4 port's adapters are used
    let d2 = add_dock(&f, false);
    f.borrow_mut().plug(0, 3, d2, 10_000);
    cm.poll(&mut c);
    let t: Vec<(Kind, u8)> = cm.tunnels.iter().map(|t| (t.kind, t.src.1)).collect();
    assert_eq!(t, vec![(Kind::Usb3, 13), (Kind::Pcie, 9)]);
}

/// Whether router `d` of the simulation has its PCIe adapter on.
fn pcie_on(f: &Fab, d: usize) -> bool {
    adp(f, d, 8, 0x39) & proto::PE != 0
}

#[test]
fn a_tunnel_of_the_firmware_does_not_stand_in_for_a_yes() {
    let (f, mut c) = setup();
    // the firmware's manager ran before: a dock at port 1 with all its tunnels
    let d = add_dock(&f, true);
    f.borrow_mut().plug(0, 1, d, 10_000);
    let mut before = Cm::new(Policy {
        pcie: Access::Always,
        ..DEFAULT
    });
    before.start(&mut c).unwrap();
    before.poll(&mut c);
    assert!(pcie_on(&f, d) && entry(&f, 0, 8, fixed::PCIE).enable);
    let uid = f.borrow().routers[d].uid();
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    assert!(!pcie_on(&f, d) && adp(&f, 0, 8, 0x39) & proto::PE == 0);
    assert!(!entry(&f, 0, 8, fixed::PCIE).enable && !entry(&f, d, 8, fixed::PCIE).enable);
    assert_eq!(cm.waiting().len(), 1);
    // the others are there again, and the control paths were not touched
    let kinds: Vec<Kind> = cm.tunnels.iter().map(|t| t.kind).collect();
    assert_eq!(kinds, [Kind::Usb3, Kind::Dp]);
    assert!(cm
        .log
        .iter()
        .any(|l| l.contains("were on before the start")));
    assert!(cm.allow(&mut c, uid) && pcie_on(&f, d));
}

#[test]
fn pcie_only_after_a_yes_to_this_device() {
    let (f, mut c) = setup();
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    let d = add_dock(&f, false);
    let uid = f.borrow().routers[d].uid();
    f.borrow_mut().plug(0, 1, d, 10_000);
    cm.poll(&mut c);
    assert!(!pcie_on(&f, d) && f.borrow().hop(0, 8, fixed::PCIE) == [0, 0]);
    let name = "Example Corp Dock with a long name for two reads and more".into();
    let want = Device {
        route: Route(1),
        uid,
        vendor: 0x8087,
        device: 0x5786,
        name,
    };
    assert_eq!(cm.waiting(), [want]);
    assert!(cm.log.iter().any(|l| l.contains("pcie waits for a yes")));
    // a yes to another device changes nothing
    assert!(cm.allow(&mut c, uid ^ 1) && !pcie_on(&f, d));
    assert!(cm.allow(&mut c, uid));
    assert!(pcie_on(&f, d) && cm.waiting().is_empty());
    assert_eq!([0, 1].map(|n| cm.pcie_at(n)), [true, false]);
    // pulled and put in at another port: it is known
    f.borrow_mut().unplug(0, 1);
    cm.poll(&mut c);
    let again = add_dock(&f, false);
    f.borrow_mut().routers[again].set_uid(uid);
    f.borrow_mut().plug(0, 3, again, 10_000);
    cm.poll(&mut c);
    assert!(pcie_on(&f, again) && cm.waiting().is_empty());
    assert_eq!(
        (
            cm.tunneled().len(),
            cm.tunneled()[0].uid,
            cm.host_port(Route(3))
        ),
        (1, uid, Some(1))
    );
    assert_eq!([0, 1].map(|n| cm.pcie_at(n)), [false, true]);
    // a no takes the tunnel away, the others stay
    cm.forbid(&mut c, uid);
    assert!(!pcie_on(&f, again) && cm.tunnels.iter().any(|t| t.kind == Kind::Usb3));
    assert_eq!(cm.waiting().len(), 1);
}

#[test]
fn a_device_behind_one_nobody_allowed_waits_for_both() {
    let (f, mut c) = setup();
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    let (first, second) = (add_dock(&f, false), add_dock(&f, false));
    let ids = [first, second].map(|r| f.borrow().routers[r].uid());
    f.borrow_mut().plug(0, 1, first, 10_000);
    cm.poll(&mut c);
    f.borrow_mut().plug(first, 3, second, 10_000);
    cm.poll(&mut c);
    assert_eq!(cm.waiting().len(), 2);
    // (this dock has no PCIe port of its own to lead further: only its own functions come)
    cm.allow(&mut c, ids[1]);
    assert!(
        !pcie_on(&f, first) && !pcie_on(&f, second),
        "its way leads through one without a yes"
    );
    cm.allow(&mut c, ids[0]);
    assert!(pcie_on(&f, first));
    cm.forbid(&mut c, ids[0]);
    assert!(cm.tunnels.iter().all(|t| t.kind != Kind::Pcie));
}

#[test]
fn a_device_without_an_id_cannot_be_allowed() {
    let (f, mut c) = setup();
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    for id in [0, u64::MAX] {
        let d = add_dock(&f, false);
        f.borrow_mut().routers[d].set_uid(id);
        f.borrow_mut().plug(0, 1, d, 10_000);
        cm.poll(&mut c);
        assert!(!cm.allow(&mut c, id) && !pcie_on(&f, d));
        f.borrow_mut().unplug(0, 1);
        cm.poll(&mut c);
    }
    // and the list ends
    assert!((1..200).filter(|u| cm.allow(&mut c, *u)).count() == crate::consent::ALLOWED_MOST);
}

#[test]
fn for_everybody_or_for_nobody() {
    let (f, mut c) = setup();
    let mut cm = Cm::new(Policy {
        pcie: Access::Never,
        ..DEFAULT
    });
    cm.start(&mut c).unwrap();
    let d = add_dock(&f, false);
    let uid = f.borrow().routers[d].uid();
    f.borrow_mut().plug(0, 1, d, 10_000);
    cm.poll(&mut c);
    assert!(cm.waiting().is_empty(), "nobody is asked");
    cm.allow(&mut c, uid);
    assert!(!pcie_on(&f, d));
    cm.set_access(&mut c, Access::Asked);
    assert!(pcie_on(&f, d), "the yes from before counts");
    cm.forbid(&mut c, uid);
    cm.set_access(&mut c, Access::Always);
    assert!(pcie_on(&f, d));
    cm.set_access(&mut c, Access::Asked);
    assert!(!pcie_on(&f, d) && cm.waiting().len() == 1);
}

#[test]
fn dock_present_at_start_and_monitor_later() {
    let (f, mut c) = setup();
    let d = add_dock(&f, false);
    f.borrow_mut().plug(0, 1, d, 5_000);
    f.borrow_mut().advance(10_000);
    f.borrow_mut().out.clear();
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    assert!(cm.routers.contains_key(&Route(1)));
    assert_eq!(cm.tunnels.len(), 1);
    // monitor plugged into the dock: hot plug on its DP OUT
    f.borrow_mut().routers[d]
        .adapters
        .get_mut(&5)
        .unwrap()
        .space[0x39 + 2] |= proto::DP_HPD;
    let ev = crate::ctl::Packet::Event {
        route: Route(1),
        port: 5,
        unplug: false,
    }
    .encode(true);
    f.borrow_mut().out.push_back(ev);
    cm.poll(&mut c);
    assert!(cm.tunnels.iter().any(|t| t.kind == Kind::Dp));
    // monitor pulled
    let ev = crate::ctl::Packet::Event {
        route: Route(1),
        port: 5,
        unplug: true,
    }
    .encode(true);
    f.borrow_mut().out.push_back(ev);
    cm.poll(&mut c);
    assert!(cm.tunnels.iter().all(|t| t.kind != Kind::Dp));
    assert!(f.borrow().routers[0].dp_taken.is_empty());
}

#[test]
fn daisy_chain_dp_over_two_links() {
    let (f, mut c) = setup();
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    let d1 = add_dock(&f, false);
    let d2 = add_dock(&f, true);
    f.borrow_mut().plug(0, 1, d1, 5_000);
    cm.poll(&mut c);
    f.borrow_mut().plug(d1, 3, d2, 5_000);
    cm.poll(&mut c);
    assert!(cm.routers.contains_key(&Route(0x301)));
    let dp = cm.tunnels.iter().find(|t| t.kind == Kind::Dp).unwrap();
    assert_eq!(dp.dst, (Route(0x301), 5));
    assert_eq!(dp.paths[0].hops.len(), 3);
    // the chain: host DP IN 5 -> host lane 1 -> dock1 lane 1 -> dock1 lane 3 -> dock2 lane 1 -> DP OUT
    let v = entry(&f, 0, 5, fixed::DP_VIDEO);
    let m = entry(&f, d1, 1, v.next_hop);
    assert_eq!(m.out_port, 3);
    let e = entry(&f, d2, 1, m.next_hop);
    assert_eq!((e.out_port, e.next_hop), (5, fixed::DP_VIDEO));
    // pulling the first dock removes both
    f.borrow_mut().unplug(0, 1);
    cm.poll(&mut c);
    assert_eq!(cm.routers.len(), 1);
    assert!(cm.tunnels.is_empty());
}

#[test]
fn lost_frames_are_retried() {
    let (f, mut c) = setup();
    f.borrow_mut().lose_every = 4;
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    let d = add_dock(&f, true);
    f.borrow_mut().plug(0, 1, d, 5_000);
    cm.poll(&mut c);
    assert_eq!(cm.tunnels.len(), 2, "{:?}", cm.log);
}

#[test]
fn errors_come_back_as_router_errors() {
    let (_f, mut c) = setup();
    // before the host router is configured only its router space answers
    let r = c.read(Route::HOST, Space::Adapter, 1, 0, 1);
    assert_eq!(r, Err(Error::Timeout));
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    let r = c.read(Route(1), Space::Router, 0, 0, 1);
    assert_eq!(r, Err(Error::Router(ErrorCode::LOCK)));
    let r = c.read(Route::HOST, Space::Adapter, 30, 0, 1);
    assert_eq!(r, Err(Error::Router(ErrorCode::NO_ADAPTER)));
    let r = c.read(Route::HOST, Space::Router, 0, 30, 4);
    assert_eq!(r, Err(Error::Router(ErrorCode::ADDRESS)));
}

/// A clock that also lets the simulated host interface deliver frames.
struct NhiClock(Rc<RefCell<SimNhi>>);

impl crate::chan::Clock for NhiClock {
    fn now_us(&mut self) -> u64 {
        self.0.borrow().fabric.borrow().now
    }

    fn delay_us(&mut self, us: u32) {
        let n = self.0.borrow_mut();
        n.fabric.borrow_mut().advance(us as u64);
        drop(n);
        self.0.borrow_mut().deliver();
    }
}

#[test]
fn whole_stack_over_the_host_interface_rings() {
    let f = Rc::new(RefCell::new(Fabric::new(beelink_host())));
    let mem = |base| Mem {
        base,
        bytes: Rc::new(RefCell::new(vec![0u8; ring_bytes(8)])),
    };
    let (tx, rx) = (mem(0x1000_0000), mem(0x2000_0000));
    let nhi = Rc::new(RefCell::new(SimNhi::new(
        f.clone(),
        vec![tx.clone(), rx.clone()],
    )));
    let mut link = Link::new(NhiRegs(nhi.clone()), 8, tx, rx).unwrap();
    link.start();
    let mut c = Chan::new(link, NhiClock(nhi.clone()));
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    let d = add_dock(&f, true);
    f.borrow_mut().plug(0, 1, d, 20_000);
    nhi.borrow_mut().deliver();
    cm.poll(&mut c);
    assert_eq!(cm.tunnels.len(), 2, "{:?}", cm.log);
    // more requests than descriptors: the rings wrapped many times
    assert!(f.borrow().requests > 100);
    assert_eq!(c.broken, 0);
    assert_eq!(c.t.pending(), 0);
    // ring 0 as Linux programs it on the Beelink: enabled, raw, 256-byte receive buffers
    let regs = &nhi.borrow().regs;
    assert_eq!(regs[&crate::nhi::TX_OPTIONS_BASE], 0xc000_0000);
    assert_eq!(regs[&crate::nhi::RX_OPTIONS_BASE], 0xc000_0000);
    assert_eq!(regs[&(crate::nhi::RX_OPTIONS_BASE + 4)], 0xffff_ffff);
    assert_eq!(regs[&(crate::nhi::RX_RING_BASE + 12)], 0x0100_0008);
}

/// The control channel over the rings of the simulated host interface.
type RingChan = Chan<Link<NhiRegs, Mem>, NhiClock>;

/// A running domain over the rings of a host interface, with a dock and its tunnels.
fn running() -> (Rc<RefCell<SimNhi>>, RingChan, Cm) {
    let f = Rc::new(RefCell::new(Fabric::new(beelink_host())));
    let mem = |base| Mem {
        base,
        bytes: Rc::new(RefCell::new(vec![0u8; ring_bytes(8)])),
    };
    let (tx, rx) = (mem(0x1000_0000), mem(0x2000_0000));
    let nhi = Rc::new(RefCell::new(SimNhi::new(
        f.clone(),
        vec![tx.clone(), rx.clone()],
    )));
    let mut link = Link::new(NhiRegs(nhi.clone()), 8, tx, rx).unwrap();
    link.start();
    let mut c = Chan::new(link, NhiClock(nhi.clone()));
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    let d = add_dock(&f, true);
    f.borrow_mut().plug(0, 1, d, 20_000);
    nhi.borrow_mut().deliver();
    cm.poll(&mut c);
    assert_eq!(cm.tunnels.len(), 2, "{:?}", cm.log);
    (nhi, c, cm)
}

#[test]
fn a_domain_that_is_shut_down_has_no_tunnel_and_no_ring() {
    let (nhi, mut c, mut cm) = running();
    assert!(nhi.borrow().rings_on());
    assert!(cm.shut_down(&mut c));
    assert!(cm.tunnels.is_empty() && !nhi.borrow().rings_on());
}

#[test]
fn a_ring_that_stays_on_is_no_confirmation() {
    let (nhi, mut c, mut cm) = running();
    nhi.borrow_mut().stuck = true;
    assert!(!cm.shut_down(&mut c));
}

#[test]
fn gone_at_any_moment_the_teardown_ends_soon() {
    let whole = {
        let (nhi, mut c, mut cm) = running();
        let before = nhi.borrow().accesses;
        assert!(cm.shut_down(&mut c));
        let after = nhi.borrow().accesses;
        after - before
    };
    for n in 0..whole {
        let (nhi, mut c, mut cm) = running();
        let start = nhi.borrow().fabric.borrow().now;
        {
            let mut s = nhi.borrow_mut();
            s.gone_after = Some(s.accesses + n);
        }
        assert!(cm.shut_down(&mut c), "after {n} of {whole}");
        let took = nhi.borrow().fabric.borrow().now - start;
        // every request notices it within a millisecond; without that each took three seconds
        assert!(took < 2_000_000, "after {n}: {took} us");
    }
}

/// A router that reports plug events without an end: they are taken in pieces, few wait, and an answer still comes through.
#[test]
fn a_flood_of_plug_events_keeps_neither_the_core_nor_the_memory() {
    let (f, mut c) = setup();
    let (route, port, unplug) = (Route::HOST, 1, false);
    let event = crate::ctl::Packet::Event {
        route,
        port,
        unplug,
    }
    .encode(true);
    f.borrow_mut()
        .out
        .extend(std::iter::repeat_n(event, 100_000));
    assert_eq!(c.notices().len(), 64);
    assert_eq!(f.borrow().out.len(), 100_000 - 64);
    assert!(c.read1(route, Space::Router, 0, 0).is_ok());
    assert!(f.borrow().out.is_empty());
    assert_eq!(c.notices().len(), 64);
}

#[test]
fn report_lists_routers_ports_and_tunnels() {
    let (f, mut c) = setup();
    let mut cm = Cm::new(DEFAULT);
    cm.start(&mut c).unwrap();
    let d = add_dock(&f, true);
    f.borrow_mut().plug(0, 1, d, 5_000);
    cm.poll(&mut c);
    let r = cm.report(&mut c);
    assert!(r.contains("router 0 8087:7ec2 usb4=2.0 upstream=7"), "{r}");
    assert!(r.contains("1:lane,2:lane,3:lane,4:lane,5:dp-in,6:dp-in,7:nhi,8:pcie-down,9:pcie-down,12:usb3-down,13:usb3-down"), "{r}");
    assert!(
        r.contains("  port 1 lane=up") && r.contains("  port 3 lane=unplugged"),
        "{r}"
    );
    assert!(r.contains("router 1 8087:5786"), "{r}");
    assert!(
        r.contains("tunnel usb3 0:12 -> 1:9 on") && r.contains("tunnel dp 0:5 -> 1:5 on"),
        "{r}"
    );
}
