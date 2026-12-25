//! DMA-Fehler als Unterbrechung (Stufe V3, OFFEN-PLAN 4.9): jede eingeschaltete Einheit meldet
//! einen aufgezeichneten Fehler über einen eigenen MSI-Vektor (FECTL/FEDATA/FEADDR). Der Handler
//! holt die Fehlerregister ab und gibt sie frei – ohne Speicher anzufordern, ohne PCI-Zugriff –
//! und legt sie in einen festen Ring ([`ultar_iommu::fault::Ring`]). Ausgewertet wird außerhalb
//! der Unterbrechung ([`work`]: Leerlauf von Kern 0, `report`, `/proc/ultar/iommu`): jeder Fehler
//! ins Protokoll (die ersten je Gerät ganz), ein Gerät mit einem Fehlersturm verliert den
//! Bus-Master ([`super::stopp::stop_device`]). Den Zugriff selbst hat die Einheit schon verhindert.
//! Ohne freien Vektor bleibt es bei der Abfrage (`report`). AMD-Vi: die Einheiten schreiben ihre
//! Ereignisse in ein Protokoll im Speicher und melden sie über die MSI ihrer eigenen PCI-Funktion
//! ([`arm_with`]); `take_all` liest es in denselben Ring.

use super::{rd32, rd64, wr32, CAP, FSTS, MAX_UNITS};
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use ultar_iommu::fault::{decode, records, Action, Counts, EventLimit, Fault, Ring};

// Fault-Event-Register (Spec 11.4.6–11.4.9)
const FECTL: u64 = 0x38;
const FEDATA: u64 = 0x3c;
const FEADDR: u64 = 0x40;
const FEUADDR: u64 = 0x44;
/// FSTS bits that are cleared by writing 1: overflow (0), advanced faults (2, 3), invalidation
/// queue errors (4–6).
const FSTS_W1C: u32 = 0x7d;

/// Register bases of the units that are on (0: free slot); read in the interrupt.
static BASES: [AtomicU64; MAX_UNITS] = [const { AtomicU64::new(0) }; MAX_UNITS];
/// The vector of the fault event (0: none, faults are only polled).
static VECTOR: AtomicU8 = AtomicU8::new(0);
/// Fault events delivered.
static EVENTS: AtomicU64 = AtomicU64::new(0);
/// Faults taken from the units, not yet looked at.
static RING: spin::Mutex<Ring> = spin::Mutex::new(Ring::new());
/// [`RING`] holds something.
static PENDING: AtomicBool = AtomicBool::new(false);
/// Faults per device so far (outside the interrupt only).
static COUNTS: spin::Mutex<Counts> = spin::Mutex::new(Counts::new());
/// Running number of the logged faults.
static SEEN: AtomicU64 = AtomicU64::new(0);
/// Reason code of the last fault looked at (for the remapping check, `ir::check`).
static LAST_REASON: AtomicU8 = AtomicU8::new(0);
/// Fault events per time window (in the interrupt): a flood masks the event for the window.
static LIMIT: spin::Mutex<EventLimit> = spin::Mutex::new(EventLimit::new());
/// The fault event is masked because of a flood ([`ultar_iommu::fault::EVENT_STORM`]).
static MASKED: AtomicBool = AtomicBool::new(false);
/// How often a flood masked the event.
static FLOODS: AtomicU64 = AtomicU64::new(0);

/// After the units switched on: notes the bases of the units that are on and points their fault
/// event at a vector of its own on this core (unmasked). Without a free vector the faults are
/// polled only.
pub(super) fn arm(bases: &[u64]) {
    for (slot, &b) in BASES.iter().zip(bases) {
        slot.store(b, Ordering::Relaxed);
    }
    let Some(vector) = crate::msi::alloc(on_event) else {
        crate::kprintln!("[iommu] fault events: no free vector - faults are polled only");
        return;
    };
    VECTOR.store(vector, Ordering::Relaxed);
    let apic = crate::apic::id();
    for &b in bases {
        wr32(b, FEDATA, vector as u32);
        wr32(b, FEADDR, 0xfee0_0000 | (apic & 0xff) << 12);
        wr32(b, FEUADDR, 0);
        // interrupt mask (bit 31) off
        wr32(b, FECTL, 0);
    }
    crate::kprintln!("[iommu] fault events: vector {vector:#x} on {} unit(s)", bases.len());
}

/// The fault event (interrupt): takes the records of every unit into the ring.
/// The fault event of an AMD IOMMU: a vector with the same handler; `program` sets up the units'
/// own MSI for it and says how many it reached.
pub(super) fn arm_with(program: impl FnOnce(u8) -> usize) {
    let Some(vector) = crate::msi::alloc(on_event) else {
        crate::kprintln!("[iommu] fault events: no free vector - faults are polled only");
        return;
    };
    VECTOR.store(vector, Ordering::Relaxed);
    let n = program(vector);
    crate::kprintln!("[iommu] fault events: vector {vector:#x} on {n} unit(s)");
}

fn on_event(_vector: u8) {
    EVENTS.fetch_add(1, Ordering::Relaxed);
    take_all();
    if LIMIT.lock().event(crate::arch::uptime_ms()) {
        // a flood (forged requester ids, a broken unit): no more events this window, the units
        // keep recording and [`work`] polls them; no printing here (interrupt)
        mask(true);
        MASKED.store(true, Ordering::Relaxed);
        FLOODS.fetch_add(1, Ordering::Relaxed);
    }
}

