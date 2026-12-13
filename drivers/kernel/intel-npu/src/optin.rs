//! Whether the driver may run the NPU, and the guard around its bring-up.
//!
//! **Default: on, guarded.** The NPU is started only when it is first used (the local helper or
//! the self test), long after the system started. Around that bring-up the kernel writes
//! [`Word::Trying`] into [`FILE_PATH`] on the start partition and [`Word::Auto`] afterwards. A
//! bring-up that never returned (hang, watchdog reset, power cut) leaves `trying` behind: the next
//! start finds it, writes [`Word::Failed`] and only reads the NPU until the person sets the file
//! back to `auto`. A bring-up that failed cleanly (error, NPU powered down again) only keeps the
//! NPU off for that start.
//!
//! Words in [`FILE_PATH`] (first word counts): `auto` or nothing (default, guarded), `on` (no
//! guard, developers), `off` (never), `trying`/`failed` (written by the kernel). The boot option
//! `ultar.intel_npu=on` or `=off` wins for one start and is taken out of the load options before
//! the A/B start chain parses them. When the file is missing the firmware phase creates it with
//! `auto` (the kernel's FAT writer can only overwrite existing files). Without a writable file only
//! ids in [`ALLOWLIST`] are driven.

/// Device ids with a recorded run of firmware and jobs on that machine: driven even when the
/// guard cannot be written. `0x7d1d`: NPU 3720 of the Beelink GTi15 Ultra (stage N2, 30.11.2026).
pub const ALLOWLIST: &[u16] = &[0x7d1d];
/// Boot option that drives the NPU for one start.
pub const OPTION_WORD: &str = "ultar.intel_npu=on";
/// Boot option that keeps the NPU off for one start.
pub const OPTION_OFF: &str = "ultar.intel_npu=off";
/// File on the start partition (UEFI path).
pub const FILE_PATH: &str = "\\ultar\\intel-npu";
/// The same file as the kernel's FAT driver names it (start partition mounted).
pub const FAT_PATH: &str = "ultar/intel-npu";
/// Length every word is written with (spaces, then a line feed): the kernel's FAT writer
/// overwrites in place and cannot grow a file.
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
    /// A bring-up is running (or did not return).
    Trying,
    /// A bring-up did not return: off until set back to `auto`.
    Failed,
}

impl Word {
    /// The word as written into the file ([`WORD_LEN`] bytes).
    pub fn bytes(self) -> [u8; WORD_LEN] {
        let w = self.name().as_bytes();
        let mut b = [b' '; WORD_LEN];
        b[..w.len()].copy_from_slice(w);
        b[WORD_LEN - 1] = b'\n';
        b
    }

    /// Text for reports and the file.
    pub fn name(self) -> &'static str {
        match self {
            Word::Auto => "auto",
            Word::On => "on",
            Word::Off => "off",
            Word::Trying => "trying",
            Word::Failed => "failed",
        }
    }

    /// The word a person may choose (`auto`, `on`, `off`).
    pub fn choice(s: &str) -> Option<Word> {
        [Word::Auto, Word::On, Word::Off]
            .into_iter()
            .find(|w| w.name() == s)
    }
}

/// The word of a file's content: its first word; nothing or an unknown word is [`Word::Auto`].
pub fn word(bytes: &[u8]) -> Word {
    let first = bytes
        .split(|b| b.is_ascii_whitespace())
        .find(|w| !w.is_empty())
        .unwrap_or(b"");
    [Word::On, Word::Off, Word::Trying, Word::Failed]
        .into_iter()
        .find(|w| w.name().as_bytes() == first)
        .unwrap_or(Word::Auto)
}

/// How the driver runs this start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Drive without a guard (boot option or `on`).
    Drive,
    /// Drive with the guard around every bring-up.
    Guarded,
    /// Only read; why.
    ReadOnly(Why),
}

/// Why the driver only reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// `off` in the file or the boot option.
    Off,
    /// The last bring-up did not return (found `trying` at this start).
    LastUseFailed,
    /// An earlier bring-up did not return (`failed`).
    FailedBefore,
    /// Guarded, but the file could not be written and the id is not in [`ALLOWLIST`].
    NoGuard,
}

impl Why {
    /// Text for reports.
    pub fn text(self) -> &'static str {
        match self {
            Why::Off => "switched off",
            Why::LastUseFailed => "the last start of the NPU did not return",
            Why::FailedBefore => "an earlier start of the NPU did not return",
            Why::NoGuard => "the guard file could not be written",
        }
    }
}

/// What the firmware phase does: the mode and the word to write now (`None`: leave the file).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// How the driver runs.
    pub mode: Mode,
    /// Word to write now.
    pub write: Option<Word>,
}

