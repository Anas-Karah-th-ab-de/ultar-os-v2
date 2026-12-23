//! The loader's rollback floor against the version of the medium (OFFEN-PLAN 7.35 l). A medium whose kernel is older than
//! the floor would erase the disk and then not start: the loader refuses its kernel. So it is refused while planning,
//! before anything can be confirmed – installing and repairing alike. Without a floor (no TPM and no variable, or a
//! kernel that does not say) or without a version on the medium nothing changes.

use super::device::{BlockDevice, FileDevice};
use super::{EngineError, Plan};
use ultar_slots::install::{Fill, Target};
use ultar_slots::{layout, Slot};
use ultar_verity::{kernsig, pe};

/// Where the kernel says what the firmware and the TPM hold (`kernel/ultar-kern/src/efi/floor.rs`).
const FLOOR: &str = "/sys/kernel/ultar/floor";
/// Byte 4 of the start-image signature of a slot kernel (`integration/boot-ab.md`, format `UKS2`).
const ROLE_KERNEL: u8 = 1;


/// This machine's floor; `None`: there is none, or it is not known.
pub fn machine() -> Option<u64> {
    parse(&std::fs::read_to_string(FLOOR).ok()?)
}

fn parse(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}

/// The version (rollback number) in the start-image signature behind the kernel at byte `at`, at most
/// `bytes` long; `None` without a kernel or signature there. Only read, not checked: the loader does that.
pub(super) fn kernel_version(dev: &mut dyn BlockDevice, at: u64, bytes: u64) -> Option<u64> {
    let mut head = vec![0u8; pe::HEADER_READ];
    dev.read_at(at, &mut head).ok()?;
    let len = pe::image_len(&head, pe::MACHINE).ok()?;
    if len.checked_add(kernsig::TRAILER_LEN as u64)? > bytes {
        return None;
    }
    let mut t = [0u8; kernsig::TRAILER_LEN];
    dev.read_at(at + len, &mut t).ok()?;
    let number = |from: usize| Some(u64::from_le_bytes(t[from..from + 8].try_into().ok()?));
    if t[..4] != kernsig::MAGIC || t[4] != ROLE_KERNEL || number(8)? != len {
        return None;
    }
    number(16)
}

/// The version of the kernel the medium brings, of the layout's `parts`.
pub(super) fn medium_version<'a>(
    src: &mut dyn BlockDevice,
    mut parts: impl Iterator<Item = &'a Target>,
) -> Option<u64> {
    match parts.find(|t| t.name == layout::kernel_part(Slot::A))?.fill {
        Fill::Copy((first, last)) => kernel_version(src, first * 512, (last - first + 1) * 512),
        _ => None,
    }
}

/// Refuses a `medium` below `floor`.
pub(super) fn not_below(floor: Option<u64>, medium: Option<u64>) -> Result<(), EngineError> {
    match (medium, floor) {
        (Some(m), Some(f)) if m < f => Err(EngineError::Older(m, f)),
        _ => Ok(()),
    }
}

impl Plan {
    /// This plan, unless its medium is older than the machine's rollback `floor`. Only reads.
    pub fn above(self, floor: Option<u64>) -> Result<Plan, EngineError> {
        if floor.is_some() {
            let mut src = FileDevice::open_read(&self.source)?;
            not_below(floor, medium_version(&mut src, self.layout.iter()))?;
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_medium_known_to_be_below_a_known_floor_is_refused() {
        assert_eq!(parse("9014\n"), Some(9014));
        assert_eq!((parse("none\n"), parse("")), (None, None));
        assert_eq!(
            not_below(Some(9015), Some(9014)),
            Err(EngineError::Older(9014, 9015))
        );
        for (floor, medium) in [
            (Some(9014), Some(9014)),
            (Some(0), Some(1)),
            (None, Some(1)),
            (Some(9), None),
        ] {
            assert_eq!(not_below(floor, medium), Ok(()), "{floor:?} {medium:?}");
        }
    }
}
