//! „Falsche Domäne“ (OFFEN-PLAN 7.27): der Eintrag, der ein Gerät auf seine Seitentabelle zeigt, gegen das,
//! was der Kern dort geschrieben hat (`ultar_iommu::kontext`, host-getestet). Zeigt er auf eine fremde Tabelle,
//! erreicht das Gerät die Puffer eines anderen Geräts und seine eigenen nicht mehr; ohne Vergleich fiele das nur
//! auf, wenn dabei ein DMA-Fehler entsteht. Verglichen wird vor jedem Binden ([`ready`]), wenn ein Treiberprozess das
//! Gerät zurückgibt ([`returned`]), bei jedem DMA-Fehler ([`on_fault`]) und einmal je Sekunde für alle Geräte ([`watch`]).
//!
//! Ein falscher Eintrag wird durch den richtigen ersetzt, und jede Einheit verwirft, was sie davon zwischengespeichert
//! hat; bestätigt eine das nicht, bleibt das Gerät bis zum Neustart gestoppt (fail-closed). Hält ein Treiberprozess
//! das Gerät, endet er: sein Gerät hat in der falschen Zeit gelesen und geschrieben, was niemand kennt; der
//! Abbau setzt es zurück, der nächste Start bindet es mit der richtigen Domäne. Einem Kerntreiber fehlen höchstens
//! Antworten, die seine Fristen behandeln.

use super::dma::DmaDev;
use super::{amd, state, stop_device, Domain, State, Why, DOMAINS, ROOT, UNITS};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use ultar_iommu::inval::Unconfirmed;
use ultar_iommu::kontext::{self, Wrong};

/// Time between two looks at every device.
const EVERY_MS: u64 = 1000;
static NEXT: AtomicU64 = AtomicU64::new(0);
/// Wrong entries found since the start (`/proc/ultar/iommu`).
static FOUND: AtomicU64 = AtomicU64::new(0);

fn read(at: u64) -> u64 {
    // SAFETY: `at` lies in the root, a context or the device table, identity-mapped kernel pages that are
    // never freed (`tables::build_root`, `amd::build`); aligned.
    unsafe { core::ptr::read_volatile(at as *const u64) }
}

/// Writes the words `e` at `at`, first word 0 (not present) until the others stand.
pub(super) fn write(at: u64, e: &[u64]) {
    // SAFETY: as in `read`; the caller holds the lock of the domains.
    let put = |i: usize, v: u64| unsafe { core::ptr::write_volatile((at + i as u64 * 8) as *mut u64, v) };
    put(0, 0);
    super::flush_range(at, 8);
    for (i, &w) in e.iter().enumerate().skip(1) {
        put(i, w);
    }
    put(0, e[0]);
    super::flush_range(at, e.len() as u64 * 8);
}

/// The root entry of the bus of `d` (VT-d).
fn root_of(d: &Domain) -> u64 {
    ROOT.load(Ordering::Relaxed) + d.bus as u64 * 16
}

/// What is wrong with the entry of `d`, if anything.
fn wrong(d: &Domain) -> Option<Wrong> {
    if d.ctx == 0 {
        return None;
    }
    if amd::on() {
        return kontext::amd(core::array::from_fn(|i| read(d.ctx + i as u64 * 8)), d.want);
    }
    let found = [read(d.ctx), read(d.ctx + 8)];
    kontext::root(read(root_of(d)), d.ctx).or_else(|| kontext::vtd(found, [d.want[0], d.want[1]]))
}

/// Has every unit forget what it cached of the device behind the entry `ctx` and of the domains `dids` (the one
/// it named and the one it names now); VT-d: everything.
fn forget(ctx: u64, dids: [u16; 2]) -> Result<(), Unconfirmed> {
    if amd::on() {
        return amd::flush_device(ctx, dids);
    }
    let bases: Vec<u64> = UNITS.lock().iter().filter(|u| u.on).map(|u| u.base).collect();
    let mut r = Ok(());
    for b in bases {
        r = r.and(super::invalidate_all(b).map_err(|_| Unconfirmed::Ignored));
    }
    r
}

/// Writes the entry of `d` (and its bus' root entry) the way the kernel made it.
fn restore(d: &Domain) -> Result<(), Unconfirmed> {
    let named = read(d.ctx + 8) as u16;
    if amd::on() {
        write(d.ctx, &d.want);
    } else {
        write(root_of(d), &[d.ctx & !0xfff | 1, 0]);
        write(d.ctx, &d.want[..2]);
    }
    forget(d.ctx, [d.did, named])
}

/// Puts the entry of a device in force that was plugged in (`neu.rs`); `true`: every unit confirmed it.
pub(super) fn enter(d: &Domain) -> bool {
    restore(d).is_ok()
}

