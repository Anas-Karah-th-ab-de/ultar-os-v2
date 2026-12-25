//! Ports people plug into from outside (OFFEN-PLAN 4.10): the PCIe root ports where USB4 tunnels end, and any port
//! the firmware names so (`_DSD`, `ExternalFacingPort`). What hangs there writes into memory as far as its IOMMU domain
//! goes and names itself as it likes, so nothing behind such a port is used before a person said yes: neither what is
//! plugged in nor what the firmware had connected already when the kernel started.
//!
//! Where this kernel's own connection manager built the tunnel, the yes belongs to the device and the tunnel is the proof
//! of it (`drivers/usb4_consent.rs`). Where the firmware built it nobody knows the device: then the yes is one for
//! this port and ends when it is empty. One port is open from the start: the one the system itself came through
//! (`efi/startweg.rs`).

use super::{steck, Raum, PORTS};
use crate::pci::PciDev;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_pcie::slot::State;
use ultar_pcie::{Bdf, Cfg};

struct Port {
    at: Bdf,
    /// The USB4 port, counted over the host interfaces (`None`: only the firmware's tables name this one).
    nth: Option<u8>,
    /// Somebody said yes to what is there now.
    yes: bool,
    /// Something is there and waits for a yes.
    waits: bool,
    /// What is there is to be looked for once more.
    anew: bool,
}

static OUTSIDE: spin::Mutex<Vec<Port>> = spin::Mutex::new(Vec::new());

fn with<R>(at: Bdf, f: impl FnOnce(&mut Port) -> R) -> Option<R> {
    OUTSIDE.lock().iter_mut().find(|p| p.at == at).map(f)
}

/// Decoding and bus mastering of the port: without them nothing passes it in either direction.
fn passes(at: Bdf, on: bool) {
    let cmd = Raum.read(at, 0x04) as u16;
    Raum.write16(at, 0x04, if on { cmd | 7 } else { cmd & !7 });
}

/// Right after the bus was scanned: notes the ports to the outside and takes what is behind them out of the list
/// `devs` - it gets no IOMMU domain and no driver.
pub fn keep_out(mut devs: Vec<PciDev>) -> Vec<PciDev> {
    let start = crate::efi::startweg::port();
    for p in devs.iter().filter(|d| d.class == 0x06 && d.bus == 0) {
        let nth = ultar_usb4::ident::tunnel_port(p.vendor, p.device);
        if nth.is_some() || crate::devices::acpi::outside(p.dev, p.func) {
            let (at, yes) = (Bdf::new(p.bus, p.dev, p.func), start == Some((p.dev, p.func)));
            crate::kprintln!("[aussen] {}: anschluss nach aussen{}", p.id(), if yes { ", offen: das system kam von dort" } else { "" });
            OUTSIDE.lock().push(Port { at, nth, yes, waits: false, anew: false });
        }
    }
    let closed: Vec<Bdf> = OUTSIDE.lock().iter().filter(|p| !p.yes).map(|p| p.at).collect();
    for at in closed {
        let numbers = Raum.read(at, 0x18);
        let (sec, sub) = ((numbers >> 8) as u8, (numbers >> 16) as u8);
        let before = devs.len();
        devs.retain(|d| sec <= at.bus || !(sec..=sub).contains(&d.bus));
        passes(at, false);
        if devs.len() < before {
            crate::kprintln!("[aussen] {:02x}:{:02x}.{}: {} geraet(e) dahinter bleiben aussen vor, bis jemand ja sagt", at.bus, at.dev, at.func, before - devs.len());
        }
    }
    devs
}

/// Whether what is behind the port `at` may be used (always, for a port that does not lead outside).
pub(super) fn may(at: Bdf) -> bool {
    with(at, |p| p.yes || crate::drivers::usb4_consent::open(p.nth)).unwrap_or(true)
}

/// Whether the port `at` leads outside.
pub(super) fn is(at: Bdf) -> bool {
    with(at, |_| ()).is_some()
}

/// What is behind `at` may be used now: lets the port pass.
pub(super) fn opened(at: Bdf) {
    if is(at) {
        passes(at, true);
    }
}

