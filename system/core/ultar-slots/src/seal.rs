//! Sealing the data key in the TPM (VS-1): what the installer, the unlock screen, the loader and the
//! kernel exchange about it.
//!
//! The data partition is LUKS2 (`ultar-luks`). Its master key is kept a second time inside the TPM, in
//! the NV index [`NV_INDEX`], readable only under a policy: the PCRs [`PCRS`] must hold the values of the
//! start this device made when the key was sealed (firmware, option ROMs, loader, Secure Boot state),
//! and the PIN must be given (TPM dictionary-attack lockout after wrong PINs). Another operating system,
//! a live USB stick or the disk in another computer never reaches that state, so the TPM never gives the
//! key out there, and the partition stays ciphertext. The recovery key (a LUKS2 keyslot) opens it
//! anywhere Ultar runs.
//!
//! Two records:
//! * [`Enrol`] – written once by the installer (and by the unlock screen after the recovery key was
//!   needed) to `ULTAR-BOOTCTL` at [`ENROL_OFFSET`]; the loader seals what it holds at the next start
//!   and overwrites it with zeros at once. Format below, little endian.
//! * [`Handoff`] – the loader's answer to the kernel, in memory only (a UEFI protocol on the kernel's
//!   image handle, GUID [`HANDOFF_GUID`]); the kernel copies it and overwrites the source.

use crate::crc::crc32;

/// NV index of the sealed key (owner range, beside the loader's floor anchor 0x0180554C/D).
pub const NV_INDEX: u32 = 0x0180_554E;
/// PCRs the policy binds (SHA-256 bank): 0 firmware, 2 option ROMs, 4 boot manager (the loader
/// itself and every program the firmware started before it), 7 Secure Boot state and keys.
pub const PCRS: [u8; 4] = [0, 2, 4, 7];
/// Bytes sealed: data offset (u64 LE) + master key (64 bytes, two AES-256 keys for XTS).
pub const PAYLOAD_LEN: usize = 72;
/// Shortest and longest PIN (decimal digits).
pub const PIN_MIN: usize = 6;
/// See [`PIN_MIN`].
pub const PIN_MAX: usize = 16;
/// The PIN of a laboratory installation that opens without a person (`encrypt = labor` in the remote
/// installation's spec, `ultar-installer-ui` headless): known to everyone, so only a laboratory loader
/// tries it by itself, and only when the start partition carries [`LAB_PIN_FILE`] (G1, 16.12.2026).
pub const LAB_PIN: &[u8] = b"20262026";
/// The marker on the start partition that lets a laboratory loader try [`LAB_PIN`] first.
pub const LAB_PIN_FILE: &str = "\\ultar\\labor-pin";
/// Byte offset of the enrolment record on `ULTAR-BOOTCTL` (behind the slot records and the installer's
/// answers at 128 KiB, at most 16 KiB; on a 32 KiB
/// block of its own).
pub const ENROL_OFFSET: u64 = 160 * 1024;
/// Size of the enrolment record area (one sector of the largest block size the loader reads).
pub const ENROL_LEN: usize = 512;
/// Smallest `ULTAR-BOOTCTL` that can hold the record.
pub const ENROL_MIN_BOOTCTL: u64 = ENROL_OFFSET + 32 * 1024;
const ENROL_MAGIC: [u8; 8] = *b"USEAL\x00\x00\x01";
/// magic 8, pin length 1, pin 16, offset 8, key 64, crc32 4
const ENROL_BYTES: usize = 8 + 1 + PIN_MAX + PAYLOAD_LEN + 4;

/// Whether `pin` is a PIN Ultar accepts: [`PIN_MIN`]…[`PIN_MAX`] decimal digits.
pub fn pin_ok(pin: &[u8]) -> bool {
    (PIN_MIN..=PIN_MAX).contains(&pin.len()) && pin.iter().all(u8::is_ascii_digit)
}

