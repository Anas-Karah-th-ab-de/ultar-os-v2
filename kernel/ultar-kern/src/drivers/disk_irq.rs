//! Switch and start guard for the interrupts of the disk drivers (NVMe, AHCI).
//!
//! Both drivers wait for a completion with the controller's interrupt (`irqwait`). A machine on
//! which that goes wrong must still start, so each driver has a word in the file
//! `\ultar\disk-irq` on the start partition (`nvme=<word>` and `ahci=<word>`):
//!
//! * `auto` (default, also without a file): interrupts, guarded. The firmware phase writes
//!   `trying`; once the disks were found and the file systems are mounted
//!   ([`confirm_start`]) the kernel writes `auto` back. A start that never got there leaves
//!   `trying` behind: the next start writes `failed` and polls.
//! * `on`: interrupts without the guard. `off`: completions are polled.
//! * `trying`/`failed`: written by the kernel; `failed` polls until a person sets `auto` again
//!   (console: `platten irq nvme=auto`).
//!
//! The boot options `ultar.nvme_irq=on|off` and `ultar.ahci_irq=on|off` win for one start. When
//! the file cannot be written (no `\ultar` folder, read-only medium) there is no guard and the
//! interrupts are used: every wait still has its time limit and looks into the queue itself.

use crate::efi::{Handle, SystemTable};
use crate::irqwait::Stats;
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// A disk driver with a switch.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Disk {
    Nvme = 0,
    Ahci = 1,
}

const DISKS: [Disk; 2] = [Disk::Nvme, Disk::Ahci];

impl Disk {
    /// The driver's key in the file and in the boot option.
    fn key(self) -> &'static str {
        match self {
            Disk::Nvme => "nvme",
            Disk::Ahci => "ahci",
        }
    }

    fn stats(self) -> Stats {
        match self {
            Disk::Nvme => super::nvme::irq_stats(),
            Disk::Ahci => super::gen_ahci::irq_stats(),
        }
    }
}

/// A driver's word in the file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Word {
    Auto,
    On,
    Off,
    Trying,
    Failed,
}

const WORDS: [Word; 5] = [Word::Auto, Word::On, Word::Off, Word::Trying, Word::Failed];

impl Word {
    fn name(self) -> &'static str {
        match self {
            Word::Auto => "auto",
            Word::On => "on",
            Word::Off => "off",
            Word::Trying => "trying",
            Word::Failed => "failed",
        }
    }
}

/// How a driver runs this start.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Interrupts, with the start guard when the file could be written.
    Guarded = 0,
    /// Interrupts by choice, no guard.
    On = 1,
    /// Polled by choice.
    Off = 2,
    /// Polled: the last start with interrupts did not finish.
    LastStartFailed = 3,
    /// Polled: an earlier start with interrupts did not finish.
    FailedBefore = 4,
}

const MODES: [Mode; 5] = [
    Mode::Guarded,
    Mode::On,
    Mode::Off,
    Mode::LastStartFailed,
    Mode::FailedBefore,
];

/// File on the start partition (UEFI path) and the same file for the kernel's FAT driver.
const FILE_PATH: &str = "\\ultar\\disk-irq";
const FAT_PATH: &str = "ultar/disk-irq";
/// Every line is written with this length (`key=word`, spaces, line feed): the kernel's FAT
/// writer overwrites in place and cannot grow a file.
const LINE_LEN: usize = 12;
const FILE_LEN: usize = LINE_LEN * DISKS.len();

/// Boot option per driver: 0 none, 1 on, 2 off.
static BOOT: [AtomicU8; 2] = [const { AtomicU8::new(0) }; 2];
/// Mode per driver (index into [`MODES`]); guarded until the firmware phase ran.
static MODE: [AtomicU8; 2] = [const { AtomicU8::new(0) }; 2];
/// The word per driver the file holds since the firmware phase (index into [`WORDS`]).
static WORD: [AtomicU8; 2] = [const { AtomicU8::new(0) }; 2];
/// `trying` is on the start partition for the guarded drivers.
static ARMED: AtomicBool = AtomicBool::new(false);

fn mode(d: Disk) -> Mode {
    MODES[MODE[d as usize].load(Ordering::Relaxed) as usize % MODES.len()]
}

