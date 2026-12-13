//! The sealed data key (VS-1) bound to the firmware: TCG2 `SubmitCommand`, the console PIN prompt,
//! the enrolment record on `ULTAR-BOOTCTL` and the handoff to the kernel. The logic is
//! `ultar_loader::seal` (tested against swtpm).
//!
//! Runs once per start, before any image is loaded: PCR 4 then holds only what the firmware started
//! up to this loader. The result goes to the slot kernel only (never to `RESCUE.EFI`) as the UEFI
//! protocol `ultar_slots::seal::HANDOFF_GUID` on its image handle; it is overwritten when the kernel
//! did not take over.

use core::ffi::c_void;

use crate::blockio::BootDisk;
use crate::firmware::{self, Tcg2};
use crate::uefi::{self, Guid, Handle, Pages};
use ultar_loader::disk::{Disk, Parts, MAX_BLOCK};
use ultar_loader::seal::{self, Ask, Enrol, Pin, State, Tpm, BUF, PAYLOAD_LEN, PIN_MAX};
use ultar_slots::seal::{
    handoff_encode, ENROL_LEN, ENROL_MIN_BOOTCTL, ENROL_OFFSET, HANDOFF_GUID, HANDOFF_LEN,
};

const GUID: Guid = Guid(
    HANDOFF_GUID.0,
    HANDOFF_GUID.1,
    HANDOFF_GUID.2,
    HANDOFF_GUID.3,
);

struct Fw(*mut Tcg2);

impl Tpm for Fw {
    fn submit(&mut self, cmd: &[u8], out: &mut [u8; BUF]) -> Option<usize> {
        out.fill(0);
        // SAFETY: `self.0` is the firmware's TCG2 protocol; `cmd` and `out` hold the sizes passed.
        let status = unsafe {
            ((*self.0).submit_command)(
                self.0,
                cmd.len() as u32,
                cmd.as_ptr(),
                out.len() as u32,
                out.as_mut_ptr(),
            )
        };
        let size = u32::from_be_bytes([out[2], out[3], out[4], out[5]]) as usize;
        (status == 0 && (10..=BUF).contains(&size)).then_some(size)
    }
}

/// What this start found; held until a slot kernel takes it.
pub struct Sealed {
    state: State,
    payload: [u8; PAYLOAD_LEN],
}

impl Sealed {
    /// Nothing (no TPM, nothing sealed).
    pub const NONE: Sealed = Sealed {
        state: State::None,
        payload: [0; PAYLOAD_LEN],
    };
}

impl Drop for Sealed {
    fn drop(&mut self) {
        wipe(&mut self.payload);
    }
}

fn wipe(b: &mut [u8]) {
    for x in b.iter_mut() {
        // SAFETY: a valid reference; volatile so the clearing is not optimised away.
        unsafe { core::ptr::write_volatile(x, 0) };
    }
}

/// Block of the enrolment record and the block size; `None` when `ULTAR-BOOTCTL` is too small.
fn enrol_place(disk: &BootDisk, parts: &Parts) -> Option<(u64, usize)> {
    let bs = disk.block_size().min(MAX_BLOCK);
    if parts.bootctl.blocks().saturating_mul(bs as u64) < ENROL_MIN_BOOTCTL || bs < ENROL_LEN {
        return None;
    }
    Some((parts.bootctl.first_lba + ENROL_OFFSET / bs as u64, bs))
}

/// The enrolment record, if one waits; it is overwritten with zeros (written + flushed) before
/// this returns, whatever happens to it afterwards.
fn take_enrol(disk: &mut BootDisk, parts: &Parts, block: &mut [u8]) -> Option<Enrol> {
    let (lba, bs) = enrol_place(disk, parts)?;
    disk.read(lba, &mut block[..bs]).ok()?;
    let e = Enrol::decode(&block[..ENROL_LEN]);
    if block[..8] != [0; 8] {
        // anything in the record area (also a damaged record) is cleared
        wipe(&mut block[..bs]);
        if disk.write(lba, &block[..bs]).is_err() || disk.flush().is_err() {
            uefi::print(
                "Ultar: enrolment record not cleared / Einrichtungsdaten nicht gelöscht\r\n",
            );
        }
    }
    wipe(&mut block[..bs]);
    e
}

fn nonce() -> [u8; 16] {
    let mut n = [0u8; 16];
    // SAFETY: rdtsc only reads the time stamp counter (x86_64 target).
    let t = unsafe { core::arch::x86_64::_rdtsc() };
    n[..8].copy_from_slice(&t.to_le_bytes());
    n[8..].copy_from_slice(&(!t).rotate_left(17).to_le_bytes());
    n
}

