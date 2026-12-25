//! Start guard of the Intel display driver: on by default, back to the firmware picture after a
//! start that did not finish (rules and words: `ultar_intel_display::optin`).
//!
//! Firmware phase ([`firmware_phase`]): reads `\ultar\intel-display`, decides the mode and, for a
//! guarded start, writes `trying` through the firmware's file protocol (the kernel's own disk
//! drivers do not run yet). After the start partition is mounted ([`confirm_start`]): `auto` when
//! the driver runs and its pipe still scans out (or when it refused the takeover by itself),
//! `failed` when the pipe stands still. A resolution switch is guarded the same way
//! ([`around_switch`]): a hang inside a mode set brings the next start back to the firmware picture.

use super::DEVICE;
use crate::efi::{Handle, SystemTable};
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use ultar_intel_display::optin::{self, Mode, More, Why, Word};

/// Boot option: 0 none, 1 on, 2 off.
static BOOT: AtomicU8 = AtomicU8::new(0);
/// The mode ([`encode`]); `Guarded` until the firmware phase ran (a kernel started without it,
/// e.g. by a test harness, has no armed guard: only `ALLOWLIST` ids are driven then).
static MODE: AtomicU8 = AtomicU8::new(1);
/// The guard word `trying` is on the start partition.
static ARMED: AtomicBool = AtomicBool::new(false);
/// The word found in the file at start (0 = no file), for the report.
static FOUND: AtomicU8 = AtomicU8::new(0);
/// Functions no machine has proven yet that are switched on ([`More`]).
static MORE: AtomicU8 = AtomicU8::new(0);

fn encode(m: Mode) -> u8 {
    match m {
        Mode::Drive => 0,
        Mode::Guarded => 1,
        Mode::ReadOnly(Why::Off) => 2,
        Mode::ReadOnly(Why::LastStartFailed) => 3,
        Mode::ReadOnly(Why::FailedBefore) => 4,
        Mode::ReadOnly(Why::NoGuard) => 5,
    }
}

fn decode(v: u8) -> Mode {
    match v {
        0 => Mode::Drive,
        2 => Mode::ReadOnly(Why::Off),
        3 => Mode::ReadOnly(Why::LastStartFailed),
        4 => Mode::ReadOnly(Why::FailedBefore),
        5 => Mode::ReadOnly(Why::NoGuard),
        _ => Mode::Guarded,
    }
}

const WORDS: [Word; 5] = [Word::Auto, Word::On, Word::Off, Word::Trying, Word::Failed];

/// The mode of this start.
pub fn mode() -> Mode {
    decode(MODE.load(Ordering::Relaxed))
}

/// Notes the boot option (`Some(true)` = on).
pub fn boot_option(on: Option<bool>) {
    let v = match on {
        None => return,
        Some(true) => 1,
        Some(false) => 2,
    };
    BOOT.store(v, Ordering::Relaxed);
}

/// The functions beyond the proven ones that are on.
pub fn more() -> More {
    More::from_bits(MORE.load(Ordering::Relaxed))
}

/// `+ton`, `-ton` and the like: switches one of them until the next start (the file
/// `\ultar\intel-display-mehr` holds for every start).
fn change(word: &str) -> Result<(), String> {
    let next = more().after(word).ok_or_else(|| format!("{word}: no such function"))?;
    MORE.store(next.bits(), Ordering::Relaxed);
    if word == "-ton" {
        super::ton::switched_off();
    }
    Ok(())
}