/// What is to be sealed: the PIN and the payload.
#[derive(Clone, PartialEq, Eq)]
pub struct Enrol {
    pin: [u8; PIN_MAX],
    pin_len: usize,
    /// Data offset (u64 LE) + master key.
    pub payload: [u8; PAYLOAD_LEN],
}

impl core::fmt::Debug for Enrol {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Enrol(..)")
    }
}

impl Enrol {
    /// A record for `pin` (must pass [`pin_ok`]), the data offset and the master key.
    pub fn new(pin: &[u8], offset: u64, key: &[u8; 64]) -> Option<Enrol> {
        if !pin_ok(pin) {
            return None;
        }
        let mut e = Enrol {
            pin: [0; PIN_MAX],
            pin_len: pin.len(),
            payload: [0; PAYLOAD_LEN],
        };
        e.pin[..pin.len()].copy_from_slice(pin);
        e.payload[..8].copy_from_slice(&offset.to_le_bytes());
        e.payload[8..].copy_from_slice(key);
        Some(e)
    }

    /// The PIN.
    pub fn pin(&self) -> &[u8] {
        &self.pin[..self.pin_len]
    }

    /// The record bytes for [`ENROL_OFFSET`] (rest of the [`ENROL_LEN`] area zero).
    pub fn encode(&self, out: &mut [u8; ENROL_LEN]) {
        out.fill(0);
        out[..8].copy_from_slice(&ENROL_MAGIC);
        out[8] = self.pin_len as u8;
        out[9..9 + PIN_MAX].copy_from_slice(&self.pin);
        out[9 + PIN_MAX..9 + PIN_MAX + PAYLOAD_LEN].copy_from_slice(&self.payload);
        let crc = crc32(&out[..ENROL_BYTES - 4]);
        out[ENROL_BYTES - 4..ENROL_BYTES].copy_from_slice(&crc.to_le_bytes());
    }

    /// Reads a record; `None` for zeros, anything damaged or a PIN that is not one.
    pub fn decode(area: &[u8]) -> Option<Enrol> {
        let b = area.get(..ENROL_BYTES)?;
        if b[..8] != ENROL_MAGIC {
            return None;
        }
        let crc = u32::from_le_bytes(b[ENROL_BYTES - 4..].try_into().ok()?);
        if crc32(&b[..ENROL_BYTES - 4]) != crc {
            return None;
        }
        let pin_len = b[8] as usize;
        let pin = b.get(9..9 + pin_len)?;
        if !pin_ok(pin) {
            return None;
        }
        let mut e = Enrol {
            pin: [0; PIN_MAX],
            pin_len,
            payload: [0; PAYLOAD_LEN],
        };
        e.pin[..pin_len].copy_from_slice(pin);
        e.payload
            .copy_from_slice(&b[9 + PIN_MAX..9 + PIN_MAX + PAYLOAD_LEN]);
        Some(e)
    }

    /// Overwrites the secrets (the record also does on drop).
    pub fn wipe(&mut self) {
        self.pin.fill(0);
        self.payload.fill(0);
        self.pin_len = 0;
    }
}

impl Drop for Enrol {
    fn drop(&mut self) {
        self.wipe();
    }
}

/// GUID of the handoff protocol (loader → kernel), `{55c0a1e5-5ea1-4d0b-9e1a-756c74617231}`.
pub const HANDOFF_GUID: (u32, u16, u16, [u8; 8]) = (
    0x55c0_a1e5,
    0x5ea1,
    0x4d0b,
    [0x9e, 0x1a, 0x75, 0x6c, 0x74, 0x61, 0x72, 0x31],
);
/// Magic at the start of a [`Handoff`].
pub const HANDOFF_MAGIC: [u8; 8] = *b"ULTSEAL1";
/// Bytes of a [`Handoff`]: magic 8, state 4, reserved 4, payload 72.
pub const HANDOFF_LEN: usize = 16 + PAYLOAD_LEN;

