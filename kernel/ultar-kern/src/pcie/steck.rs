//! The hot-plug slots: what `ultar_pcie::slot` says is done here – power and light of the slot, setting up what was
//! put in (`ultar_pcie::baum`), letting go of what leaves (`devices/hotplug.rs`).

use super::{aussen, fehler, unwatch, watch_new, zustand, Raum, PORTS};
use alloc::vec::Vec;
use ultar_pcie::baum::{self, Fail};
use ultar_pcie::cap::{reg, Cap};
use ultar_pcie::slot::{ctl, Caps, Look, Slot, State, Step};
use ultar_pcie::Bdf;

/// Driver processes get this long to end before the slot is switched off all the same.
const END_MS: u64 = 10_000;

/// What happens to the functions that are let go of.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Then {
    /// They are gone already.
    Gone,
    /// They still answer; their slot is switched off.
    Off,
    /// They still answer and stay where they are, unused.
    Stays,
}

/// Letting go of what is behind a port: begun, waiting for driver processes to end.
pub(super) struct Abbau {
    ats: Vec<Bdf>,
    since: u64,
    /// The slot is switched off afterwards (it was not pulled).
    off: bool,
}

/// The slot of the port `cap`, if it has one that can be used while the system runs; its latched states are cleared.
pub(super) fn take_over(cap: &Cap) -> Option<Slot> {
    let c = &mut Raum;
    baum::slot_port(c, cap.at)?;
    let caps = Caps::of(cap.read(c, reg::SLTCAP), cap.read(c, reg::LNKCAP));
    cap.acknowledge(c, reg::SLTCTL, ctl::LATCHED);
    cap.acknowledge(c, reg::LNKCTL, 1 << 31 | 1 << 30);
    if caps.surprise {
        // a device that is pulled is no error of the link
        fehler::expect_surprise(cap);
    }
    let up = !baum::behind(c, cap.at).is_empty();
    Some(Slot::new(caps, up))
}

/// The port sends a message for every change of its slot.
pub(super) fn messages_on(cap: &Cap) {
    cap.control(&mut Raum, reg::SLTCTL, ctl::EVENTS | ctl::MESSAGE, ctl::EVENTS | ctl::MESSAGE);
}

/// The word for `/proc/ultar/pcie`.
pub(super) fn word(s: State) -> &'static str {
    match s {
        State::Empty => "leer",
        State::Settling { .. } => "kommt",
        State::Up { .. } => "belegt",
        State::Leaving { .. } => "taste gedrueckt",
        State::Off => "aus",
        State::Failed => "fehler",
    }
}

fn light(cap: &Cap, caps: Caps, v: u32) {
    if caps.light {
        cap.control(&mut Raum, reg::SLTCTL, ctl::LIGHT, v);
    }
}

pub(super) fn power(cap: &Cap, caps: Caps, on: bool) {
    if caps.power {
        cap.control(&mut Raum, reg::SLTCTL, ctl::POWER_OFF, if on { 0 } else { ctl::POWER_OFF });
    }
    light(cap, caps, if on { ctl::LIGHT_BLINK } else { ctl::LIGHT_OFF });
}

/// One look at every slot; `true`: one of them waits for time to pass. Under `devices::CONTROL`.
pub(super) fn look(now: u64) -> bool {
    let list: Vec<(Cap, Slot)> = PORTS.lock().iter().filter_map(|p| Some((p.cap, p.slot?))).collect();
    let mut soon = false;
    for (cap, mut slot) in list {
        match leaving(&cap, now) {
            Some(true) => {}
            Some(false) => {
                soon = true;
                continue;
            }
            // (gone with the dock it belonged to)
            None => continue,
        }
        let c = &mut Raum;
        let (s, l) = (cap.read(c, reg::SLTCTL), cap.read(c, reg::LNKCTL));
        if s == u32::MAX {
            continue;
        }
        if s & ctl::LATCHED != 0 {
            cap.acknowledge(c, reg::SLTCTL, s & ctl::LATCHED);
        }
        let l = Look::of(s, l);
        let step = slot.look(now, l);
        act(&cap, &mut slot, step, now);
        if !l.present && !l.link {
            aussen::emptied(cap.at);
        }
        match slot.state {
            State::Up { gone: 0 } if !aussen::may(cap.at) => refuse(&cap, &mut slot, now),
            State::Failed | State::Off if aussen::came(cap.at) => slot.state = State::Empty,
            _ => {}
        }
        soon |= slot.waits();
        if let Some(p) = PORTS.lock().iter_mut().find(|p| p.cap.at == cap.at) {
            soon |= p.leaving.is_some();
            p.slot = Some(slot);
        }
    }
    soon
}

