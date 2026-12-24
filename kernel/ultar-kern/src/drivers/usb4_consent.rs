//! Who may have PCIe over USB4 (OFFEN-PLAN 4.10): the level, and the devices a person said yes to. The rules and the
//! tunnels are in `drivers/kernel/usb4` (`consent.rs`), the ports they come out of in `pcie/aussen.rs`; here is what
//! the rest of the system sees and says:
//!
//! `/sys/kernel/ultar/usb4` lists what waits and what is allowed; written to it (right `device_consent`: the device service, which
//! asks the person and remembers the answer): `allow <id>`, `forbid <id>`, `pcie ask`, `pcie off`. An id is the device's
//! (16 hexadecimal digits) or, for something the firmware connected, the port's address (`00:07.0`). `start` starts the
//! manager. Every change of what waits is announced (`change`, subsystem `usb4`).
//!
//! A no, or a stricter level, first lets go of what is in use behind the tunnel - file systems written out, drivers
//! off -, then the tunnel goes. While something there is in use the no is refused (`EBUSY`) and nothing changes.

use super::usb4::{with_domains, Domain};
use crate::pcie::aussen;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use spin::Mutex;
use ultar_pcie::Bdf;
use ultar_usb4::cm::Cm;
use ultar_usb4::consent::{Access, Device, ALLOWED_MOST};

/// The control file.
pub const CONTROL: &str = "/sys/kernel/ultar/usb4";
/// USB4 ports of one host interface, and the bit of [`OPEN`] for "every port".
const PORTS: u8 = 2;
const EVERY: u32 = 1 << 31;

const EPERM: i64 = 1;
const EINVAL: i64 = 22;
const EBUSY: i64 = 16;
const ENODEV: i64 = 19;
const ENOSPC: i64 = 28;

struct State {
    access: Access,
    allowed: Vec<u64>,
    /// Changes that wait until nothing behind their ports is in use.
    later: Vec<(Vec<u8>, Then)>,
    /// What was announced last.
    said: String,
}

#[derive(Clone, Copy)]
enum Then {
    Forbid(u64),
    Level,
}

static STATE: Mutex<State> = Mutex::new(State { access: Access::Asked, allowed: Vec::new(), later: Vec::new(), said: String::new() });
/// Ports with a tunnel, one bit each; read without a lock where the slots are looked at.
static OPEN: AtomicU32 = AtomicU32::new(0);
static TOUCHED: AtomicBool = AtomicBool::new(false);

/// Whether PCIe may come out of USB4 port `nth` (`None`: a port this manager does not know).
pub fn open(nth: Option<u8>) -> bool {
    let open = OPEN.load(Ordering::Acquire);
    open & EVERY != 0 || nth.is_some_and(|n| open & 1 << n != 0)
}

/// Something that waits came or went ([`poll`] announces it).
pub fn touched() {
    TOUCHED.store(true, Ordering::Release);
}

/// Level and list for a manager that starts.
pub(super) fn give(cm: &mut Cm) {
    let s = STATE.lock();
    cm.policy.pcie = s.access;
    cm.allowed = s.allowed.clone();
}

/// The devices of every domain that `pick` finds, each with its USB4 port (`None`: a host interface outside the
/// processor, whose tunnels end in a switch of its own).
fn devices(doms: &[Domain], pick: fn(&Cm) -> Vec<Device>) -> Vec<(Option<u8>, Device)> {
    let mut all = Vec::new();
    for d in doms {
        let Some((_, cm)) = &d.run else { continue };
        let port = |x: &Device| Some(d.number? * PORTS + cm.host_port(x.route)? as u8);
        all.extend(pick(cm).into_iter().map(|x| (port(&x), x)));
    }
    all
}

/// From the driver's poll: does what waited for the ports to be clear, notes which ports have a tunnel, announces what
/// changed.
pub(super) fn poll(doms: &mut [Domain]) {
    let mut s = STATE.lock();
    let (done, stay): (Vec<_>, Vec<_>) = core::mem::take(&mut s.later).into_iter().partition(|(ports, _)| ports.iter().all(|p| aussen::clear(*p)));
    s.later = stay;
    let access = s.access;
    drop(s);
    for (ports, then) in done {
        for (chan, cm) in doms.iter_mut().filter_map(|d| d.run.as_mut()) {
            match then {
                Then::Forbid(uid) => cm.forbid(chan, uid),
                Then::Level => cm.set_access(chan, access),
            }
        }
        ports.into_iter().for_each(aussen::again);
        touched();
    }
    let mut open = if access == Access::Always { EVERY } else { 0 };
    for (number, cm) in doms.iter().filter_map(|d| Some((d.number?, &d.run.as_ref()?.1))) {
        (0..PORTS).filter(|n| cm.pcie_at(*n as usize)).for_each(|n| open |= 1 << (number * PORTS + n));
    }
    if OPEN.swap(open, Ordering::AcqRel) != open {
        crate::pcie::nudge();
        touched();
    }
    if TOUCHED.swap(false, Ordering::AcqRel) {
        announce(doms);
    }
}

fn announce(doms: &[Domain]) {
    let now = lines(doms);
    let waits = now.lines().filter(|l| l.contains(" waits ")).count();
    let mut s = STATE.lock();
    if s.said != now {
        s.said = now;
        drop(s);
        crate::devices::events::emit("change", "/kernel/ultar/usb4", "usb4", &[("WAITS", format!("{waits}"))]);
    }
}