/// The words of a file's content: per driver the first `key=word`; missing or unknown is `auto`.
fn parse(bytes: &[u8]) -> [Word; 2] {
    DISKS.map(|d| {
        bytes
            .split(|b| b.is_ascii_whitespace())
            .find_map(|token| token.strip_prefix(d.key().as_bytes())?.strip_prefix(b"="))
            .and_then(|word| WORDS.into_iter().find(|w| w.name().as_bytes() == word))
            .unwrap_or(Word::Auto)
    })
}

/// The file's content for `words`.
fn render(words: [Word; 2]) -> [u8; FILE_LEN] {
    let mut out = [b' '; FILE_LEN];
    for (d, line) in DISKS.into_iter().zip(out.chunks_mut(LINE_LEN)) {
        let parts = [d.key(), "=", words[d as usize].name()];
        for (to, from) in line.iter_mut().zip(parts.iter().flat_map(|p| p.bytes())) {
            *to = from;
        }
        line[LINE_LEN - 1] = b'\n';
    }
    out
}

/// The mode of a start and the word the file gets, from the boot option and the word found.
fn plan(boot: Option<bool>, found: Word) -> (Mode, Word) {
    match (boot, found) {
        (Some(true), w) => (Mode::On, w),
        (Some(false), w) => (Mode::Off, w),
        (None, Word::On) => (Mode::On, Word::On),
        (None, Word::Off) => (Mode::Off, Word::Off),
        (None, Word::Trying) => (Mode::LastStartFailed, Word::Failed),
        (None, Word::Failed) => (Mode::FailedBefore, Word::Failed),
        (None, Word::Auto) => (Mode::Guarded, Word::Trying),
    }
}

/// The driver and setting a load option word names (`ultar.nvme_irq=off`).
fn option_of(word: &[u16]) -> Option<(Disk, bool)> {
    DISKS.into_iter().find_map(|d| {
        [("=on", true), ("=off", false)]
            .into_iter()
            .find_map(|(tail, on)| {
                let text = ["ultar.", d.key(), "_irq", tail];
                text.iter()
                    .flat_map(|s| s.encode_utf16())
                    .eq(word.iter().copied())
                    .then_some((d, on))
            })
    })
}

/// Takes `ultar.nvme_irq=on|off` and `ultar.ahci_irq=on|off` out of the first `n` UEFI load
/// option units (the A/B start chain refuses unknown `ultar.` words) and returns the remaining
/// length.
pub fn take_boot_option(options: &mut [u16], n: usize) -> usize {
    // runs before the heap exists: in place, no allocation
    let n = n.min(options.len());
    let units = &mut options[..n];
    let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
    let space = u16::from(b' ');
    let (mut read, mut write) = (0, 0);
    while read < end {
        let stop = units[read..end]
            .iter()
            .position(|u| *u == space)
            .map_or(end, |k| read + k);
        let word = read..stop;
        read = stop + 1;
        if word.is_empty() {
            continue;
        }
        if let Some((d, on)) = option_of(&units[word.clone()]) {
            BOOT[d as usize].store(if on { 1 } else { 2 }, Ordering::Relaxed);
            continue;
        }
        if write > 0 {
            units[write] = space;
            write += 1;
        }
        // write <= word.start: copying forward never overwrites unread units
        units.copy_within(word.clone(), write);
        write += word.len();
    }
    units[write..].fill(0);
    write
}

/// Reads the file, decides each driver's mode and arms the guard.
///
/// # Safety
/// Only in the firmware phase, with `image`/`st` as the firmware passed them.
// SAFETY: (caller) firmware phase only; the reads and writes go through the firmware's file protocol.
pub unsafe fn firmware_phase(image: Handle, st: *mut SystemTable) {
    let mut buf = [0u8; 96];
    // SAFETY: firmware phase (caller), buffer valid for the call.
    let read = unsafe { crate::efi::datei_lesen(image, st, FILE_PATH, &mut buf) };
    let found = read.map(|n| parse(&buf[..n]));
    let mut words = found.unwrap_or([Word::Auto; 2]);
    let mut guarded = false;
    for d in DISKS {
        let i = d as usize;
        let boot = match BOOT[i].load(Ordering::Relaxed) {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        };
        let (mode, word) = plan(boot, words[i]);
        words[i] = word;
        guarded |= mode == Mode::Guarded;
        MODE[i].store(mode as u8, Ordering::Relaxed);
    }
    // also a file of another length is written anew: the kernel can only overwrite it in place
    let stale = found != Some(words) || read != Some(FILE_LEN);
    // SAFETY: firmware phase (caller), the content lives for the call.
    let written =
        stale && unsafe { crate::efi::datei_schreiben(image, st, FILE_PATH, &render(words)) };
    let on_disk = if written {
        words
    } else {
        found.unwrap_or([Word::Auto; 2])
    };
    for d in DISKS {
        let i = WORDS
            .iter()
            .position(|w| *w == on_disk[d as usize])
            .unwrap_or(0);
        WORD[d as usize].store(i as u8, Ordering::Relaxed);
    }
    ARMED.store(guarded && written, Ordering::Relaxed);
}