/// The console PIN prompt: digits shown as `*`, Backspace, Enter; Escape skips to the recovery key.
fn prompt(ask: Ask) -> Pin {
    match ask {
        Ask::First => uefi::print("\r\nUltar – PIN: "),
        Ask::Again { left } => {
            let mut t = *b"\r\nPIN falsch / wrong PIN (0 left) - PIN: ";
            if let Some(at) = t.iter().position(|&b| b == b'0') {
                t[at] = b'0' + left.min(9) as u8;
            }
            uefi::print(core::str::from_utf8(&t).unwrap_or("\r\nPIN: "));
        }
    }
    let mut digits = [0u8; PIN_MAX];
    let mut n = 0usize;
    loop {
        let Some((scan, ch)) = uefi::read_key() else {
            return Pin::Skip;
        };
        match (scan, ch) {
            (0x17, _) => {
                uefi::print("\r\n");
                wipe(&mut digits);
                return Pin::Skip;
            }
            (_, 13) | (_, 10) => {
                uefi::print("\r\n");
                return Pin::Typed(digits, n);
            }
            (_, 8) if n > 0 => {
                n -= 1;
                digits[n] = 0;
                uefi::print("\u{8} \u{8}");
            }
            (_, c) if (b'0' as u16..=b'9' as u16).contains(&c) && n < PIN_MAX => {
                digits[n] = c as u8;
                n += 1;
                uefi::print("*");
            }
            _ => {}
        }
    }
}

/// Step 1–4 of `ultar_loader::seal` for this start.
pub fn run(disk: &mut BootDisk, parts: &Parts, block: &mut [u8]) -> Sealed {
    let enrol = take_enrol(disk, parts, block);
    let Some(tcg) = firmware::measuring_tpm() else {
        if enrol.is_some() {
            uefi::print(
                "Ultar: kein TPM – Schlüssel nicht versiegelt / no TPM – key not sealed\r\n",
            );
        }
        return Sealed::NONE;
    };
    let mut tpm = Fw(tcg);
    let mut out = Sealed::NONE;
    if let Some(e) = enrol {
        match seal::enrol(&mut tpm, &e, &nonce()) {
            Ok(()) => {
                // the user chose the PIN just now: this start opens without asking
                out.state = State::Key;
                out.payload = e.payload;
                uefi::print(
                    "Ultar: Datenschlüssel im TPM versiegelt / data key sealed in the TPM\r\n",
                );
                // and nothing later in this start reads the index again
                let mut scratch = [0u8; PAYLOAD_LEN];
                let mut pin = [0u8; PIN_MAX];
                pin[..e.pin().len()].copy_from_slice(e.pin());
                let n = e.pin().len();
                let mut once = Some(Pin::Typed(pin, n));
                let _ = seal::unseal(
                    &mut tpm,
                    &nonce(),
                    &mut |_| once.take().unwrap_or(Pin::Skip),
                    &mut scratch,
                );
                wipe(&mut scratch);
                wipe(&mut pin);
            }
            Err(_) => {
                out.state = State::Failed;
                uefi::print("Ultar: TPM-Versiegelung fehlgeschlagen / TPM sealing failed\r\n");
            }
        }
        return out;
    }
    let mut payload = [0u8; PAYLOAD_LEN];
    out.state = seal::unseal(&mut tpm, &nonce(), &mut prompt, &mut payload);
    match out.state {
        State::Key => out.payload = payload,
        State::Changed => uefi::print(
            "Ultar: Startkette geändert – Wiederherstellungsschlüssel nötig / start chain changed – recovery key needed\r\n",
        ),
        State::Locked => uefi::print("Ultar: TPM gesperrt (zu viele falsche PINs) / TPM locked out\r\n"),
        State::WrongPin => uefi::print("Ultar: PIN nicht angenommen / PIN not accepted\r\n"),
        State::Failed => uefi::print("Ultar: TPM-Fehler / TPM error\r\n"),
        State::None => {}
    }
    wipe(&mut payload);
    out
}

/// The handoff installed on a loaded kernel image; removed and overwritten on drop (the kernel
/// copies it before ExitBootServices).
pub struct Handoff {
    child: Handle,
    pages: Pages,
}

impl Handoff {
    /// Installs `sealed` on `child`; with a key, asks the firmware to clear memory after an
    /// unclean reset (MOR).
    pub fn give(sealed: &Sealed, child: Handle) -> Option<Handoff> {
        if sealed.state == State::None {
            return None;
        }
        let mut pages = Pages::new(HANDOFF_LEN)?;
        let mut rec = [0u8; HANDOFF_LEN];
        handoff_encode(sealed.state, &sealed.payload, &mut rec);
        pages.bytes()[..HANDOFF_LEN].copy_from_slice(&rec);
        wipe(&mut rec);
        if sealed.state == State::Key && !firmware::request_memory_overwrite() {
            uefi::print("Ultar: MOR nicht gesetzt / memory overwrite request not set\r\n");
        }
        let iface = pages.bytes().as_mut_ptr() as *mut c_void;
        if !uefi::install_protocol(child, &GUID, iface) {
            wipe(pages.bytes());
            return None;
        }
        Some(Handoff { child, pages })
    }
}

impl Drop for Handoff {
    fn drop(&mut self) {
        let iface = self.pages.bytes().as_mut_ptr() as *mut c_void;
        uefi::uninstall_protocol(self.child, &GUID, iface);
        wipe(self.pages.bytes());
    }
}
