//! Guard of the NPU driver: on by default, off after a bring-up that did not return (rules and
//! words: `ultar_intel_npu::optin`).
//!
//! Firmware phase ([`firmware_phase`]): reads `\ultar\intel-npu` and the boot option, decides the
//! mode and creates the file with `auto` when it is missing (the kernel's FAT writer can only
//! overwrite). Every bring-up of the NPU runs inside [`around`]: `trying` before, `auto` after.

use crate::efi::{Handle, SystemTable};
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use ultar_intel_npu::optin::{self, Mode, Why, Word};

/// Boot option: 0 none, 1 on, 2 off.
static BOOT: AtomicU8 = AtomicU8::new(0);
/// The mode ([`encode`]); `Guarded` with no file until the firmware phase ran.
static MODE: AtomicU8 = AtomicU8::new(1);
/// The file exists with a writable word.
static FILE_OK: AtomicBool = AtomicBool::new(false);

fn encode(m: Mode) -> u8 {
    match m {
        Mode::Drive => 0,
        Mode::Guarded => 1,
        Mode::ReadOnly(Why::Off) => 2,
        Mode::ReadOnly(Why::LastUseFailed) => 3,
        Mode::ReadOnly(Why::FailedBefore) => 4,
        Mode::ReadOnly(Why::NoGuard) => 5,
    }
}

fn decode(v: u8) -> Mode {
    match v {
        0 => Mode::Drive,
        2 => Mode::ReadOnly(Why::Off),
        3 => Mode::ReadOnly(Why::LastUseFailed),
        4 => Mode::ReadOnly(Why::FailedBefore),
        5 => Mode::ReadOnly(Why::NoGuard),
        _ => Mode::Guarded,
    }
}

/// The mode of this start.
pub fn mode() -> Mode {
    decode(MODE.load(Ordering::Relaxed))
}

/// Takes `ultar.intel_npu=on|off` out of the first `n` UEFI load option units (the A/B start
/// chain refuses unknown `ultar.` words) and returns the remaining length.
pub fn take_boot_option(options: &mut [u16], n: usize) -> usize {
    // runs before the heap exists: in place, no allocation
    let n = n.min(options.len());
    let (len, on) = optin::take_option(&mut options[..n]);
    if let Some(on) = on {
        BOOT.store(if on { 1 } else { 2 }, Ordering::Relaxed);
    }
    len
}

/// Reads the file, decides the mode, writes what the plan says.
///
/// # Safety
/// Only in the firmware phase, with `image`/`st` as the firmware passed them.
// SAFETY: (caller) firmware phase only; the reads and writes go through the firmware's file protocol.
pub unsafe fn firmware_phase(image: Handle, st: *mut SystemTable) {
    let mut buf = [0u8; 16];
    // SAFETY: firmware phase (caller), buffer valid for the call.
    let file = unsafe { crate::efi::datei_lesen(image, st, optin::FILE_PATH, &mut buf) }
        .map(|n| optin::word(&buf[..n]));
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
    FILE_OK.store(written || file.is_some(), Ordering::Relaxed);
    MODE.store(encode(plan.mode), Ordering::Relaxed);
}

/// Whether device `id` may be driven this start.
pub fn allowed(id: u16) -> Result<(), Why> {
    optin::allowed(id, mode(), FILE_OK.load(Ordering::Relaxed))
}

fn write(w: Word) -> bool {
    crate::fs::fat_overwrite(optin::FAT_PATH, &w.bytes()).is_some()
}

/// Runs a bring-up of the NPU inside the guard (`trying` before, `auto` after) when guarded.
pub fn around<T>(f: impl FnOnce() -> T) -> T {
    let guarded = mode() == Mode::Guarded && FILE_OK.load(Ordering::Relaxed) && write(Word::Trying);
    let r = f();
    if guarded {
        write(Word::Auto);
    }
    r
}

/// Text for reports: the mode and, when read-only, why.
pub fn text() -> &'static str {
    match mode() {
        Mode::Drive => "on",
        Mode::Guarded => "auto",
        Mode::ReadOnly(w) => w.text(),
    }
}

/// Sets the word a person chose (`auto`, `on`, `off`) for the next start.
#[allow(dead_code)] // no setting offers it yet; kept, see docs/referenz/WARNUNGEN.md
pub fn choose(word: &str) -> Result<(), &'static str> {
    let w = Word::choice(word).ok_or("words: auto, on, off")?;
    if write(w) {
        Ok(())
    } else {
        Err("the file \\ultar\\intel-npu on the start partition could not be written")
    }
}