/// The plan from the boot option (`Some(true)` = on) and the file's word (`None`: no file).
pub fn plan(boot: Option<bool>, file: Option<Word>) -> Plan {
    let missing = file.is_none();
    let (mode, write) = match (boot, file.unwrap_or(Word::Auto)) {
        (Some(true), _) | (None, Word::On) => (Mode::Drive, None),
        (Some(false), _) | (None, Word::Off) => (Mode::ReadOnly(Why::Off), None),
        (None, Word::Trying) => (Mode::ReadOnly(Why::LastUseFailed), Some(Word::Failed)),
        (None, Word::Failed) => (Mode::ReadOnly(Why::FailedBefore), None),
        (None, Word::Auto) => (Mode::Guarded, missing.then_some(Word::Auto)),
    };
    Plan { mode, write }
}

/// Whether device `id` is driven in `mode` (`guard`: the file can be written).
pub fn allowed(id: u16, mode: Mode, guard: bool) -> Result<(), Why> {
    match mode {
        Mode::Drive => Ok(()),
        Mode::Guarded if guard || ALLOWLIST.contains(&id) => Ok(()),
        Mode::Guarded => Err(Why::NoGuard),
        Mode::ReadOnly(w) => Err(w),
    }
}

/// Removes every [`OPTION_WORD`] and [`OPTION_OFF`] from UTF-16 load options (up to the first 0)
/// in place, without allocating (it runs before the kernel heap exists). Returns the length of
/// what is left (the rest is zeroed) and the last of the two words found (`Some(true)` = on).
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
        if is(OPTION_WORD) || is(OPTION_OFF) {
            found = Some(is(OPTION_WORD));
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

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;
    use alloc::vec::Vec;

    fn run(s: &str) -> (String, Option<bool>) {
        let mut u: Vec<u16> = s.encode_utf16().collect();
        u.push(0);
        let (n, found) = take_option(&mut u);
        assert!(u[n..].iter().all(|x| *x == 0));
        (String::from_utf16(&u[..n]).unwrap(), found)
    }

    #[test]
    fn takes_only_its_own_words() {
        assert_eq!(
            run("ultar.slot=a ultar.intel_npu=on ultar.trial=1"),
            ("ultar.slot=a ultar.trial=1".into(), Some(true))
        );
        assert_eq!(run("ultar.intel_npu=off"), (String::new(), Some(false)));
        assert_eq!(
            run("ultar.slot=b  ultar.intel_npu=maybe"),
            ("ultar.slot=b ultar.intel_npu=maybe".into(), None)
        );
        assert_eq!(
            run("ultar.intel_npu=on ultar.intel_npu=off x"),
            ("x".into(), Some(false))
        );
        assert_eq!(run(""), (String::new(), None));
    }

    #[test]
    fn words_round_trip() {
        for w in [Word::Auto, Word::On, Word::Off, Word::Trying, Word::Failed] {
            assert_eq!(word(&w.bytes()), w);
            assert_eq!(w.bytes().len(), WORD_LEN);
        }
        assert_eq!(word(b""), Word::Auto);
        assert_eq!(word(b"  on\r\n"), Word::On);
        assert_eq!(word(b"banana"), Word::Auto);
        assert_eq!(Word::choice("off"), Some(Word::Off));
        assert_eq!(Word::choice("trying"), None);
    }

    #[test]
    fn plans() {
        let p = |b, f| plan(b, f);
        assert_eq!(
            p(None, None),
            Plan {
                mode: Mode::Guarded,
                write: Some(Word::Auto)
            }
        );
        assert_eq!(
            p(None, Some(Word::Auto)),
            Plan {
                mode: Mode::Guarded,
                write: None
            }
        );
        assert_eq!(
            p(None, Some(Word::Trying)),
            Plan {
                mode: Mode::ReadOnly(Why::LastUseFailed),
                write: Some(Word::Failed)
            }
        );
        assert_eq!(
            p(None, Some(Word::Failed)).mode,
            Mode::ReadOnly(Why::FailedBefore)
        );
        assert_eq!(p(Some(true), Some(Word::Failed)).mode, Mode::Drive);
        assert_eq!(
            p(Some(false), Some(Word::On)).mode,
            Mode::ReadOnly(Why::Off)
        );
        assert_eq!(p(None, Some(Word::On)).mode, Mode::Drive);
    }

    #[test]
    fn allowlist_only_without_guard() {
        assert!(allowed(0x7d1d, Mode::Guarded, false).is_ok());
        assert_eq!(allowed(0xad1d, Mode::Guarded, false), Err(Why::NoGuard));
        assert!(allowed(0xad1d, Mode::Guarded, true).is_ok());
        assert_eq!(
            allowed(0x7d1d, Mode::ReadOnly(Why::Off), true),
            Err(Why::Off)
        );
    }
}