/// Something at `at` waits for a yes.
pub(super) fn waits(at: Bdf) {
    passes(at, false);
    if with(at, |p| !core::mem::replace(&mut p.waits, true)) == Some(true) {
        crate::kprintln!("[aussen] {:02x}:{:02x}.{}: wartet auf ein ja", at.bus, at.dev, at.func);
        crate::drivers::usb4_consent::touched();
    }
}

/// Whether something waited at `at` and may be used now; it is said once.
pub(super) fn came(at: Bdf) -> bool {
    let came = with(at, |p| p.waits || p.anew).unwrap_or(false) && may(at);
    if came {
        with(at, |p| (p.waits, p.anew) = (false, false));
        crate::drivers::usb4_consent::touched();
    }
    came
}

/// Nothing is at `at` any more: a yes to what was there does not hold for what comes next.
pub(super) fn emptied(at: Bdf) {
    let was = |p: &mut Port| core::mem::take(&mut p.yes) | core::mem::take(&mut p.waits) | core::mem::take(&mut p.anew);
    if with(at, was) == Some(true) {
        crate::drivers::usb4_consent::touched();
    }
}

/// The ports with something that has no tunnel of the kernel's own manager: address, and whether it is in use
/// (else it waits).
pub fn list() -> Vec<(Bdf, bool)> {
    OUTSIDE.lock().iter().filter(|p| p.waits || p.yes).map(|p| (p.at, p.yes)).collect()
}

/// A person's yes to what is at the port `at` now. `false`: no such port, or nothing there.
pub fn allow(at: Bdf) -> bool {
    let done = with(at, |p| {
        p.yes |= p.waits;
        p.yes
    });
    super::nudge();
    done == Some(true)
}

/// The yes for the port `at` is taken back. What is there is let go of in order. `Err`: why it stays.
pub fn forbid(at: Bdf) -> Result<(), String> {
    if with(at, |p| p.yes) != Some(true) {
        return Err(String::from("nichts freigegeben"));
    }
    let_out(at)?;
    with(at, |p| p.yes = false);
    waits(at);
    Ok(())
}

/// The port where the tunnel of USB4 port `nth` ends.
fn port_of(nth: u8) -> Option<Bdf> {
    OUTSIDE.lock().iter().find(|p| p.nth == Some(nth)).map(|p| p.at)
}

/// Lets go of everything behind USB4 port `nth` in order - file systems written out, drivers off - before its tunnel goes.
/// `Err`: something is in use and stays.
pub fn let_out_of(nth: u8) -> Result<(), String> {
    port_of(nth).map_or(Ok(()), let_out)
}

/// Whether nothing behind USB4 port `nth` is in use any more.
pub fn clear(nth: u8) -> bool {
    let Some(at) = port_of(nth) else { return true };
    let cap = PORTS.lock().iter().find(|p| p.cap.at == at).map(|p| (p.cap, p.leaving.is_some()));
    cap.is_none_or(|(cap, leaving)| !leaving && steck::functions(&cap).is_empty())
}

/// What is left behind USB4 port `nth` (a device further along the chain went) is looked for anew.
pub fn again(nth: u8) {
    if let Some(at) = port_of(nth) {
        with(at, |p| p.anew = true);
        super::nudge();
    }
}

fn let_out(at: Bdf) -> Result<(), String> {
    let _g = crate::devices::CONTROL.lock();
    let Some(cap) = ultar_pcie::cap::Cap::of(&mut Raum, at) else { return Ok(()) };
    let ats = steck::functions(&cap);
    if ats.is_empty() {
        return Ok(());
    }
    if !PORTS.lock().iter().any(|p| p.cap.at == at && p.slot.is_some()) {
        return Err(String::from("der anschluss hat keinen steckplatz"));
    }
    if let Some(why) = crate::devices::hotplug::held(&ats) {
        return Err(why);
    }
    steck::let_go(&cap, ats, steck::Then::Stays, crate::arch::uptime_ms());
    if let Some(s) = PORTS.lock().iter_mut().find(|p| p.cap.at == at).and_then(|p| p.slot.as_mut()) {
        s.state = State::Off;
    }
    super::nudge();
    Ok(())
}
