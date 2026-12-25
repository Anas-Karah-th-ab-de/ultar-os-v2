//! The loader's rollback floor (OFFEN-PLAN P3.3): the oldest kernel version it still starts.
//!
//! The version is the one in the start-image signature (`ultar_verity::kernsig`, the release's
//! `rollback_index`). The floor lives in the UEFI variable [`NAME`] (vendor GUID [`VENDOR`]) with
//! the attributes [`ATTRS`] = non-volatile + boot services only. Without the runtime attribute the
//! running system can neither read nor write it after `ExitBootServices`: only code that runs
//! before (firmware, this loader, any other boot program the firmware accepts) can lower it.
//!
//! The loader raises it itself: when it starts a **confirmed** slot (bootable and successful in
//! the slot table, no trial pending) whose kernel version is above the floor. A trial never raises
//! it, so the slot a trial falls back to stays startable; once the updater has confirmed the new
//! release, the next start raises the floor and the older slot is refused from then on (the
//! updater marks it unbootable at the same moment, `ultar-update` `commit.rs`).
//!
//! With a TPM 2.0 the floor is anchored there as well ([`crate::anchor`]): clearing the variable store
//! alone no longer resets it. The rescue image has its own floor ([`crate::rescue`]). Limits:
//! `docs/archiv/integration/boot-ab.md`. The decision here is pure and tested on the host; `main.rs` and
//! `nvfloor.rs` bind it to `GetVariable`/`SetVariable` and the TPM.

use crate::image::ImageError;

/// Name of the UEFI variable.
pub const NAME: &str = "UltarKernelFloor";
/// Vendor GUID of the loader's variables (`UltarKernelFloor`, `UltarRescueFloor`).
pub const VENDOR: (u32, u16, u16, [u8; 8]) = (
    0x62e253e5,
    0x4fb7,
    0x4346,
    [0x9a, 0x54, 0x50, 0xa1, 0x50, 0x0e, 0x19, 0xd2],
);
/// `EFI_VARIABLE_NON_VOLATILE`.
pub const ATTR_NV: u32 = 1;
/// `EFI_VARIABLE_BOOTSERVICE_ACCESS`.
pub const ATTR_BS: u32 = 2;
/// `EFI_VARIABLE_RUNTIME_ACCESS`.
pub const ATTR_RT: u32 = 4;
/// The only attributes the floor is taken from and written with.
pub const ATTRS: u32 = ATTR_NV | ATTR_BS;
/// Bytes of the value (u64 little endian).
pub const LEN: usize = 8;

/// What the firmware answered for the variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read<'a> {
    /// `EFI_NOT_FOUND`: never written (new device) or the store was cleared.
    NotFound,
    /// The variable with its attributes and data.
    Found {
        /// Attributes the firmware reported.
        attrs: u32,
        /// The data.
        data: &'a [u8],
    },
    /// Any other error (device error, larger than the buffer).
    Error,
}

/// The floor in force for this start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Floor {
    /// Kernels of this version or newer start (0: nothing stored yet).
    Known(u64),
    /// The variable is there but not readable as a floor: no kernel starts (the rescue path
    /// does), as the kernel refuses a system whose floor copies are both damaged.
    Unreadable,
}

/// How the variable was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    /// The floor in force.
    pub floor: Floor,
    /// A variable with the runtime attribute: the running system made it while ours was absent.
    /// It is not taken; it is deleted before the loader writes its own.
    pub foreign: bool,
    /// No floor of ours is stored (not found, or `foreign`): [`crate::anchor`] restores it from the TPM.
    pub missing: bool,
}

/// The floor from what the firmware returned.
pub fn interpret(read: Read) -> Found {
    let floor = match read {
        Read::NotFound => Floor::Known(0),
        Read::Found { attrs, .. } if attrs & ATTR_RT != 0 => {
            return Found {
                floor: Floor::Known(0),
                foreign: true,
                missing: true,
            }
        }
        Read::Found { attrs, data } if attrs == ATTRS => match <[u8; LEN]>::try_from(data) {
            Ok(bytes) => Floor::Known(u64::from_le_bytes(bytes)),
            Err(_) => Floor::Unreadable,
        },
        Read::Found { .. } | Read::Error => Floor::Unreadable,
    };
    Found {
        floor,
        foreign: false,
        missing: read == Read::NotFound,
    }
}

/// What [`gate`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// The kernel may start; the floor stays.
    Admitted,
    /// The kernel may start; the floor was raised to its version (written).
    Raised(u64),
    /// The kernel may start; raising the floor to this version failed (it stays where it was).
    RaiseFailed(u64),
}

/// Decides whether a kernel of `version` may start under `floor`, and raises the floor when the
/// slot is `confirmed` and the kernel is newer. `write` stores a new floor and says whether that
/// worked; on success `floor` follows.
pub fn gate(
    floor: &mut Floor,
    version: u64,
    confirmed: bool,
    write: &mut dyn FnMut(u64) -> bool,
) -> Result<Gate, ImageError> {
    let current = match *floor {
        Floor::Unreadable => return Err(ImageError::FloorUnreadable),
        Floor::Known(f) => f,
    };
    if version < current {
        return Err(ImageError::Rollback);
    }
    if !confirmed || version == current {
        return Ok(Gate::Admitted);
    }
    if write(version) {
        *floor = Floor::Known(version);
        Ok(Gate::Raised(version))
    } else {
        Ok(Gate::RaiseFailed(version))
    }
}

/// `n` in decimal into `out`; returns the digits.
pub fn decimal(mut n: u64, out: &mut [u8; 20]) -> &str {
    let mut at = out.len();
    loop {
        at -= 1;
        out[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    core::str::from_utf8(&out[at..]).unwrap_or("?")
}

#[cfg(test)]
#[path = "floor_tests.rs"]
mod tests;
