//! PCI Express while the system runs (OFFEN-PLAN 3.20, 4.10, 7.18): the ports of the machine are watched for
//! what is put into their slots and taken out ([`steck`]) and for the errors on their links ([`fehler`]). What
//! to do is decided by `ultar_pcie` (host-tested); here are the configuration space, the ports' messages and the
//! way into the device list (`devices/hotplug.rs`).
//!
//! A port with a slot sends a message (MSI) when something changes; its handler only sets a flag, the work is done
//! where the kernel polls its devices ([`poll`]), without a lock held. Everything else is looked at once a second.
//!
//! The firmware may keep both to itself: errors where its table HEST says so (`fehler::firmware_first`). For
//! hot plug it could say so only in answer to `_OSC`, a method of its AML code, which this kernel does not
//! run; the port is taken over then as well (docs/archiv/integration/kernel-device-interfaces.md, „PCI hot plug“).

pub mod aussen;
mod fehler;
mod steck;
mod zustand;

use crate::driver::DEVICES;
use crate::pci::{read32, read32x, write32, write32x, Bar, PciDev};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use ultar_pcie::cap::{Cap, Kind};
use ultar_pcie::slot::Slot;
use ultar_pcie::{Bdf, Cfg};

pub use fehler::firmware_first;

/// Time between two looks at everything, and while a slot waits for time to pass.
const EVERY_MS: u64 = 1000;
const SOON_MS: u64 = 20;
/// Most ports with a message of their own (the vectors are the devices').
const MESSAGES: usize = 12;

/// The configuration space of the machine.
struct Raum;

impl Cfg for Raum {
    fn read(&mut self, at: Bdf, off: u16) -> u32 {
        if off < 0x100 { read32(at.bus, at.dev, at.func, off as u8) } else { read32x(at.bus, at.dev, at.func, off).unwrap_or(u32::MAX) }
    }
    fn write(&mut self, at: Bdf, off: u16, v: u32) {
        if off < 0x100 {
            write32(at.bus, at.dev, at.func, off as u8, v);
        } else {
            write32x(at.bus, at.dev, at.func, off, v);
        }
    }
    fn write16(&mut self, at: Bdf, off: u16, v: u16) {
        crate::pci::write16(at.bus, at.dev, at.func, off, v);
    }
    fn wait_ms(&mut self, ms: u32) {
        crate::arch::sleep_us(ms as u64 * 1000);
    }
}

/// A port the kernel watches.
struct Port {
    cap: Cap,
    /// Its error registers, when it collects errors (root ports; 0: none).
    aer: u16,
    slot: Option<Slot>,
    /// Vector of its messages (0: none, it is only looked at).
    vector: u8,
    /// Functions behind it that are being let go of ([`steck::Abbau`]).
    leaving: Option<steck::Abbau>,
}

static PORTS: spin::Mutex<Vec<Port>> = spin::Mutex::new(Vec::new());
/// A port sent a message.
static EVENT: AtomicBool = AtomicBool::new(false);
static NEXT: AtomicU64 = AtomicU64::new(0);
/// Messages received (`/proc/ultar/pcie`).
static MESSAGES_SEEN: AtomicU64 = AtomicU64::new(0);

fn on_message(_vector: u8) {
    MESSAGES_SEEN.fetch_add(1, Ordering::Relaxed);
    EVENT.store(true, Ordering::Release);
    crate::apic::wake_waiters();
}

/// A tunnel came or went, or somebody said yes: the slots are looked at now.
pub fn nudge() {
    EVENT.store(true, Ordering::Release);
}

/// Gives the port `at` its message; the vector, 0 without one.
fn message(at: Bdf) -> u8 {
    let Some(mut dev) = crate::pci::function(at.bus, at.dev, at.func) else { return 0 };
    let Some(vector) = crate::msi::alloc(on_message) else { return 0 };
    let apic = crate::apic::id();
    let done = if crate::msi::has_msi(&dev) {
        crate::msi::program_msi(&dev, vector, apic)
    } else if let Some(bar) = msix_bar(&dev) {
        dev.bars[bar.0] = Some(bar.1);
        let cmd = dev.r32(0x04) & 0xffff;
        dev.w32(0x04, cmd | 0x6);
        crate::msi::program_msix(&dev, &[crate::msi::MsixEntry { index: 0, vector }], apic)
    } else {
        Err("no message interrupt")
    };
    if done.is_err() {
        crate::msi::free(vector);
        return 0;
    }
    // the handler only sets a flag
    crate::irqwait::mark_safe(vector);
    vector
}

/// The register block with the MSI-X table of a bridge (the scan does not size a bridge's registers): as large as
/// the table needs.
fn msix_bar(dev: &PciDev) -> Option<(usize, Bar)> {
    let (at, _) = dev.caps().into_iter().find(|c| c.1 == 0x11)?;
    let entries = (dev.r32(at) >> 16 & 0x7ff) as u64 + 1;
    let table = dev.r32(at + 4);
    let i = (table & 7) as usize;
    let low = (i < 2).then(|| dev.r32(0x10 + i as u8 * 4))?;
    let high = if low >> 1 & 3 == 2 && i == 0 { dev.r32(0x14) as u64 } else { 0 };
    let addr = high << 32 | (low & !0xf) as u64;
    let size = ((table & !7) as u64 + entries * 16).next_multiple_of(4096);
    (low & 1 == 0 && addr != 0).then_some((i, Bar { addr, size, io: false }))
}

