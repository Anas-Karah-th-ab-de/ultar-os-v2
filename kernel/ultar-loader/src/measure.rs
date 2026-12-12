//! What the loader measures into PCR 9 besides the images it starts (B-09): the slot table's entry
//! of the started slot, the verity root its slot record names, and the load options handed to the
//! kernel. Each is a short text; the text is both the event data in the TPM event log and the bytes
//! hashed into the PCR, so a verifier recomputes every digest from the log alone.
//!
//! Order for a slot start: [`slot`], [`verity`], the kernel image (`ultar:kernel-<a|b>:v<n>`),
//! [`options`]. For the rescue image: the image, then [`options`]. A slot that fails after it was
//! measured (firmware refusal) leaves its events in the log; the next attempt adds its own.
//!
//! The processor time stamp the loader passes (`ultar.loader_tsc=`) differs at every start and is
//! left out of the measured options; everything else the kernel gets is in them, the rollback
//! floor (`ultar.floor=`) included. Pure and host-tested; `main.rs` reads the disk and calls the
//! firmware.
//!
//! Fail-closed (B-09): with a TPM, an image is started only when every one of its measurements
//! reached PCR 9 ([`Outcome::may_start`]). A measurement that did not would let whatever runs next
//! extend the missing digest itself and reach the PCR 9 of a genuine start (sealing, attestation).
//! The rule is the same for both slots and for `RESCUE.EFI`; a refused slot counts as a failed
//! attempt (`boot.rs`), so the other slot and then the rescue image are tried, each measured on its
//! own. Without a TPM – no `EFI_TCG2_PROTOCOL`, or the firmware reports no TPM present
//! ([`tpm_present`]) – nothing is measured and the start goes on, so a device without a TPM never
//! stops here. A TPM that refuses every measurement stops the loader's starts; the firmware goes on
//! with its next boot option (installation medium), and switching the TPM off in the firmware setup
//! (physical access) makes the device start unmeasured again.

use crate::boot::read_copies;
use crate::disk::{Disk, Parts};
use ultar_slots::layout::{BootOptions, META_OFFSETS, OPTIONS_MAX};
use ultar_slots::meta::{SlotRecord, META_LEN};
use ultar_slots::{Slot, SlotFlags, SlotTable};

/// Longest event text.
pub const MAX: usize = 32 + OPTIONS_MAX;

/// An event text (ASCII).
pub struct Text {
    buf: [u8; MAX],
    n: usize,
}

impl Text {
    fn new() -> Self {
        Self {
            buf: [0; MAX],
            n: 0,
        }
    }

    fn push(&mut self, s: &str) -> &mut Self {
        for &b in s.as_bytes() {
            if let Some(dst) = self.buf.get_mut(self.n) {
                *dst = b;
                self.n += 1;
            }
        }
        self
    }

    fn bit(&mut self, name: &str, value: bool) -> &mut Self {
        self.push(" ")
            .push(name)
            .push(if value { "=1" } else { "=0" })
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.n]).unwrap_or("ultar")
    }

    /// Its name: the first word (`ultar:slot:a`, `ultar:options`), for a line about a failure.
    pub fn name(&self) -> &str {
        self.as_str().split(' ').next().unwrap_or("ultar")
    }
}

/// What the slot record of a slot says about its verity root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Record {
    /// No valid record (unreadable, never written, or for the other slot).
    Unknown,
    /// The record, with the root the updater wrote (`None`: a release without verity).
    Root(Option<[u8; 32]>),
}

/// The flags of `slot` in the current slot table and its slot record, read from `ULTAR-BOOTCTL`.
/// `block`: at least one block.
pub fn slot_facts<D: Disk>(
    disk: &mut D,
    parts: &Parts,
    block: &mut [u8],
    slot: Slot,
) -> (Option<SlotFlags>, Record) {
    let flags = SlotTable::newest(read_copies(disk, parts, block)).map(|t| t.slot(slot));
    let bs = disk.block_size();
    let lba = parts.bootctl.first_lba + META_OFFSETS[slot.index()] / bs as u64;
    let read = match block.get_mut(..bs) {
        Some(buf) if bs >= META_LEN => disk.read(lba, buf).is_ok(),
        _ => false,
    };
    let record = if read {
        SlotRecord::decode(&block[..META_LEN], slot)
            .map_or(Record::Unknown, |r| Record::Root(r.verity_root))
    } else {
        Record::Unknown
    };
    (flags, record)
}

