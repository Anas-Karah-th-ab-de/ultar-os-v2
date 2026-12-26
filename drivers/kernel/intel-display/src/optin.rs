//! Whether the driver may write to the display hardware this start.
//!
//! **Default: on, with a safe way back to the firmware picture (GOP).** Before the kernel leaves
//! the firmware it writes [`Word::Trying`] into [`FILE_PATH`] on the start partition; once the
//! system runs with the driver (the pipe still scans out) the kernel writes [`Word::Auto`] back.
//! A start that never got that far (hang, reset by the watchdog, power cut during a mode set)
//! leaves `trying` behind: the next start finds it, writes [`Word::Failed`] and only reads the
//! hardware – the console and the desktop stay on the firmware framebuffer until the person sets
//! the file back to `auto` (console `anzeige treiber=auto`).
//!
//! Words in [`FILE_PATH`] (first word counts, everything else ignored): `auto` or nothing (the
//! default, guarded), `on` (always, without the guard – developers), `off` (never), `trying` and
//! `failed` (written by the kernel). The boot option [`OPTION_WORD`] (`=on`) or [`OPTION_OFF`]
//! (`=off`) wins over the file for one start and is taken out of the load options before the A/B
//! start chain parses them.
//!
//! When the guard cannot be armed (read-only medium, no `\ultar` folder) only device ids in
//! [`ALLOWLIST`] – machines with a recorded bare-metal takeover – are driven.

use alloc::vec::Vec;

/// Device ids whose takeover was recorded on bare metal: driven even when the guard cannot be
/// armed. `0x7d51`: Arc 140T of the Beelink GTi15 Ultra (takeover pipe 0 → TC4 1920x1080,
/// 29./30.11.2026, with the GGTT window around the GOP surface).
pub const ALLOWLIST: &[u16] = &[0x7d51];

/// Boot option that drives the hardware for one start (UEFI load options, words separated by
/// spaces).
pub const OPTION_WORD: &str = "ultar.intel_display=on";

/// Boot option that keeps the firmware picture for one start.
pub const OPTION_OFF: &str = "ultar.intel_display=off";

/// File on the start partition (UEFI path) with the driver's start word.
pub const FILE_PATH: &str = "\\ultar\\intel-display";

/// The same file as the kernel's FAT driver names it (start partition mounted).
pub const FAT_PATH: &str = "ultar/intel-display";

/// Length every word is written with (padded with spaces, ends with a line feed): the kernel's
/// FAT writer overwrites in place and cannot grow a file.
pub const WORD_LEN: usize = 8;

/// The word in [`FILE_PATH`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// Default: drive, guarded.
    Auto,
    /// Always drive, no guard.
    On,
    /// Never drive.
    Off,
    /// A guarded start is running (or did not finish).
    Trying,
    /// A guarded start did not finish: firmware picture until set back to `auto`.
    Failed,
}

impl Word {
    /// The word as written into the file ([`WORD_LEN`] bytes).
    pub fn bytes(self) -> [u8; WORD_LEN] {
        let w: &[u8] = match self {
            Word::Auto => b"auto",
            Word::On => b"on",
            Word::Off => b"off",
            Word::Trying => b"trying",
            Word::Failed => b"failed",
        };
        let mut b = [b' '; WORD_LEN];
        b[..w.len()].copy_from_slice(w);
        b[WORD_LEN - 1] = b'\n';
        b
    }

    /// The word for the setting a person may choose (`auto`, `on`, `off`).
    pub fn choice(s: &str) -> Option<Word> {
        match s {
            "auto" => Some(Word::Auto),
            "on" => Some(Word::On),
            "off" => Some(Word::Off),
            _ => None,
        }
    }

    /// Text for reports.
    pub fn name(self) -> &'static str {
        match self {
            Word::Auto => "auto",
            Word::On => "on",
            Word::Off => "off",
            Word::Trying => "trying",
            Word::Failed => "failed",
        }
    }
}

/// The word of a file's content: its first word; nothing or an unknown word is [`Word::Auto`].
pub fn word(bytes: &[u8]) -> Word {
    let first = bytes
        .split(|b| b.is_ascii_whitespace())
        .find(|w| !w.is_empty())
        .unwrap_or(b"");
    match first {
        b"on" => Word::On,
        b"off" => Word::Off,
        b"trying" => Word::Trying,
        b"failed" => Word::Failed,
        _ => Word::Auto,
    }
}

/// How the driver runs this start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Drive, nothing to confirm (boot option or `on`).
    Drive,
    /// Drive when the guard is armed (or the id is in [`ALLOWLIST`]); confirm once running.
    Guarded,
    /// Only read; why.
    ReadOnly(Why),
}

/// Why the driver only reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// `off` in the file or the boot option.
    Off,
    /// The last guarded start did not finish (found `trying` now).
    LastStartFailed,
    /// An earlier guarded start did not finish (`failed`).
    FailedBefore,
    /// Guarded, but the guard could not be armed and the id is not in [`ALLOWLIST`].
    NoGuard,
}

impl Why {
    /// Text for reports.
    pub fn text(self) -> &'static str {
        match self {
            Why::Off => "switched off",
            Why::LastStartFailed => "the last start with the driver did not finish",
            Why::FailedBefore => "an earlier start with the driver did not finish",
            Why::NoGuard => "the start guard could not be written",
        }
    }
}

/// What the firmware phase does: the mode and the word to write into the file before the kernel
/// takes the machine (`None`: leave the file).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// How the driver runs.
    pub mode: Mode,
    /// Word to write now.
    pub write: Option<Word>,
}

