//! `tpm-fault`: a test program of the fail-closed TPM measurement (B-09, `tools/kern-test/secureboot.py`).
//!
//! Started by the firmware in place of the loader (`\EFI\BOOT\BOOTX64.EFI`, db-signed like it), it
//! changes the firmware's own `EFI_TCG2_PROTOCOL` as a failing TPM or firmware would, then loads and
//! starts the real loader from `\EFI\ULTAR\LOADER.EFI` – so the loader under test is the unchanged
//! one. What it changes stands in `\EFI\ULTAR\FAULT.TXT`:
//!
//! * `fail <prefix>`: `HashLogExtendEvent` answers `EFI_DEVICE_ERROR` (nothing extended, nothing
//!   logged) for every event whose text begins with `<prefix>`; the others go to the firmware.
//! * `full <prefix>`: as `fail`, but extends through the firmware and then answers `EFI_VOLUME_FULL`
//!   (PCR extended, log said to be full).
//! * `absent`: `GetCapability` reports no TPM present and `HashLogExtendEvent` fails every event –
//!   firmware that installs the protocol with the TPM switched off.
//!
//! It prints `TPM-FAULT: <the file's text>` first. Never part of a system: built only with the
//! feature `probe`.
#![no_std]
#![no_main]
#![allow(dead_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

#[path = "blockio.rs"]
mod blockio;
#[path = "firmware.rs"]
mod firmware;
#[path = "uefi.rs"]
mod uefi;

use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use firmware::Tcg2;
use uefi::{Handle, Status, SystemTable, LOADED_IMAGE, LOAD_ERROR, NOT_FOUND};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    uefi::reset()
}

const DEVICE_ERROR: Status = (1 << 63) | 7;
const VOLUME_FULL: Status = (1 << 63) | 11;

type Extend = extern "efiapi" fn(*mut Tcg2, u64, u64, u64, *const u8) -> Status;

/// The firmware's `HashLogExtendEvent`.
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// 0 = fail, 1 = full.
static MODE: AtomicU8 = AtomicU8::new(0);
static PREFIX_LEN: AtomicUsize = AtomicUsize::new(0);
static PREFIX: [AtomicU8; 48] = [const { AtomicU8::new(0) }; 48];

/// The event text of an `EFI_TCG2_EVENT` (Size u32, 14-byte header, then the event data).
fn event_text<'a>(ev: *const u8) -> &'a [u8] {
    // SAFETY: the caller of HashLogExtendEvent passes a complete EFI_TCG2_EVENT; its first field is
    // its size, the event data follows the 18 bytes of size and header.
    unsafe {
        let size = core::ptr::read_unaligned(ev as *const u32) as usize;
        core::slice::from_raw_parts(ev.add(18), size.saturating_sub(18))
    }
}

fn matches(text: &[u8]) -> bool {
    let n = PREFIX_LEN.load(Ordering::Relaxed);
    text.len() >= n
        && PREFIX[..n]
            .iter()
            .zip(text)
            .all(|(p, &b)| p.load(Ordering::Relaxed) == b)
}

fn original() -> Extend {
    // SAFETY: ORIGINAL holds the firmware's HashLogExtendEvent, stored before the hook was set.
    unsafe { core::mem::transmute::<usize, Extend>(ORIGINAL.load(Ordering::Relaxed)) }
}

extern "efiapi" fn faulty(
    tcg: *mut Tcg2,
    flags: u64,
    addr: u64,
    len: u64,
    ev: *const u8,
) -> Status {
    if !matches(event_text(ev)) {
        return original()(tcg, flags, addr, len, ev);
    }
    if MODE.load(Ordering::Relaxed) == 1 {
        let status = original()(tcg, flags, addr, len, ev);
        return if status == 0 { VOLUME_FULL } else { status };
    }
    DEVICE_ERROR
}

extern "efiapi" fn no_extend(_: *mut Tcg2, _: u64, _: u64, _: u64, _: *const u8) -> Status {
    DEVICE_ERROR
}

extern "efiapi" fn no_tpm(_: *mut Tcg2, caps: *mut u8) -> Status {
    // EFI_TCG2_BOOT_SERVICE_CAPABILITY 1.1, TPMPresentFlag (offset 16) = 0
    // SAFETY: the caller hands a buffer of the size in its first byte (36 for the loader).
    unsafe {
        let size = usize::from(*caps).min(36);
        core::ptr::write_bytes(caps.add(1), 0, size.saturating_sub(1));
        *caps.add(1) = 1;
        *caps.add(2) = 1;
    }
    0
}

