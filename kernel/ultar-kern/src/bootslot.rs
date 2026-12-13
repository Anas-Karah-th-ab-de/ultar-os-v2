//! The slot this kernel was started from (A/B start chain, see `kernel/ultar-loader`).
//!
//! The loader passes `ultar.slot=a|b`, `ultar.trial=1` for a counted attempt, the GPT GUID of
//! the disk it read the slot table from, and the time it spent, as UEFI load options. Without
//! them the kernel was started directly (installation medium, installation from before A/B):
//! it then mounts its root the old way. Load options with a malformed `ultar.` word are
//! refused as a whole: the kernel then mounts no system partition at all rather than guess.
//! `ultar.rescue=1`: the loader started this kernel as the rescue image (`\EFI\ULTAR\RESCUE.EFI`,
//! signed as such) because no slot could be started – no system partition is mounted, the start
//! says so, and the kernel console stays closed as on an installed system.
//! `ultar.floor=<n>`: the loader's rollback floor in force (its UEFI variable, anchored in the TPM);
//! the verified start takes it as a lower bound of the system floor (`verity.rs`, B-04). It is only
//! taken together with a slot: a kernel started without the loader has no such value.

use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use spin::Mutex;
use ultar_slots::layout::BootOptions;
use ultar_slots::Slot;

const NONE: u8 = 0xFF;
static SLOT: AtomicU8 = AtomicU8::new(NONE);
static TRIAL: AtomicBool = AtomicBool::new(false);
static REFUSED: AtomicBool = AtomicBool::new(false);
static RESCUE: AtomicBool = AtomicBool::new(false);
static LOADER_TICKS: AtomicU64 = AtomicU64::new(0);
/// The loader's rollback floor, valid when [`HAS_FLOOR`] is set.
static LOADER_FLOOR: AtomicU64 = AtomicU64::new(0);
static HAS_FLOOR: AtomicBool = AtomicBool::new(false);
/// The updater confirmed this trial (the running slot is marked successful in the slot table).
static CONFIRMED: AtomicBool = AtomicBool::new(false);

/// Seconds a trial start has to be confirmed in (OFFEN-PLAN 7.5): after that the watchdog is no
/// longer reloaded and restarts the machine, the loader spends the attempt. The updater confirms
/// after its health check (`health_wait_seconds`, default 120 s); shorter in emulator tests
/// (`ULTAR_PROBE_S` at build time).
pub fn probe_secs() -> u64 {
    option_env!("ULTAR_PROBE_S")
        .and_then(|s| s.parse().ok())
        .unwrap_or(600)
}
static DISK: Mutex<Option<[u8; 16]>> = Mutex::new(None);

/// Takes the load options of this image (UTF-16 units, as the firmware passed them).
pub fn init(options: &[u16]) {
    match BootOptions::parse(options) {
        Ok(o) => {
            // a slot without the disk it lives on is not usable: the partitions would be guessed
            if let (Some(slot), Some(disk)) = (o.slot, o.disk) {
                SLOT.store(slot.index() as u8, Ordering::Relaxed);
                *DISK.lock() = Some(disk);
                if let Some(f) = o.floor {
                    LOADER_FLOOR.store(f, Ordering::Relaxed);
                    HAS_FLOOR.store(true, Ordering::Relaxed);
                }
            } else if o.slot.is_some() {
                REFUSED.store(true, Ordering::Relaxed);
            }
            if o.rescue {
                RESCUE.store(true, Ordering::Relaxed);
                // the disk the loader came from: its data partition, never a stick's
                *DISK.lock() = o.disk;
            }
            TRIAL.store(o.trial && o.slot.is_some(), Ordering::Relaxed);
            LOADER_TICKS.store(o.loader_ticks.unwrap_or(0), Ordering::Relaxed);
        }
        Err(_) => REFUSED.store(true, Ordering::Relaxed),
    }
}

/// The running slot, if the A/B loader started this kernel.
pub fn slot() -> Option<Slot> {
    Slot::from_index(SLOT.load(Ordering::Relaxed))
}

/// The loader's rollback floor for this start (`ultar.floor=`), if the A/B loader started a slot.
pub fn loader_floor() -> Option<u64> {
    HAS_FLOOR
        .load(Ordering::Relaxed)
        .then(|| LOADER_FLOOR.load(Ordering::Relaxed))
}

/// Whether this start is a counted attempt of a new slot.
pub fn trial() -> bool {
    TRIAL.load(Ordering::Relaxed)
}

/// Whether the loader's options were malformed (no system partition is mounted then).
pub fn refused() -> bool {
    REFUSED.load(Ordering::Relaxed)
}