/// One line for each device and port: `device <id> waits|on <vendor>:<model> <route> <name>`, `port <address> waits|on`.
fn lines(doms: &[Domain]) -> String {
    let mut t = String::new();
    for (word, l) in [("waits", devices(doms, |c| c.waiting())), ("on", devices(doms, |c| c.tunneled()))] {
        for (_, d) in l {
            t += &format!("device {:016x} {word} {:04x}:{:04x} {} {}\n", d.uid, d.vendor, d.device, d.route, d.name);
        }
    }
    // nobody is asked while the level is "off"
    let asked = STATE.lock().access != Access::Never;
    for (a, on) in aussen::list().into_iter().filter(|p| p.1 || asked) {
        t += &format!("port {:02x}:{:02x}.{} {} \n", a.bus, a.dev, a.func, if on { "on" } else { "waits" });
    }
    t
}

/// The control file's content.
pub fn text() -> String {
    let devices = with_domains(|doms| lines(doms));
    let s = STATE.lock();
    let level = match s.access {
        Access::Never => "off",
        Access::Asked => "ask",
        Access::Always => "all",
    };
    let allowed: String = s.allowed.iter().map(|u| format!("allowed {u:016x}\n")).collect();
    format!("pcie {level}\n{allowed}{devices}")
}

enum Id {
    Device(u64),
    Port(Bdf),
}

fn id(t: &str) -> Option<Id> {
    if t.len() == 16 {
        return u64::from_str_radix(t, 16).ok().filter(|u| *u != 0 && *u != u64::MAX).map(Id::Device);
    }
    let (bus, rest) = t.split_once(':')?;
    let (dev, func) = rest.split_once('.')?;
    let hex = |t: &str| u8::from_str_radix(t, 16).ok();
    Some(Id::Port(Bdf::new(hex(bus)?, hex(dev).filter(|d| *d < 32)?, hex(func).filter(|f| *f < 8)?)))
}

/// A write to the control file; `every`: the level "all" as well (the console, checks on the bench).
pub fn control(text: &str, every: bool) -> Result<(), i64> {
    match text.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["start"] => {
            super::usb4::start().iter().for_each(|l| crate::kprintln!("[usb4] {l}"));
            Ok(())
        }
        ["pcie", "ask"] => level(Access::Asked),
        ["pcie", "off"] => level(Access::Never),
        ["pcie", "all"] if every => level(Access::Always),
        ["allow", t] => match id(t).ok_or(-EINVAL)? {
            Id::Device(uid) => allow(uid),
            Id::Port(_) if STATE.lock().access == Access::Never => Err(-EPERM),
            Id::Port(at) => aussen::allow(at).then_some(()).ok_or(-ENODEV),
        },
        ["forbid", t] => match id(t).ok_or(-EINVAL)? {
            Id::Device(uid) => forbid(uid),
            Id::Port(at) => aussen::forbid(at).map_err(|why| {
                crate::kprintln!("[aussen] {t}: bleibt, {why}");
                -EBUSY
            }),
        },
        _ => Err(-EINVAL),
    }
}

fn allow(uid: u64) -> Result<(), i64> {
    let mut s = STATE.lock();
    s.later.retain(|(_, t)| !matches!(t, Then::Forbid(u) if *u == uid));
    if !s.allowed.contains(&uid) {
        if s.allowed.len() >= ALLOWED_MOST {
            return Err(-ENOSPC);
        }
        s.allowed.push(uid);
    }
    drop(s);
    with_domains(|doms| {
        doms.iter_mut().filter_map(|d| d.run.as_mut()).for_each(|(chan, cm)| {
            cm.allow(chan, uid);
        });
    });
    touched();
    Ok(())
}

/// Lets go of what is behind `ports`, then `then` happens ([`poll`]).
fn after(ports: Vec<u8>, then: Then) -> Result<(), i64> {
    for p in &ports {
        if let Err(why) = aussen::let_out_of(*p) {
            crate::kprintln!("[usb4] anschluss {p}: bleibt, {why}");
            return Err(-EBUSY);
        }
    }
    STATE.lock().later.push((ports, then));
    Ok(())
}

fn forbid(uid: u64) -> Result<(), i64> {
    let mut ports = with_domains(|doms| devices(doms, |c| c.tunneled()));
    ports.retain(|(_, d)| d.uid == uid);
    after(ports.into_iter().filter_map(|(p, _)| p).collect(), Then::Forbid(uid))?;
    STATE.lock().allowed.retain(|u| *u != uid);
    Ok(())
}

fn level(access: Access) -> Result<(), i64> {
    let allowed = STATE.lock().allowed.clone();
    let mut ports = with_domains(|doms| devices(doms, |c| c.tunneled()));
    // those that may stay under the new level
    ports.retain(|(_, d)| !(access == Access::Always || access == Access::Asked && allowed.contains(&d.uid)));
    after(ports.into_iter().filter_map(|(p, _)| p).collect(), Then::Level)?;
    if access == Access::Never {
        for (at, _) in aussen::list().into_iter().filter(|p| p.1) {
            aussen::forbid(at).map_err(|_| -EBUSY)?;
        }
    }
    STATE.lock().access = access;
    touched();
    Ok(())
}