/// One device found wrong: what was wrong and whether every unit confirmed the right entry.
type Finding = (DmaDev, Wrong, bool);

/// Compares the domains `which` picks and restores wrong entries.
fn look(which: impl Fn(&Domain) -> bool) -> Vec<Finding> {
    crate::apic::without_interrupts(|| {
        let list = DOMAINS.lock();
        let bad = list.iter().filter(|d| which(d)).filter_map(|d| Some((d, wrong(d)?)));
        bad.map(|(d, w)| (DmaDev::at(d.bus, d.dev, d.func), w, restore(d).is_ok())).collect()
    })
}

/// Reports a finding; a device no unit confirmed stops, a driver process that holds it ends.
fn act(f: &Finding) {
    tell(f);
    crate::svcdev::pci::falsche_domaene(f.0.bus, f.0.dev, f.0.func);
}

fn tell(&(dev, w, confirmed): &Finding) {
    FOUND.fetch_add(1, Ordering::Relaxed);
    let (b, d, f) = (dev.bus, dev.dev, dev.func);
    crate::kprintln!(
        "[iommu] {b:02x}:{d:02x}.{f}: falsche domaene ({}) - eintrag {}",
        w.text(),
        if confirmed { "wiederhergestellt" } else { "nicht bestaetigt" }
    );
    if !confirmed {
        stop_device(dev, Why::Unconfirmed);
    }
}

fn on() -> bool {
    matches!(state(), State::Partial | State::Complete) && ROOT.load(Ordering::Relaxed) != 0
}

/// Before `dev` gets a driver: its entry is right (restored if it was not). `false`: no unit confirmed it, the
/// device is stopped and must not be bound.
pub fn ready(dev: DmaDev) -> bool {
    let found = if on() { look(|d| (d.bus, d.dev, d.func) == (dev.bus, dev.dev, dev.func)) } else { Vec::new() };
    found.iter().for_each(act);
    found.iter().all(|f| f.2)
}

/// `dev` goes back to the kernel (its driver process ended, or ends right now because the device failed): its entry is
/// right before its buffers are freed – with a wrong one they would leave a domain the device is not in.
pub fn returned(dev: DmaDev) {
    if on() {
        look(|d| (d.bus, d.dev, d.func) == (dev.bus, dev.dev, dev.func)).iter().for_each(tell);
    }
}

/// A DMA fault of `bus:dev.func`: `true` when its entry was wrong (now restored, reported).
pub(super) fn on_fault(bus: u8, dev: u8, func: u8) -> bool {
    let found = look(|d| (d.bus, d.dev, d.func) == (bus, dev, func));
    found.iter().for_each(act);
    !found.is_empty()
}

/// Every device, at most once in [`EVERY_MS`] (core 0, no lock held).
pub(super) fn watch() {
    let now = crate::arch::uptime_ms();
    if !on() || now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + EVERY_MS, Ordering::Relaxed);
    look(|_| true).iter().for_each(act);
}

/// Wrong entries found since the start.
pub(super) fn found() -> u64 {
    FOUND.load(Ordering::Relaxed)
}

/// Points `dev` at the domain of another device (`testfehler geraet … domaene`, console `iommu domaene`):
/// what a fault of the kernel's own bookkeeping would do. `false` without such devices.
pub fn point_elsewhere(dev: DmaDev) -> bool {
    crate::apic::without_interrupts(|| {
        let list = DOMAINS.lock();
        let is = |d: &&Domain| (d.bus, d.dev, d.func) == (dev.bus, dev.dev, dev.func);
        let (Some(d), Some(other)) = (list.iter().find(is), list.iter().find(|d| !is(d) && d.ctx != 0)) else {
            return false;
        };
        if d.ctx == 0 {
            return false;
        }
        write(d.ctx, if amd::on() { &other.want } else { &other.want[..2] });
        forget(d.ctx, [d.did, other.did]).is_ok()
    })
}

/// Check on a running system (console `iommu domaene`): the entry of virtio-rng names a foreign table, the
/// next look finds it and puts the right one back. A line with the outcome.
pub fn check_domain() -> alloc::string::String {
    let (true, Some(dev)) = (on(), super::dma::rng()) else {
        return alloc::string::String::from("iommu domaene: kein virtio-rng mit eigener domaene");
    };
    let before = found();
    let moved = point_elsewhere(dev);
    let seen = look(|d| (d.bus, d.dev, d.func) == (dev.bus, dev.dev, dev.func));
    seen.iter().for_each(act);
    let ok = moved && matches!(seen[..], [(_, Wrong::Table, true)]) && found() == before + 1 && ready(dev) && found() == before + 1;
    alloc::format!("iommu domaene: fremde tabelle {}", if ok { "erkannt, eintrag wiederhergestellt (ok)" } else { "NICHT erkannt" })
}