/// Firmware device path = `base` + a file path node `file` + end node, in `out` (as the loader's).
fn file_path<'a>(base: &[u8], file: &str, out: &'a mut [u8; 1024]) -> Option<&'a [u8]> {
    let units = file.encode_utf16().count() + 1;
    let node = 4 + 2 * units;
    let end = base.len() + node;
    if end + 4 > out.len() {
        return None;
    }
    out[..base.len()].copy_from_slice(base);
    out[base.len()..base.len() + 4].copy_from_slice(&[4, 4, node as u8, (node >> 8) as u8]);
    for (i, unit) in file.encode_utf16().chain(core::iter::once(0)).enumerate() {
        let at = base.len() + 4 + 2 * i;
        out[at..at + 2].copy_from_slice(&unit.to_le_bytes());
    }
    out[end..end + 4].copy_from_slice(&[0x7F, 0xFF, 4, 0]);
    Some(&out[..end + 4])
}

fn say(parts: &[&str]) {
    let mut buf = [0u8; 160];
    let mut n = 0;
    for p in parts {
        for &b in p.as_bytes() {
            if let Some(dst) = buf.get_mut(n) {
                *dst = b;
                n += 1;
            }
        }
    }
    uefi::print(core::str::from_utf8(&buf[..n]).unwrap_or("TPM-FAULT"));
}

/// Sets the hooks the file `text` asks for.
fn hook(text: &str) -> bool {
    let Some(tcg) = firmware::tcg2() else {
        say(&["\r\nTPM-FAULT: no TCG2 protocol\r\n"]);
        return false;
    };
    let (mode, prefix) = text.split_once(' ').unwrap_or((text, ""));
    // SAFETY: `tcg` is the firmware's TCG2 protocol in boot services memory; this test program
    // replaces two of its function pointers before anything else uses them.
    unsafe {
        match mode {
            "absent" => {
                (*tcg).get_capability = no_tpm;
                (*tcg).hash_log_extend_event = no_extend;
            }
            "fail" | "full" => {
                let p = prefix.as_bytes();
                let n = p.len().min(PREFIX.len());
                for (dst, &b) in PREFIX.iter().zip(&p[..n]) {
                    dst.store(b, Ordering::Relaxed);
                }
                PREFIX_LEN.store(n, Ordering::Relaxed);
                MODE.store(u8::from(mode == "full"), Ordering::Relaxed);
                ORIGINAL.store((*tcg).hash_log_extend_event as usize, Ordering::Relaxed);
                (*tcg).hash_log_extend_event = faulty;
            }
            _ => return false,
        }
    }
    true
}

/// Firmware entry point.
#[no_mangle]
pub extern "efiapi" fn efi_main(image: Handle, st: *mut SystemTable) -> Status {
    uefi::init(st);
    let own = uefi::protocol(image, &LOADED_IMAGE) as *const uefi::LoadedImage;
    if own.is_null() {
        return LOAD_ERROR;
    }
    // SAFETY: the firmware's loaded image protocol of this program.
    let esp = unsafe { (*own).device };
    let Ok((mut cfg, len)) = uefi::read_file(esp, "\\EFI\\ULTAR\\FAULT.TXT", 4096) else {
        say(&["\r\nTPM-FAULT: no FAULT.TXT\r\n"]);
        return NOT_FOUND;
    };
    let text = core::str::from_utf8(&cfg.bytes()[..len])
        .unwrap_or("")
        .trim();
    say(&["\r\nTPM-FAULT: ", text, "\r\n"]);
    if !hook(text) {
        say(&["\r\nTPM-FAULT: not set\r\n"]);
    }
    const LOADER: &str = "\\EFI\\ULTAR\\LOADER.EFI";
    let Ok((mut pages, n)) = uefi::read_file(esp, LOADER, 4 << 20) else {
        say(&["\r\nTPM-FAULT: no LOADER.EFI\r\n"]);
        return NOT_FOUND;
    };
    let mut buf = [0u8; 1024];
    let Some(path) = blockio::path_bytes(esp).and_then(|b| file_path(b, LOADER, &mut buf)) else {
        return LOAD_ERROR;
    };
    match uefi::load_image(image, path.as_ptr(), &pages.bytes()[..n]) {
        Ok(child) => uefi::start_image(child),
        Err(status) => {
            say(&["\r\nTPM-FAULT: LoadImage of LOADER.EFI refused\r\n"]);
            status
        }
    }
}