/// The plan from the boot option (`Some(true)` = on, `Some(false)` = off) and the file's word
/// (`None`: no file).
pub fn plan(boot: Option<bool>, file: Option<Word>) -> Plan {
    let (mode, write) = match (boot, file.unwrap_or(Word::Auto)) {
        (Some(true), _) | (None, Word::On) => (Mode::Drive, None),
        (Some(false), _) | (None, Word::Off) => (Mode::ReadOnly(Why::Off), None),
        (None, Word::Trying) => (Mode::ReadOnly(Why::LastStartFailed), Some(Word::Failed)),
        (None, Word::Failed) => (Mode::ReadOnly(Why::FailedBefore), None),
        (None, Word::Auto) => (Mode::Guarded, Some(Word::Trying)),
    };
    Plan { mode, write }
}

/// Whether device `id` is driven in `mode` (`armed`: the guard word was written).
pub fn allowed(id: u16, mode: Mode, armed: bool) -> Result<(), Why> {
    match mode {
        Mode::Drive => Ok(()),
        Mode::Guarded if armed || ALLOWLIST.contains(&id) => Ok(()),
        Mode::Guarded => Err(Why::NoGuard),
        Mode::ReadOnly(w) => Err(w),
    }
}

/// Removes every [`OPTION_WORD`] and [`OPTION_OFF`] from UTF-16 load options (up to the first 0)
/// in place, without allocating (it runs before the kernel heap exists). Returns the length of
/// what is left (the rest of `units` is zeroed, so it stays 0-terminated when shorter) and the
/// last of the two words found (`Some(true)` = on).
pub fn take_option(units: &mut [u16]) -> (usize, Option<bool>) {
    let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
    let space = u16::from(b' ');
    let (mut read, mut write, mut found) = (0, 0, None);
    while read < end {
        let stop = units[read..end]
            .iter()
            .position(|u| *u == space)
            .map_or(end, |n| read + n);
        let word = read..stop;
        read = stop + 1;
        if word.is_empty() {
            continue;
        }
        let is = |w: &str| w.encode_utf16().eq(units[word.clone()].iter().copied());
        if is(OPTION_WORD) {
            found = Some(true);
            continue;
        }
        if is(OPTION_OFF) {
            found = Some(false);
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
    (write, found)
}

/// File on the start partition (UEFI path) that switches functions of the driver for every start: words of
/// [`More::WORDS`], separated by spaces, each switched on, or off with a `-` in front. No file: [`More::SHIPPED`].
pub const MORE_PATH: &str = "\\ultar\\intel-display-mehr";

/// Functions of the driver that are switched one by one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct More(u8);

impl More {
    /// Sound over HDMI and DisplayPort (`audio.rs`).
    pub const SOUND: More = More(1);
    /// The built-in panel: its power around its picture, and its light (`panel.rs`).
    pub const LIGHT: More = More(2);
    /// Power saving while nothing changes (`dmc.rs`).
    pub const SAVING: More = More(8);
    /// Contexts of the graphics unit start with the recommended settings (`ultar_intel_gt::prime`).
    pub const GROUND: More = More(16);

    /// What is on without a word: the functions a machine has proven (the sound: Beelink GTi15 Ultra, 26.12.2026).
    pub const SHIPPED: More = More::SOUND;

    /// Their words.
    pub const WORDS: [(&'static str, More); 4] = [
        ("ton", More::SOUND),
        ("licht", More::LIGHT),
        ("sparen", More::SAVING),
        ("grafik", More::GROUND),
    ];

    /// The functions that are on with a file; words nobody knows count for nothing.
    pub fn read(bytes: &[u8]) -> More {
        let words = bytes.split(|b| b.is_ascii_whitespace());
        let words = words.filter_map(|w| core::str::from_utf8(w).ok());
        words.fold(More::SHIPPED, |all, w| all.with(w).unwrap_or(all))
    }

    /// With `word` switched on, with `-word` off (`+word` is `word`); `None`: no such word.
    fn with(self, word: &str) -> Option<More> {
        let off = word.strip_prefix('-');
        let name = off.unwrap_or(word.strip_prefix('+').unwrap_or(word));
        let (_, what) = More::WORDS.iter().find(|k| k.0 == name)?;
        Some(match off {
            Some(_) => More(self.0 & !what.0),
            None => More(self.0 | what.0),
        })
    }

    /// Whether all of `what` is on.
    pub fn has(self, what: More) -> bool {
        self.0 & what.0 == what.0
    }

    /// After `+word` or `-word`; `None`: no such word, or no sign.
    pub fn after(self, change: &str) -> Option<More> {
        change.starts_with(['+', '-']).then(|| self.with(change))?
    }

    /// As one number, for a kernel's atomic variable, and back.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// See [`More::bits`]; unknown bits are dropped.
    pub fn from_bits(bits: u8) -> More {
        More(More::WORDS.iter().fold(0, |all, w| all | bits & w.1 .0))
    }
}

/// GGTT addresses of kept buffers that no plane shows (or will show): these may be released.
/// A buffer the console still draws into is passed in `shown` too.
pub fn releasable(kept: &[u32], shown: &[u32]) -> Vec<u32> {
    kept.iter()
        .copied()
        .filter(|g| !shown.contains(g))
        .collect()
}

#[cfg(test)]
#[path = "optin_tests.rs"]
mod tests;