/// Decides the mode and arms the guard.
///
/// # Safety
/// Only in the firmware phase, with `image`/`st` as the firmware passed them.
// SAFETY: (caller) firmware phase only; the reads and writes go through the firmware's file protocol.
pub unsafe fn firmware_phase(image: Handle, st: *mut SystemTable) {
    let mut buf = [0u8; 16];
    // SAFETY: firmware phase (caller), buffer valid for the call.
    let file = unsafe { crate::efi::datei_lesen(image, st, optin::FILE_PATH, &mut buf) }
        .map(|n| optin::word(&buf[..n]));
    if let Some(w) = file {
        let i = WORDS.iter().position(|x| *x == w).unwrap_or(0);
        FOUND.store(i as u8 + 1, Ordering::Relaxed);
    }
    let mut words = [0u8; 64];
    // SAFETY: as above.
    if let Some(n) = unsafe { crate::efi::datei_lesen(image, st, optin::MORE_PATH, &mut words) } {
        MORE.store(More::read(&words[..n.min(words.len())]).bits(), Ordering::Relaxed);
    }
    let boot = match BOOT.load(Ordering::Relaxed) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    };
    let plan = optin::plan(boot, file);
    let written = plan.write.is_some_and(|w| {
        // SAFETY: firmware phase (caller), the word lives for the call.
        unsafe { crate::efi::datei_schreiben(image, st, optin::FILE_PATH, &w.bytes()) }
    });
    ARMED.store(plan.mode == Mode::Guarded && written, Ordering::Relaxed);
    MODE.store(encode(plan.mode), Ordering::Relaxed);
}

/// Whether device `id` may be driven this start.
pub fn allowed(id: u16) -> Result<(), Why> {
    optin::allowed(id, mode(), ARMED.load(Ordering::Relaxed))
}

/// Writes `w` into the file on the mounted start partition.
fn write(w: Word) -> bool {
    crate::fs::fat_overwrite(optin::FAT_PATH, &w.bytes()).is_some()
}

/// The start went through with the driver: `auto` again (or `failed` when the pipe the driver
/// took over stands still). Call once the start partition is mounted.
pub fn confirm_start() {
    if mode() != Mode::Guarded || !ARMED.load(Ordering::Relaxed) {
        return;
    }
    let alive = match DEVICE.lock().as_mut() {
        None => true, // refused the takeover by itself: the firmware picture runs, try again next start
        Some(dev) => match dev.pipes.iter().position(|r| r.active) {
            None => true,
            Some(p) => dev.wait_vblank(p as u8, 100_000).is_ok(),
        },
    };
    let w = if alive { Word::Auto } else { Word::Failed };
    let ok = write(w);
    crate::kprintln!(
        "[intel-display] start guard: {}{}",
        w.name(),
        if ok { "" } else { " (could not be written)" }
    );
}

/// Runs a mode set `f` guarded: `trying` before, `auto` after (also after a failure: the
/// rollback ran, the machine did not hang).
pub fn around_switch<T>(f: impl FnOnce() -> T) -> T {
    let guarded = mode() == Mode::Guarded && write(Word::Trying);
    let r = f();
    if guarded {
        write(Word::Auto);
    }
    r
}

/// The setting a person chooses (`auto`, `on`, `off`): written for the next start. `+word`, `-word`: [`change`].
pub fn choose(s: &str) -> Result<(), String> {
    if s.starts_with(['+', '-']) {
        return change(s);
    }
    let w = Word::choice(s).ok_or_else(|| format!("{s}: auto, on or off"))?;
    if write(w) {
        Ok(())
    } else {
        Err(String::from(
            "the start partition has no ultar/intel-display (it is created at the next start)",
        ))
    }
}

/// The word in the file now (`none` without a file): `/sys/bus/pci/drivers/intel-display/ultar_start`.
pub fn word_now() -> &'static str {
    crate::fs::fat_read_any(optin::FAT_PATH).map_or("none", |b| optin::word(&b).name())
}

/// One line for `/proc/ultar/anzeige`: mode, file word at start, guard.
pub fn text() -> String {
    let m = match mode() {
        Mode::Drive => String::from("on"),
        Mode::Guarded => String::from("auto"),
        Mode::ReadOnly(w) => format!("firmware picture ({})", w.text()),
    };
    let found = match FOUND.load(Ordering::Relaxed) {
        0 => "none",
        i => WORDS[(i - 1) as usize].name(),
    };
    let armed = if ARMED.load(Ordering::Relaxed) {
        "armed"
    } else {
        "not armed"
    };
    let on = |w: &&(&str, More)| more().has(w.1);
    let named: alloc::vec::Vec<&str> = More::WORDS.iter().filter(on).map(|w| w.0).collect();
    let more = if named.is_empty() { String::new() } else { format!(", also {}", named.join(" ")) };
    format!("{m}, file at start: {found}, guard {armed}{more}")
}