/// `ultar:slot:<a|b> bootable=… successful=… trial=… confirmed=…` (`flags=unknown` when the
/// table could not be read again).
pub fn slot(slot: Slot, flags: Option<SlotFlags>, trial: bool, confirmed: bool) -> Text {
    let mut t = Text::new();
    t.push("ultar:slot:").push(slot.letter());
    match flags {
        Some(f) => {
            t.bit("bootable", f.bootable)
                .bit("successful", f.successful);
        }
        None => {
            t.push(" flags=unknown");
        }
    }
    t.bit("trial", trial).bit("confirmed", confirmed);
    t
}

/// `ultar:verity:<a|b> root=<64 hex>` (`root=none`: the record names none; `root=unknown`: no
/// valid record). The kernel compares this root with the signed `verity.conf` of the slot.
pub fn verity(slot: Slot, record: Record) -> Text {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut t = Text::new();
    t.push("ultar:verity:").push(slot.letter()).push(" root=");
    match record {
        Record::Unknown => {
            t.push("unknown");
        }
        Record::Root(None) => {
            t.push("none");
        }
        Record::Root(Some(root)) => {
            for b in root {
                let pair = [HEX[usize::from(b >> 4)], HEX[usize::from(b & 15)]];
                t.push(core::str::from_utf8(&pair).unwrap_or("?"));
            }
        }
    }
    t
}

/// `ultar:options <the load options without ultar.loader_tsc>`; `None` if they do not encode.
pub fn options(opts: &BootOptions) -> Option<Text> {
    let canonical = BootOptions {
        loader_ticks: None,
        ..*opts
    };
    let mut units = [0u16; OPTIONS_MAX];
    let n = canonical.encode(&mut units)?;
    let mut t = Text::new();
    t.push("ultar:options");
    if n > 1 {
        t.push(" ");
    }
    for c in char::decode_utf16(units[..n - 1].iter().copied()) {
        let mut buf = [0u8; 4];
        t.push(c.ok()?.encode_utf8(&mut buf));
    }
    Some(t)
}

/// `EFI_VOLUME_FULL` (UEFI 2.10 Appendix D): for `HashLogExtendEvent` "the extend operation
/// occurred, but the event could not be written to one or more event logs".
pub const VOLUME_FULL: u64 = (1 << 63) | 11;

/// What became of one measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// No TPM: nothing is measured, the start goes on.
    NoTpm,
    /// Extended into PCR 9 and logged.
    Measured,
    /// Extended into PCR 9, but the event log is full: the PCR holds the right value (sealing
    /// unaffected), a verifier replaying the log sees a gap and rejects the start. Goes on, with a
    /// line.
    LogFull,
    /// The firmware reported this error: PCR 9 may lack the digest. The image is not started.
    Failed(u64),
}

impl Outcome {
    /// The firmware's answer of `HashLogExtendEvent` (`None`: no TPM).
    pub fn of(status: Option<u64>) -> Self {
        match status {
            None => Outcome::NoTpm,
            Some(0) => Outcome::Measured,
            Some(VOLUME_FULL) => Outcome::LogFull,
            Some(s) => Outcome::Failed(s),
        }
    }

    /// The image this measurement belongs to may be started (B-09: fail-closed with a TPM).
    pub fn may_start(self) -> bool {
        !matches!(self, Outcome::Failed(_))
    }
}

/// Size of `EFI_TCG2_BOOT_SERVICE_CAPABILITY` (TCG EFI Protocol Specification 2.0 §6.4, natural
/// alignment): the buffer handed to `GetCapability`, its first byte set to this size.
pub const CAPABILITY_LEN: usize = 36;

/// Whether the firmware reports a TPM, from the answer of `GetCapability` (`None`: the call
/// failed). A structure of version 1.0 (`TCG_BOOT_SERVICE_CAPABILITY`, all fields bytes) carries
/// the flag at offset 7, the 1.1 structure at offset 16 (as systemd-boot reads it). A failed call
/// counts as present: the measurement itself then decides – fail-closed, the firmware reports the
/// protocol after all.
pub fn tpm_present(capability: Option<&[u8; CAPABILITY_LEN]>) -> bool {
    match capability {
        None => true,
        Some(c) if c[1] == 1 && c[2] == 0 => c[7] != 0,
        Some(c) => c[16] != 0,
    }
}

#[cfg(test)]
#[path = "measure_tests.rs"]
mod tests;
