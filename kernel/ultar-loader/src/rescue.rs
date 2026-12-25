//! The rescue image's own floor (audit finding B-03; `docs/archiv/integration/boot-ab.md`).
//!
//! `\EFI\ULTAR\RESCUE.EFI` is written at installation and not renewed by the updater, so it may be older
//! than the kernel floor; it gets a floor of its own: the UEFI variable [`NAME`] (non-volatile, boot
//! services only, like [`crate::floor`]). At every start of a **confirmed** slot the loader looks at
//! RESCUE.EFI and raises this floor to the version its valid signature carries, if that is higher. An
//! image below the floor is not started (the firmware goes on with its next boot option).
//!
//! Checking the whole image costs a full read and SHA-256 (hundreds of milliseconds under QEMU TCG), so
//! the variable also holds a fingerprint of the file looked at last: its size and SHA-256 over its first
//! and last [`END`] bytes (PE header and the signature trailer). Only when that changed is the image read
//! and checked again. The fingerprint only decides **when** the floor is raised; it never lowers it,
//! and the image is checked against the floor in full whenever it is started.
//!
//! Layout of the value ([`LEN`] bytes): version u64 LE · size u64 LE · fingerprint (32 bytes).

use sha2::{Digest, Sha256};

use crate::floor::{Read, ATTRS, ATTR_RT};
use crate::image::ImageError;

/// Name of the UEFI variable (vendor GUID as the kernel floor).
pub const NAME: &str = "UltarRescueFloor";
/// Bytes of the value.
pub const LEN: usize = 48;
/// Bytes from each end of the file that go into the fingerprint.
pub const END: usize = 4096;

/// The stored floor and the file it was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    /// Rescue images of this version or newer start.
    pub version: u64,
    /// Size of the file looked at last.
    pub size: u64,
    /// Its [`fingerprint`].
    pub print: [u8; 32],
}

impl Record {
    /// The value of the variable.
    pub fn encode(&self) -> [u8; LEN] {
        let mut out = [0u8; LEN];
        out[0..8].copy_from_slice(&self.version.to_le_bytes());
        out[8..16].copy_from_slice(&self.size.to_le_bytes());
        out[16..48].copy_from_slice(&self.print);
        out
    }

    /// The record of a value of exactly [`LEN`] bytes.
    pub fn decode(data: &[u8]) -> Option<Self> {
        let data: &[u8; LEN] = data.try_into().ok()?;
        let mut print = [0u8; 32];
        print.copy_from_slice(&data[16..48]);
        Some(Self {
            version: u64::from_le_bytes(data[0..8].try_into().ok()?),
            size: u64::from_le_bytes(data[8..16].try_into().ok()?),
            print,
        })
    }
}

/// The rescue floor in force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Nothing stored yet (floor 0) or the record.
    Known(Option<Record>),
    /// There but not readable: no rescue image starts, nothing is raised.
    Unreadable,
}

/// The state from what the firmware returned, and whether the variable was made at runtime (then it
/// is not taken and is deleted before the loader writes its own).
pub fn interpret(read: Read) -> (State, bool) {
    match read {
        Read::NotFound => (State::Known(None), false),
        Read::Found { attrs, .. } if attrs & ATTR_RT != 0 => (State::Known(None), true),
        Read::Found { attrs, data } if attrs == ATTRS => match Record::decode(data) {
            Some(r) => (State::Known(Some(r)), false),
            None => (State::Unreadable, false),
        },
        Read::Found { .. } | Read::Error => (State::Unreadable, false),
    }
}

/// SHA-256 over the size (u64 LE), the first and the last [`END`] bytes of a file.
pub fn fingerprint(size: u64, head: &[u8], tail: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(size.to_le_bytes());
    h.update(head);
    h.update(tail);
    h.finalize().into()
}

/// May a rescue image of `version` start?
pub fn admit(state: State, version: u64) -> Result<(), ImageError> {
    match state {
        State::Unreadable => Err(ImageError::FloorUnreadable),
        State::Known(Some(r)) if version < r.version => Err(ImageError::Rollback),
        State::Known(_) => Ok(()),
    }
}

/// Must the file (`size`, `print`) be read and checked at this confirmed start?
pub fn needs_check(state: State, size: u64, print: &[u8; 32]) -> bool {
    match state {
        State::Unreadable => false,
        State::Known(None) => true,
        State::Known(Some(r)) => r.size != size || r.print != *print,
    }
}

/// The record to write after the file was read in full and checked: the floor rises to `signed`
/// (the version of a valid signature, `None` when it is not valid) if that is higher; the
/// fingerprint follows the file. `None`: nothing to write.
pub fn after_check(
    state: State,
    size: u64,
    print: [u8; 32],
    signed: Option<u64>,
) -> Option<Record> {
    let old = match state {
        State::Unreadable => return None,
        State::Known(r) => r,
    };
    let floor = old.map_or(0, |r| r.version);
    let next = Record {
        version: signed.map_or(floor, |v| v.max(floor)),
        size,
        print,
    };
    (old != Some(next)).then_some(next)
}

#[cfg(test)]
#[path = "rescue_tests.rs"]
mod tests;