/// Whether the loader started this kernel as its rescue image (no system partition is mounted).
pub fn rescue() -> bool {
    RESCUE.load(Ordering::Relaxed)
}

/// GPT GUID of the disk the system was started from.
pub fn disk() -> Option<[u8; 16]> {
    *DISK.lock()
}

/// `/proc/ultar/boot_slot`: `a`, `b`, or `-` when not started through the A/B loader.
pub fn proc_text() -> alloc::string::String {
    alloc::format!("{}\n", slot().map_or("-", |s| s.letter()))
}

/// One log line after the clock is calibrated: slot, attempt, time the loader took.
pub fn report() {
    let Some(slot) = slot() else {
        if rescue() {
            crate::kprintln!(
                "[boot] RETTUNGSMODUS: der Lader konnte keinen Systembereich starten (Kern fehlt, ist nicht signiert oder veraendert) - es wird kein System eingehaengt; bitte das Installationsmedium anschliessen"
            );
            crate::kprintln!("[boot] rescue mode: the loader could not start any system slot - no system is mounted; connect the installation medium");
        } else if refused() {
            crate::kprintln!("[boot] loader options refused - no system partition is mounted");
        }
        return;
    };
    let khz = crate::arch::tsc_khz().max(1);
    let micros = LOADER_TICKS.load(Ordering::Relaxed).saturating_mul(1000) / khz;
    crate::kprintln!(
        "[boot] slot {}{}, loader {} us",
        slot.letter(),
        if trial() { " (trial)" } else { "" },
        micros
    );
}

/// Whether a trial start is still unconfirmed after [`probe_secs`]: the watchdog stops being
/// reloaded (`wachhund::kick`). Called from the timer interrupt: no lock, no output.
pub fn probe_expired() -> bool {
    trial() && !CONFIRMED.load(Ordering::Relaxed) && crate::arch::uptime_ms() > probe_secs() * 1000
}

/// The slot table was written (raw node `ULTAR-BOOTCTL`, rawpart.rs): if it now marks the running
/// slot successful, the trial is confirmed and the watchdog for trial starts is disarmed (it goes
/// on catching a kernel that hangs, like in every start).
pub fn table_written() {
    let Some(slot) = slot() else { return };
    if !trial() || CONFIRMED.load(Ordering::Relaxed) {
        return;
    }
    use ultar_slots::layout::{BOOTCTL_PART, TABLE_COPY_OFFSETS};
    use ultar_slots::table::{SlotTable, TABLE_LEN};
    let copy = |o: u64| {
        crate::rawpart::read_part(BOOTCTL_PART, o, TABLE_LEN)
            .and_then(|b| SlotTable::decode(&b).ok())
    };
    let Some(t) = SlotTable::newest([copy(TABLE_COPY_OFFSETS[0]), copy(TABLE_COPY_OFFSETS[1])])
    else {
        return;
    };
    if t.slot(slot).successful {
        CONFIRMED.store(true, Ordering::Relaxed);
        crate::kprintln!(
            "[boot] trial start of slot {} confirmed - trial watchdog disarmed",
            slot.letter()
        );
    }
}

/// `/proc/ultar/boot_trial`: `-` (no trial), `wartet <s>` (unconfirmed, deadline), `bestaetigt`.
pub fn trial_text() -> alloc::string::String {
    if !trial() {
        return alloc::string::String::from("-\n");
    }
    if CONFIRMED.load(Ordering::Relaxed) {
        return alloc::string::String::from("bestaetigt\n");
    }
    alloc::format!("wartet {}\n", probe_secs())
}

/// One log line after the hardware watchdog was looked for: how a trial that is never confirmed ends.
pub fn report_trial() {
    if trial() {
        crate::kprintln!(
            "[boot] trial watchdog armed: unconfirmed after {} s the machine restarts ({})",
            probe_secs(),
            if crate::wachhund::armed() {
                "TCO hardware watchdog"
            } else {
                "no TCO: kernel timer"
            }
        );
    }
}

/// The start cannot go on (root missing, kernel panic). A counted attempt restarts the machine
/// at once, so the loader spends the next attempt or falls back; a regular start keeps the
/// console for repair.
pub fn start_failed(reason: &str) {
    crate::kprintln!("[boot] start failed: {reason}");
    if trial() {
        crate::kprintln!(
            "[boot] trial start of slot {} failed - restarting",
            slot().map_or("-", |s| s.letter())
        );
        // the kernel's own restart (ACPI reset register, then the keyboard controller): the
        // firmware's runtime services are not safe to call from a panic
        crate::power::neustart()
    }
}
