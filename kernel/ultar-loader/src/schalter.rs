//! Switches on the start partition that weaken the kernel's protection (SA-3 N-02).
//!
//! The kernel reads a few files of the start partition in its firmware phase. Three of them lower a
//! protection: `\ultar\kaslr` = `aus` (the kernel stays at its fixed address), `\ultar\dma-schutz` =
//! `ohne-vtd-erlauben` (drivers bind without VT-d) and `\ultar\treiberprozess` (devices are taken from
//! the kernel and handed to a process). The partition is FAT, unsigned, and these files are not part of
//! the measured start options – someone with the machine in hand could write them unnoticed.
//!
//! The loader therefore reads them before it opens the sealed data key: when one of them weakens the
//! kernel, it measures what it found into PCR 9 and does **not** read the key – the start goes on as
//! after a changed start chain (`State::Changed`: the recovery key opens `/data`). The person sees the
//! message, an attacker gets no key in memory that a DMA device could read. Parsing follows the kernel's
//! own rules (`kaslr.rs`, `ultar_iommu::policy::Choice::parse`, `drivers::parse_switch`).

/// The files, as the kernel reads them.
pub const FILES: [&str; 3] = [
    "\\ultar\\kaslr",
    "\\ultar\\dma-schutz",
    "\\ultar\\treiberprozess",
];
/// Files of the start partition that switch a driver of the kernel on or change how it runs (the
/// opt-ins of the Intel and NVIDIA display drivers and of the NPU, the Intel GT start, the disk
/// interrupt mode). They lower no protection, so the sealed key still opens – but they are as unsigned
/// as the switches above: the loader measures each one that exists into PCR 9 (name and content), so
/// the event log shows with which of them a start ran (SA-3 N-02, the rest).
pub const OPT_INS: [&str; 5] = [
    "\\ultar\\intel-display",
    "\\ultar\\intel-npu",
    "\\ultar\\nvidia-display",
    "\\ultar\\intel-gt",
    "\\ultar\\disk-irq",
];

/// The event text of an opt-in file: `ultar-optin <name>` (the name without the folder).
pub fn opt_in_event<'a>(path: &str, out: &'a mut [u8; 48]) -> &'a str {
    let name = path.rsplit('\\').next().unwrap_or(path);
    let mut n = 0;
    for part in ["ultar-optin ", name] {
        let take = part.len().min(out.len() - n);
        out[n..n + take].copy_from_slice(&part.as_bytes()[..take]);
        n += take;
    }
    core::str::from_utf8(&out[..n]).unwrap_or("ultar-optin")
}

/// The most bytes read of one file (the kernel reads 16, 32 and 128).
pub const MAX: usize = 128;

/// Whether the content of `FILES[index]` weakens the kernel (by the kernel's own reading of it).
pub fn weakens(index: usize, content: &[u8]) -> bool {
    match index {
        0 => content[..content.len().min(16)]
            .trim_ascii()
            .eq_ignore_ascii_case(b"aus"),
        1 => content[..content.len().min(32)].trim_ascii() == b"ohne-vtd-erlauben",
        2 => names_a_device(&content[..content.len().min(MAX)]),
        _ => false,
    }
}

/// `vvvv:dddd` words (hex, not 0) as `drivers::parse_switch` takes them.
fn names_a_device(text: &[u8]) -> bool {
    text.split(|b| b.is_ascii_whitespace() || *b == b',')
        .any(|w| {
            let Ok(w) = core::str::from_utf8(w) else {
                return false;
            };
            let Some((v, d)) = w.split_once(':') else {
                return false;
            };
            v.len() == 4
                && d.len() == 4
                && matches!(
                    (u32::from_str_radix(v, 16), u32::from_str_radix(d, 16)),
                    (Ok(v), Ok(d)) if v << 16 | d != 0
                )
        })
}

/// What was found: one bit per file of [`FILES`] that weakens the kernel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Found(pub u8);

impl Found {
    /// Notes the content of `FILES[index]` (`None`: no file).
    pub fn note(&mut self, index: usize, content: Option<&[u8]>) {
        if content.is_some_and(|c| weakens(index, c)) {
            self.0 |= 1 << index;
        }
    }

    /// Whether any switch weakens the kernel.
    pub fn any(self) -> bool {
        self.0 != 0
    }

    /// The text measured into PCR 9 (`ultar-schalter kaslr=aus …`), empty names left out.
    pub fn text(self, out: &mut [u8; 96]) -> &str {
        const NAMES: [&str; 3] = [
            "kaslr=aus",
            "dma-schutz=ohne-vtd-erlauben",
            "treiberprozess",
        ];
        let mut n = 0;
        for part in core::iter::once("ultar-schalter").chain(
            NAMES
                .iter()
                .enumerate()
                .filter(|(i, _)| self.0 & 1 << i != 0)
                .map(|(_, s)| *s),
        ) {
            let sep = usize::from(n != 0);
            if n + sep + part.len() > out.len() {
                break;
            }
            if sep == 1 {
                out[n] = b' ';
            }
            out[n + sep..n + sep + part.len()].copy_from_slice(part.as_bytes());
            n += sep + part.len();
        }
        core::str::from_utf8(&out[..n]).unwrap_or("ultar-schalter")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernels_reading_of_each_file() {
        assert!(
            weakens(0, b"aus\n") && weakens(0, b" AUS ") && !weakens(0, b"an") && !weakens(0, b"")
        );
        assert!(
            weakens(1, b"ohne-vtd-erlauben\n")
                && !weakens(1, b"streng")
                && !weakens(1, b"OHNE-VTD-ERLAUBEN")
        );
        assert!(
            weakens(2, b"1af4:1041\n")
                && weakens(2, b"x 8086:15f3,")
                && !weakens(2, b"0000:0000")
                && !weakens(2, b"wort")
        );
        assert!(!weakens(3, b"aus"));
    }

    #[test]
    fn opt_ins_are_the_kernels_files_and_name_their_event() {
        // the paths the kernel reads (drivers/kernel/*/optin.rs, nvidia_display.rs, gt_start.rs, disk_irq.rs)
        for (file, text) in [
            (
                include_str!("../../../drivers/kernel/intel-display/src/optin.rs"),
                OPT_INS[0],
            ),
            (
                include_str!("../../../drivers/kernel/intel-npu/src/optin.rs"),
                OPT_INS[1],
            ),
            (
                include_str!("../../ultar-kern/src/drivers/nvidia_display.rs"),
                OPT_INS[2],
            ),
            (
                include_str!("../../ultar-kern/src/drivers/intel_display/gt_start.rs"),
                OPT_INS[3],
            ),
            (
                include_str!("../../ultar-kern/src/drivers/disk_irq.rs"),
                OPT_INS[4],
            ),
        ] {
            let literal = text.replace('\\', "\\\\");
            assert!(
                file.contains(&format!("FILE_PATH: &str = \"{literal}\"")),
                "{text}"
            );
        }
        let mut buf = [0u8; 48];
        assert_eq!(opt_in_event(OPT_INS[1], &mut buf), "ultar-optin intel-npu");
    }

    #[test]
    fn found_and_its_measured_text() {
        let mut f = Found::default();
        f.note(0, None);
        f.note(1, Some(b"streng"));
        assert!(!f.any());
        let mut buf = [0u8; 96];
        assert_eq!(f.text(&mut buf), "ultar-schalter");
        f.note(0, Some(b"aus"));
        f.note(2, Some(b"1af4:1041"));
        assert!(f.any());
        assert_eq!(f.text(&mut buf), "ultar-schalter kaslr=aus treiberprozess");
    }
}