/// The port still lets go of something: `false` until that is done (then the slot is switched off). `None`: the port
/// is not watched any more.
fn leaving(cap: &Cap, now: u64) -> Option<bool> {
    let (since, ats) = {
        let ports = PORTS.lock();
        match &ports.iter().find(|p| p.cap.at == cap.at)?.leaving {
            None => return Some(true),
            Some(a) => (a.since, a.ats.clone()),
        }
    };
    if !crate::devices::hotplug::left(&ats) && now - since < END_MS {
        return Some(false);
    }
    let mut ports = PORTS.lock();
    let p = ports.iter_mut().find(|p| p.cap.at == cap.at)?;
    let (a, caps) = (p.leaving.take()?, p.slot?.caps);
    drop(ports);
    unwatch(&a.ats);
    crate::devices::hotplug::forget(&a.ats);
    zustand::forget(&a.ats);
    if a.off {
        power(cap, caps, false);
        crate::kprintln!("[steckplatz] {}: ausgeschaltet, kann entnommen werden", caps.number);
    }
    Some(true)
}

/// What is behind a port to the outside waits for a yes; it stays switched on, and unused.
fn refuse(cap: &Cap, slot: &mut Slot, now: u64) {
    let_go(cap, functions(cap), Then::Stays, now);
    slot.settled(false);
    light(cap, slot.caps, ctl::LIGHT_OFF);
    aussen::waits(cap.at);
}

fn act(cap: &Cap, slot: &mut Slot, step: Step, now: u64) {
    let (n, caps) = (slot.caps.number, slot.caps);
    match step {
        Step::Wait => {}
        Step::PowerOn => {
            crate::kprintln!("[steckplatz] {n}: etwas gesteckt");
            power(cap, caps, true);
        }
        Step::BringUp if !aussen::may(cap.at) => refuse(cap, slot, now),
        Step::BringUp => {
            let r = bring_up(cap);
            slot.settled(r.is_ok());
            light(cap, caps, if r.is_ok() { ctl::LIGHT_ON } else { ctl::LIGHT_OFF });
            if let Err(e) = r {
                crate::kprintln!("[steckplatz] {n}: nicht eingerichtet: {}", e.text());
                power(cap, caps, false);
            }
        }
        Step::Announce => {
            crate::kprintln!("[steckplatz] {n}: taste gedrueckt, abmeldung in 5 s (noch einmal druecken: bleibt)");
            light(cap, caps, ctl::LIGHT_BLINK);
        }
        Step::Keep => {
            crate::kprintln!("[steckplatz] {n}: bleibt");
            light(cap, caps, ctl::LIGHT_ON);
        }
        Step::TakeOut => {
            let ats = functions(cap);
            if let Some(why) = crate::devices::hotplug::held(&ats) {
                crate::kprintln!("[steckplatz] {n}: bleibt, {why}");
                light(cap, caps, ctl::LIGHT_ON);
                slot.refused();
                return;
            }
            let_go(cap, ats, Then::Off, now);
        }
        Step::Lost => {
            crate::kprintln!("[steckplatz] {n}: geraet weg");
            power(cap, caps, false);
            let_go(cap, functions(cap), Then::Gone, now);
        }
        Step::GiveUp => {
            crate::kprintln!("[steckplatz] {n}: keine verbindung zum geraet, ausgeschaltet");
            power(cap, caps, false);
        }
    }
}

/// The functions behind the port that the device list knows (what was pulled answers no more), parents first.
pub(super) fn functions(cap: &Cap) -> Vec<Bdf> {
    let numbers = ultar_pcie::Cfg::read(&mut Raum, cap.at, 0x18);
    let (sec, sub) = ((numbers >> 8) as u8, (numbers >> 16) as u8);
    let list = crate::driver::DEVICES.lock();
    let mut ats: Vec<Bdf> = list.iter().filter(|b| !b.gone).map(|b| Bdf::new(b.dev.bus, b.dev.dev, b.dev.func)).filter(|a| sec > cap.at.bus && (sec..=sub).contains(&a.bus)).collect();
    ats.sort();
    ats
}

/// Lets go of the functions `ats` behind the port; [`look`] finishes it when their driver processes have ended.
pub(super) fn let_go(cap: &Cap, ats: Vec<Bdf>, then: Then, now: u64) {
    if ats.is_empty() {
        return;
    }
    crate::devices::hotplug::leave(&ats, then != Then::Gone);
    if let Some(p) = PORTS.lock().iter_mut().find(|p| p.cap.at == cap.at) {
        p.leaving = Some(Abbau { ats, since: now, off: then == Then::Off });
    }
}

/// Sets up what is behind the port and hands it to the device list.
fn bring_up(cap: &Cap) -> Result<(), Fail> {
    aussen::opened(cap.at);
    let found = baum::bring_up(&mut Raum, cap)?;
    super::separate(found.iter().map(|f| f.at));
    let devs = found.iter().filter_map(|f| crate::pci::function(f.at.bus, f.at.dev, f.at.func)).collect();
    found.iter().for_each(|f| fehler::report_on(f.at));
    crate::devices::hotplug::arrive(devs);
    watch_new(&found);
    zustand::remember();
    Ok(())
}