/// What the loader found for the sealed key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Nothing sealed on this device (or no TPM).
    None = 0,
    /// The key (payload valid): read with the PIN, or sealed just now from the enrolment record.
    Key = 1,
    /// Sealed, but the start differs from the sealed one (firmware, loader or Secure Boot changed,
    /// or another program ran before the loader): the recovery key is needed, then it is sealed again.
    Changed = 2,
    /// The TPM refuses every PIN for now (dictionary-attack lockout).
    Locked = 3,
    /// The PIN was wrong too often in this start.
    WrongPin = 4,
    /// The TPM failed (enrolment or reading).
    Failed = 5,
}

impl State {
    fn from_u32(v: u32) -> Option<State> {
        Some(match v {
            0 => State::None,
            1 => State::Key,
            2 => State::Changed,
            3 => State::Locked,
            4 => State::WrongPin,
            5 => State::Failed,
            _ => return None,
        })
    }

    /// The word the kernel shows in `/sys/kernel/ultar/crypt` (`locked <word>`).
    pub fn word(self) -> &'static str {
        match self {
            State::None => "none",
            State::Key => "key",
            State::Changed => "changed",
            State::Locked => "tpm-locked",
            State::WrongPin => "wrong-pin",
            State::Failed => "tpm-failed",
        }
    }
}

/// Encodes a handoff (`payload` only meaningful with [`State::Key`]).
pub fn handoff_encode(state: State, payload: &[u8; PAYLOAD_LEN], out: &mut [u8; HANDOFF_LEN]) {
    out.fill(0);
    out[..8].copy_from_slice(&HANDOFF_MAGIC);
    out[8..12].copy_from_slice(&(state as u32).to_le_bytes());
    if state == State::Key {
        out[16..].copy_from_slice(payload);
    }
}

/// Decodes a handoff: the state and, with [`State::Key`], the payload.
pub fn handoff_decode(b: &[u8]) -> Option<(State, [u8; PAYLOAD_LEN])> {
    let b = b.get(..HANDOFF_LEN)?;
    if b[..8] != HANDOFF_MAGIC {
        return None;
    }
    let state = State::from_u32(u32::from_le_bytes(b[8..12].try_into().ok()?))?;
    let mut payload = [0u8; PAYLOAD_LEN];
    if state == State::Key {
        payload.copy_from_slice(&b[16..]);
    }
    Some((state, payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enrol_round_trip_and_damage() {
        let key = [7u8; 64];
        let e = Enrol::new(b"123456", 16 << 20, &key).unwrap();
        let mut area = [0u8; ENROL_LEN];
        e.encode(&mut area);
        let d = Enrol::decode(&area).unwrap();
        assert_eq!(d.pin(), b"123456");
        assert_eq!(&d.payload[..8], &(16u64 << 20).to_le_bytes());
        assert_eq!(&d.payload[8..], &key);
        area[30] ^= 1;
        assert!(Enrol::decode(&area).is_none());
        assert!(Enrol::decode(&[0u8; ENROL_LEN]).is_none());
    }

    #[test]
    fn pins() {
        assert!(Enrol::new(b"12345", 0, &[0; 64]).is_none());
        assert!(Enrol::new(b"12345a", 0, &[0; 64]).is_none());
        assert!(Enrol::new(b"12345678901234567", 0, &[0; 64]).is_none());
        assert!(pin_ok(b"0000000000000000"));
        assert!(pin_ok(LAB_PIN));
    }

    #[test]
    fn handoff_round_trip() {
        let mut out = [0u8; HANDOFF_LEN];
        handoff_encode(State::Key, &[9; PAYLOAD_LEN], &mut out);
        assert_eq!(handoff_decode(&out), Some((State::Key, [9; PAYLOAD_LEN])));
        handoff_encode(State::Changed, &[9; PAYLOAD_LEN], &mut out);
        assert_eq!(
            handoff_decode(&out),
            Some((State::Changed, [0; PAYLOAD_LEN]))
        );
        out[8] = 77;
        assert_eq!(handoff_decode(&out), None);
    }
}
