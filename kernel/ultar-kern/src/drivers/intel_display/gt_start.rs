//! The GT outside the self-test: it starts when a program first opens the render node
//! (`/dev/dri/renderD128`, the compositor at the latest), not during boot – so a start costs the
//! boot nothing, and a machine without a program for the GPU never loads the GuC.
//!
//! Guarded like the display (`guard.rs`): the file `\ultar\intel-gt` on the start partition holds
//! `auto` (default), `on`, `off`, `trying` or `failed`. Before the GuC is loaded the word becomes
//! `trying`, after the start went through `auto` again; a start that hangs the machine leaves
//! `trying`, and the next start turns it into `failed` and leaves the GT alone (the CPU paths of
//! the compositor take over). A person chooses again with `anzeige gpu=auto|on|off` or
//! `/sys/bus/pci/drivers/intel-display/ultar_gpu`.
//!
//! The GT starts only where the display driver drives the device: the GT shares its BAR, GGTT
//! window and opt-in.

use super::DEVICE;
use crate::efi::{Handle, SystemTable};
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU8, Ordering};
use spin::Mutex;
use ultar_intel_display::optin::{self, Word};

/// The file on the start partition (UEFI path) and as the kernel's FAT driver names it.
const FILE_PATH: &str = "\\ultar\\intel-gt";
const FAT_PATH: &str = "ultar/intel-gt";

const WORDS: [Word; 5] = [Word::Auto, Word::On, Word::Off, Word::Trying, Word::Failed];

/// Word found at start (index into [`WORDS`] + 1; 0: no file).
static FOUND: AtomicU8 = AtomicU8::new(0);

/// How far the GT got this start.
#[derive(Clone, PartialEq)]
enum State {
    /// Nobody asked for it yet.
    Waiting,
    /// In operation, render node published.
    Running(String),
    /// Not started: the reason.
    Refused(String),
}

static STATE: Mutex<State> = Mutex::new(State::Waiting);

/// Firmware phase: reads the word, creates the file with `auto` when it is missing, and turns a
/// `trying` left by a start that hung into `failed`.
///
/// # Safety
/// Only in the firmware phase, with `image`/`st` as the firmware passed them.
// SAFETY: (caller) firmware phase only; the reads and writes go through the firmware's file protocol.
pub unsafe fn firmware_phase(image: Handle, st: *mut SystemTable) {
    let mut buf = [0u8; 16];
    // SAFETY: firmware phase (caller), buffer valid for the call.
    let found = unsafe { crate::efi::datei_lesen(image, st, FILE_PATH, &mut buf) }
        .map(|n| optin::word(&buf[..n]));
    let write = match found {
        None => Some(Word::Auto),
        Some(Word::Trying) => Some(Word::Failed),
        Some(_) => None,
    };
    if let Some(w) = write {
        // SAFETY: firmware phase (caller), the word lives for the call.
        unsafe { crate::efi::datei_schreiben(image, st, FILE_PATH, &w.bytes()) };
    }
    let now = if found == Some(Word::Trying) {
        Some(Word::Failed)
    } else {
        found
    };
    if let Some(w) = now {
        let i = WORDS.iter().position(|x| *x == w).unwrap_or(0);
        FOUND.store(i as u8 + 1, Ordering::Relaxed);
    }
}

fn found() -> Option<Word> {
    match FOUND.load(Ordering::Relaxed) {
        0 => None,
        i => Some(WORDS[(i - 1) as usize]),
    }
}

/// Why the GT may not start this time, if it may not.
fn refusal() -> Option<String> {
    match found() {
        Some(Word::Off) => return Some("switched off (ultar/intel-gt)".into()),
        Some(Word::Failed) => {
            return Some("an earlier start did not finish (ultar/intel-gt: failed)".into())
        }
        _ => {}
    }
    let g = DEVICE.lock();
    let Some(dev) = g.as_ref() else {
        return Some("the display driver does not drive the device".into());
    };
    if !dev.pipes.iter().any(|p| p.active) {
        return Some("no pipe taken over".into());
    }
    drop(g);
    if super::gt::text().is_none() {
        return Some("GT not identified".into());
    }
    None
}

/// Whether the render node may be offered (the GT runs or may start on the first open).
pub fn offered() -> bool {
    match &*STATE.lock() {
        State::Running(_) => true,
        State::Refused(_) => false,
        State::Waiting => refusal().is_none(),
    }
}

/// Brings the GT into operation and publishes the render node, once. Returns whether it runs.
pub fn ensure() -> bool {
    let mut st = STATE.lock();
    match &*st {
        State::Running(_) => return true,
        State::Refused(_) => return false,
        State::Waiting => {}
    }
    if let Some(why) = refusal() {
        crate::kprintln!("[intel-gt] not started: {why}");
        *st = State::Refused(why);
        return false;
    }
    let guarded = crate::fs::fat_overwrite(FAT_PATH, &Word::Trying.bytes()).is_some();
    let t0 = crate::arch::uptime_ns();
    let r = start();
    if guarded {
        crate::fs::fat_overwrite(FAT_PATH, &Word::Auto.bytes());
    }
    let ms = (crate::arch::uptime_ns() - t0) / 1_000_000;
    *st = match r {
        Ok(t) => {
            crate::kprintln!("[intel-gt] in operation after {ms} ms: {t}");
            State::Running(t)
        }
        Err(e) => {
            crate::kprintln!("[intel-gt] start failed: {e}");
            State::Refused(e)
        }
    };
    matches!(&*st, State::Running(_))
}

/// The driver leaves the device: the GT stops, the render node goes; a driver that binds again starts it with the next
/// program. `true`: the hardware confirmed that the GT is reset.
pub(super) fn leave() -> bool {
    let mut st = STATE.lock();
    let mut g = DEVICE.lock();
    let halted = g.as_mut().is_none_or(super::gt_run::stop);
    crate::svcdev::dri::withdraw();
    *st = State::Waiting;
    halted
}

fn start() -> Result<String, String> {
    let mut g = DEVICE.lock();
    let dev = g.as_mut().ok_or("no device")?;
    let facts = super::gt::facts().ok_or("GT not identified")?;
    let t = super::gt_run::start(dev)?;
    match super::gt_uapi::publish(dev, &facts) {
        Ok(p) => Ok(format!("{t}; {p}")),
        Err(e) => {
            super::gt_run::stop(dev);
            Err(format!("render node: {e}"))
        }
    }
}

/// The setting a person chooses (`auto`, `on`, `off`), from the next start.
pub fn choose(s: &str) -> Result<(), String> {
    let w = Word::choice(s).ok_or_else(|| format!("{s}: auto, on or off"))?;
    crate::fs::fat_overwrite(FAT_PATH, &w.bytes())
        .map(|_| ())
        .ok_or_else(|| String::from("the start partition has no ultar/intel-gt"))
}

/// The word in the file now (`none` without a file).
pub fn word_now() -> &'static str {
    crate::fs::fat_read_any(FAT_PATH).map_or("none", |b| optin::word(&b).name())
}

/// One line for `/proc/ultar/anzeige`.
pub fn text() -> String {
    let at_start = found().map_or("none", |w| w.name());
    let now = match &*STATE.lock() {
        State::Waiting if refusal().is_none() => {
            String::from("ready, starts with the first program")
        }
        State::Waiting => format!("off: {}", refusal().unwrap_or_default()),
        State::Running(t) => format!("running: {t}"),
        State::Refused(e) => format!("not running: {e}"),
    };
    format!("{now} (file at start: {at_start})")
}