/// Whether driver `d` may use its interrupt this start; `Err` says why completions are polled.
pub fn allowed(d: Disk) -> Result<(), &'static str> {
    match mode(d) {
        Mode::Guarded | Mode::On => Ok(()),
        Mode::Off => Err("switched off"),
        Mode::LastStartFailed => Err("the last start with it did not finish"),
        Mode::FailedBefore => Err("an earlier start with it did not finish"),
    }
}

/// The words the file holds now, as the firmware phase left them.
fn words_now() -> [Word; 2] {
    DISKS.map(|d| WORDS[WORD[d as usize].load(Ordering::Relaxed) as usize % WORDS.len()])
}

/// The start went through with the disks found and the file systems mounted: the guarded
/// drivers get `auto` back. Call once the start partition is mounted.
pub fn confirm_start() {
    if ARMED.swap(false, Ordering::Relaxed) {
        let mut words = words_now();
        for d in DISKS.into_iter().filter(|d| mode(*d) == Mode::Guarded) {
            words[d as usize] = Word::Auto;
        }
        if crate::fs::fat_overwrite(FAT_PATH, &render(words)).is_some() {
            crate::kprintln!("[disk-irq] start guard: start confirmed");
        } else {
            // the guard word stays: the next start polls until a person sets `auto` again
            crate::kprintln!(
                "[disk-irq] start guard: {FAT_PATH} could not be written, the next start polls"
            );
        }
    }
    crate::kprint!("{}", report());
}

/// One line per driver: mode, interrupts taken, completions found without one, whether waits halt.
pub fn report() -> String {
    let mut out = String::new();
    for d in DISKS {
        let how = match (mode(d), allowed(d)) {
            (Mode::On, _) => "on",
            (_, Ok(())) => "auto",
            (_, Err(why)) => why,
        };
        let s = d.stats();
        let waits = if s.halting {
            "waits halt"
        } else {
            "waits poll"
        };
        out += &format!(
            "[disk-irq] {}: {how}; {} interrupt(s), {} completion(s) without one, {waits}\n",
            d.key(),
            s.count,
            s.missed
        );
    }
    out
}

/// Sets `key=word` (`nvme=off`, `ahci=auto`, ...) for the next start.
fn choose(setting: &str) -> Result<(), &'static str> {
    let (key, word) = setting
        .split_once('=')
        .ok_or("nvme=auto|on|off or ahci=auto|on|off")?;
    let d = DISKS
        .into_iter()
        .find(|d| d.key() == key)
        .ok_or("drivers: nvme, ahci")?;
    let word = [Word::Auto, Word::On, Word::Off]
        .into_iter()
        .find(|w| w.name() == word)
        .ok_or("words: auto, on, off")?;
    let mut words = parse(
        &crate::fs::fat_read_any(FAT_PATH)
            .ok_or("the start partition has no ultar/disk-irq (it is created at the next start)")?,
    );
    words[d as usize] = word;
    crate::fs::fat_overwrite(FAT_PATH, &render(words))
        .map(drop)
        .ok_or("ultar/disk-irq could not be written")
}

/// Console: `platten irq` reports, `platten irq nvme=off` chooses for the next start.
pub fn command(setting: Option<&str>) {
    match setting.map(choose) {
        None => crate::kprint!("{}", report()),
        Some(Ok(())) => crate::kprintln!(
            "[disk-irq] from the next start: {}",
            setting.unwrap_or_default()
        ),
        Some(Err(e)) => crate::kprintln!("[disk-irq] {e}"),
    }
}
