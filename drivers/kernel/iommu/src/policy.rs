//! Whether a PCI driver may bind on a machine **without** VT-d (finding K-01, plan step 4.1).
//!
//! A bus-master device reaches all memory when no remapping unit stands between it and RAM. On
//! real hardware that is a hole a malicious or broken device (Thunderbolt, a forged NVMe, a
//! compromised NIC firmware) walks through, so the kernel locks every PCI driver there
//! (**fail-closed**) unless the owner allowed it on purpose. Inside a virtual machine the devices
//! are emulated by the hypervisor, which can read all guest memory anyway: an IOMMU in the guest
//! would protect nothing, so drivers bind there by default.
//!
//! The owner's choice is a small file on the start partition, `\ultar\dma-schutz`, read by the
//! firmware phase before any driver runs:
//!
//! | content            | real hardware without VT-d | virtual machine without VT-d |
//! |--------------------|----------------------------|------------------------------|
//! | (missing / other)  | locked                     | binds                        |
//! | `ohne-vtd-erlauben`| binds (unprotected)        | binds                        |
//! | `streng`           | locked                     | locked                       |
//!
//! The file only matters when the machine has **no** VT-d: with VT-d present, binding follows the
//! state of the units and nothing here can switch protection off.

/// The firmware path of the owner's choice.
pub const FILE: &str = "\\ultar\\dma-schutz";

/// What the owner wrote into [`FILE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// No file, or a word the kernel does not know: lock on real hardware, bind in a VM.
    Default,
    /// `ohne-vtd-erlauben`: bind on real hardware without VT-d too (the owner accepts the risk).
    AllowWithoutIommu,
    /// `streng`: lock without VT-d in a virtual machine as well.
    Strict,
}

impl Choice {
    /// The choice from the file's bytes. Only the exact words count (surrounding whitespace is
    /// ignored), so a damaged or half-written file never weakens the default.
    pub fn parse(content: &[u8]) -> Self {
        match content.trim_ascii() {
            b"ohne-vtd-erlauben" => Self::AllowWithoutIommu,
            b"streng" => Self::Strict,
            _ => Self::Default,
        }
    }

    /// A stable number for an atomic store in the kernel.
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Default => 0,
            Self::AllowWithoutIommu => 1,
            Self::Strict => 2,
        }
    }

    /// The inverse of [`Choice::as_u8`]; unknown numbers are the default.
    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::AllowWithoutIommu,
            2 => Self::Strict,
            _ => Self::Default,
        }
    }
}

/// Why a device must not get a driver on a machine without VT-d, or `None` when it may bind.
/// `virtual_machine` is the CPU's hypervisor bit (CPUID 1, ECX bit 31), which real hardware never
/// sets.
pub fn without_iommu(choice: Choice, virtual_machine: bool) -> Option<&'static str> {
    match (choice, virtual_machine) {
        (Choice::Strict, _) => Some(
            "no VT-d and \\ultar\\dma-schutz says `streng`: DMA would reach all memory (locked, fail-closed)",
        ),
        (Choice::AllowWithoutIommu, _) | (Choice::Default, true) => None,
        (Choice::Default, false) => Some(
            "no VT-d on this machine: DMA would reach all memory (locked, fail-closed; to allow, write `ohne-vtd-erlauben` to \\ultar\\dma-schutz on the start partition)",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_hardware_without_vtd_is_locked_by_default() {
        assert!(without_iommu(Choice::Default, false).is_some());
        assert!(without_iommu(Choice::parse(b""), false).is_some());
    }

    #[test]
    fn a_virtual_machine_binds_by_default() {
        assert_eq!(without_iommu(Choice::Default, true), None);
    }

    #[test]
    fn the_owner_can_allow_real_hardware_on_purpose() {
        let c = Choice::parse(b"ohne-vtd-erlauben\n");
        assert_eq!(c, Choice::AllowWithoutIommu);
        assert_eq!(without_iommu(c, false), None);
        assert_eq!(without_iommu(c, true), None);
    }

    #[test]
    fn strict_locks_virtual_machines_too() {
        let c = Choice::parse(b"  streng\r\n");
        assert_eq!(c, Choice::Strict);
        assert!(without_iommu(c, true).is_some());
        assert!(without_iommu(c, false).is_some());
    }

    #[test]
    fn only_the_exact_words_count() {
        for bad in [
            &b"ohne-vtd"[..],
            b"ja",
            b"OHNE-VTD-ERLAUBEN",
            b"ohne-vtd-erlauben streng",
            b"\xff\xfe",
        ] {
            assert_eq!(Choice::parse(bad), Choice::Default, "{bad:?}");
        }
    }

    #[test]
    fn the_number_round_trips() {
        for c in [Choice::Default, Choice::AllowWithoutIommu, Choice::Strict] {
            assert_eq!(Choice::from_u8(c.as_u8()), c);
        }
        assert_eq!(Choice::from_u8(200), Choice::Default);
    }
}