/// Masks (bit 31 of FECTL) or unmasks the fault event of every unit that is on.
fn mask(on: bool) {
    if super::amd::on() {
        return super::amd::event_interrupt(!on);
    }
    for slot in BASES.iter() {
        let base = slot.load(Ordering::Relaxed);
        if base == 0 {
            break;
        }
        wr32(base, FECTL, if on { 1 << 31 } else { 0 });
    }
}

/// Takes the recorded faults of every unit into [`RING`] and frees the records (F bit, write 1),
/// so the unit can record and signal the next one. Interrupts are off meanwhile (in the handler
/// anyway; elsewhere [`poll`] turns them off).
fn take_all() {
    let mut ring = RING.lock();
    if super::amd::on() {
        super::amd::take_events(&mut |f| {
            ring.push(f);
            PENDING.store(true, Ordering::Relaxed);
        });
        return;
    }
    for slot in BASES.iter() {
        let base = slot.load(Ordering::Relaxed);
        if base == 0 {
            break;
        }
        let (first, n) = records(rd64(base, CAP));
        for i in 0..n {
            let at = first + i * 16;
            let hi = rd64(base, at + 8);
            if let Some(f) = decode(rd64(base, at), hi) {
                ring.push(f);
                PENDING.store(true, Ordering::Relaxed);
                wr32(base, at + 12, 1 << 31);
            }
        }
        let st = rd32(base, FSTS);
        if st & FSTS_W1C != 0 {
            wr32(base, FSTS, st & FSTS_W1C);
        }
    }
}

/// Takes and evaluates what the units recorded (also without the interrupt).
pub(super) fn poll() {
    crate::apic::without_interrupts(take_all);
    work();
}

/// Evaluates the faults taken (outside the interrupt): log, count, stop a device in a storm.
/// Cheap when nothing is pending (Kern 0 calls it when idle).
pub fn work() {
    if MASKED.load(Ordering::Relaxed) {
        crate::apic::without_interrupts(take_all);
        if crate::apic::without_interrupts(|| LIMIT.lock().over(crate::arch::uptime_ms())) {
            MASKED.store(false, Ordering::Relaxed);
            crate::apic::without_interrupts(|| mask(false));
            crate::kprintln!(
                "[iommu] fault event flood ({} events within {} ms): the event was masked for that window, faults were polled",
                ultar_iommu::fault::EVENT_STORM,
                ultar_iommu::fault::WINDOW_MS
            );
        }
    }
    if !PENDING.swap(false, Ordering::Relaxed) {
        return;
    }
    loop {
        let Some(f) = crate::apic::without_interrupts(|| RING.lock().pop()) else { break };
        let now = crate::arch::uptime_ms();
        let action = crate::apic::without_interrupts(|| COUNTS.lock().record(f.sid, now));
        handle(f, action);
    }
}

fn handle(f: Fault, action: Action) {
    let (b, d, func) = f.bdf();
    let n = SEEN.fetch_add(1, Ordering::Relaxed);
    LAST_REASON.store(f.reason, Ordering::Relaxed);
    let message = ultar_iommu::irte::fault_reason(f.reason).or(ultar_iommu::amd::reason(f.reason).filter(|_| f.reason & ultar_iommu::amd::REASON_INTERRUPT != 0));
    if message.is_none() && !super::kontext::on_fault(b, d, func) && action != Action::Stop {
        // a device of a driver process that goes on faulting: the process ends and starts again
        crate::svcdev::pci::dma_fehler(b, d, func);
    }
    match action {
        Action::Log => match message {
            Some(why) => crate::kprintln!(
                "[iommu] fault {n}: device {b:02x}:{d:02x}.{func} interrupt message blocked: {why} (reason {:#x})",
                f.reason
            ),
            None => crate::kprintln!(
                "[iommu] fault {n}: device {b:02x}:{d:02x}.{func} (domain {}) address {:#x} reason {:#x} {} - blocked",
                super::domain_of(b, d, func).unwrap_or(0),
                f.addr,
                f.reason,
                if f.write { "write" } else { "read" }
            ),
        },
        Action::Count => {}
        Action::Stop => {
            crate::kprintln!(
                "[iommu] fault storm: device {b:02x}:{d:02x}.{func} reached {} faults within {} ms",
                ultar_iommu::fault::STORM,
                ultar_iommu::fault::WINDOW_MS
            );
            super::stopp::stop_device(super::dma::DmaDev::at(b, d, func), ultar_iommu::stop::Why::Storm);
            // a driver process holds it: it ends, its handle resets the device, init starts it again
            crate::svcdev::pci::dma_sturm(b, d, func);
        }
    }
}

/// One line for `/proc/ultar/iommu`.
pub(super) fn line() -> alloc::string::String {
    work();
    let untracked = crate::apic::without_interrupts(|| COUNTS.lock().untracked());
    let (total, lost) = (
        crate::apic::without_interrupts(|| COUNTS.lock().total()),
        crate::apic::without_interrupts(|| RING.lock().lost()),
    );
    let vector = VECTOR.load(Ordering::Relaxed);
    alloc::format!(
        "dma-fehler: {total} (verloren {lost}, ohne eigene zaehlung {untracked}, fluten {}); meldung: {}",
        FLOODS.load(Ordering::Relaxed),
        if vector == 0 {
            alloc::string::String::from("nur abfrage")
        } else {
            alloc::format!("unterbrechung {vector:#x}, {} mal", EVENTS.load(Ordering::Relaxed))
        }
    )
}

/// The reason code of the last fault evaluated (0: none yet).
pub(super) fn last_reason() -> u8 {
    LAST_REASON.load(Ordering::Relaxed)
}

/// Faults seen so far (all devices).
pub fn total() -> u64 {
    work();
    crate::apic::without_interrupts(|| COUNTS.lock().total())
}