/// Watches the bridge `at` if it is a port with a slot or one that collects errors.
fn watch(at: Bdf) {
    let c = &mut Raum;
    let Some(cap) = Cap::of(c, at) else { return };
    if PORTS.lock().iter().any(|p| p.cap.at == at) {
        return;
    }
    let slot = steck::take_over(&cap);
    let aer = if matches!(cap.kind, Kind::RootPort | Kind::Collector) { fehler::take_over(&cap) } else { 0 };
    if slot.is_none() && aer == 0 {
        return;
    }
    let free = PORTS.lock().iter().filter(|p| p.vector != 0).count() < MESSAGES;
    let vector = if slot.is_some() && free { message(at) } else { 0 };
    if vector != 0 {
        steck::messages_on(&cap);
        fehler::messages_on(&cap, aer);
    }
    if let Some(s) = &slot {
        crate::kprintln!(
            "[steckplatz] {} an {:02x}:{:02x}.{}: {}{}, meldung {}",
            s.caps.number,
            at.bus,
            at.dev,
            at.func,
            if matches!(s.state, ultar_pcie::slot::State::Empty) { "leer" } else { "belegt" },
            if s.caps.surprise { ", abziehen ohne ankuendigung" } else { "" },
            if vector != 0 { "per unterbrechung" } else { "auf nachfrage" }
        );
    }
    PORTS.lock().push(Port { cap, aer, slot, vector, leaving: None });
}

/// Before a driver works: every port among `ats` looks who sends what comes up from behind it, so that the IOMMU can go
/// by the names. Without an IOMMU nothing goes by them, and the ports stay as they were.
pub fn separate(ats: impl Iterator<Item = Bdf>) {
    use crate::iommu::State;
    if matches!(crate::iommu::state(), State::Partial | State::Complete) {
        let ports = ats.filter(|&at| Cap::of(&mut Raum, at).is_some_and(|p| p.leads_down()));
        ports.for_each(|at| ultar_pcie::cap::separate(&mut Raum, at));
    }
}

/// After the drivers are bound: every function reports its errors, every port is watched.
pub fn start() {
    let bridges: Vec<Bdf> = DEVICES.lock().iter().filter(|b| b.dev.class == 0x06).map(|b| Bdf::new(b.dev.bus, b.dev.dev, b.dev.func)).collect();
    fehler::reports_on();
    bridges.into_iter().for_each(watch);
    zustand::remember();
}

/// New bridges behind a slot (a dock) have ports of their own.
fn watch_new(found: &[ultar_pcie::baum::Found]) {
    found.iter().filter(|f| f.bridge).for_each(|f| watch(f.at));
}

/// The ports among `ats` went with their device.
fn unwatch(ats: &[Bdf]) {
    let gone: Vec<Port> = {
        let mut ports = PORTS.lock();
        let (gone, stay) = core::mem::take(&mut *ports).into_iter().partition(|p| ats.contains(&p.cap.at));
        *ports = stay;
        gone
    };
    for p in gone.iter().filter(|p| p.vector != 0) {
        crate::irqwait::unmark_safe(p.vector);
        crate::msi::free(p.vector);
    }
}

/// From the kernel's polling path (`devices::poll`): slots and errors, when a port sent a message, else once a second.
pub fn poll() {
    let now = crate::arch::uptime_ms();
    if !EVENT.load(Ordering::Acquire) && now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    let Some(_g) = crate::devices::CONTROL.try_lock() else { return };
    EVENT.store(false, Ordering::Release);
    let soon = crate::heap::kernel(|| {
        let slots = steck::look(now);
        fehler::look(now);
        zustand::refresh();
        slots
    });
    NEXT.store(crate::arch::uptime_ms() + if soon { SOON_MS } else { EVERY_MS }, Ordering::Relaxed);
}

/// Test kernels only: slot `n` is switched off without the kernel's own bookkeeping knowing of it.
pub fn pull(n: u16) -> bool {
    let found = PORTS.lock().iter().find_map(|p| p.slot.filter(|s| s.caps.number == n && crate::testfehler::AN).map(|s| (p.cap, s.caps)));
    if let Some((cap, caps)) = found {
        // QEMU 8.2 takes the device out in this very write and crashes when another processor is inside its registers
        // at that moment: the lists are held, so no driver is
        let _held = loop {
            let usb = crate::drivers::gen_xhci::hold();
            if let (Some(net), Some(block)) = (crate::driver::NET.try_lock(), crate::driver::BLOCK.try_lock()) {
                break (usb, net, block);
            }
            drop(usb);
            crate::arch::pause();
        };
        steck::power(&cap, caps, false);
    }
    found.is_some()
}

/// `/proc/ultar/pcie`: the ports, their slots and what was reported.
pub fn text() -> String {
    let mut s = String::new();
    for p in PORTS.lock().iter() {
        let a = p.cap.at;
        let _ = write!(s, "anschluss {:02x}:{:02x}.{} fehlermeldung {} meldung {}", a.bus, a.dev, a.func, if p.aer != 0 { "an" } else { "-" }, if p.vector != 0 { "unterbrechung" } else { "nachfrage" });
        let _ = write!(s, " absender {}", if ultar_pcie::cap::separates(&mut Raum, a) { "geprueft" } else { "-" });
        if let Some(slot) = &p.slot {
            let word = match slot.state {
                _ if p.leaving.is_some() => "geht",
                _ if aussen::list().contains(&(a, false)) => "wartet auf ein ja",
                state => steck::word(state),
            };
            let _ = write!(s, " steckplatz {} {word}", slot.caps.number);
        }
        let _ = writeln!(s);
    }
    let _ = writeln!(s, "meldungen: {}", MESSAGES_SEEN.load(Ordering::Relaxed));
    fehler::text(&mut s);
    s
}
