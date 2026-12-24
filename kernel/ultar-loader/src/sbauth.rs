//! `sb-auth`: a test program that hands signed key updates to the firmware (OFFEN-PLAN 7.26,
//! `tools/kern-test/secureboot.py` part `sb_auth`).
//!
//! The Secure Boot variables of the other tests are written into the variable store from outside
//! (`virt-fw-vars`), which checks no signature. This program does what an enrolment or a revocation
//! on a device does: `SetVariable` with the content of an `.auth` file, and it prints what the
//! firmware answered. `\EFI\ULTAR\AUTH.TXT` has one line per update: `<variable> <attributes, hex>
//! <file in \EFI\ULTAR>`. Under Secure Boot the firmware starts it only when it is signed by `db`.
//! Never part of a system: built only with the feature `probe`.
#![no_std]
#![no_main]
#![allow(dead_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

#[path = "uefi.rs"]
mod uefi;

use core::ffi::c_void;
use uefi::{Guid, Handle, Status, SystemTable, LOADED_IMAGE, LOAD_ERROR, NOT_FOUND};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    uefi::reset()
}

/// `EFI_GLOBAL_VARIABLE`: `PK`, `KEK`.
const GLOBAL: Guid = Guid(
    0x8be4df61,
    0x93ca,
    0x11d2,
    [0xaa, 0x0d, 0x00, 0xe0, 0x98, 0x03, 0x2b, 0x8c],
);
/// `EFI_IMAGE_SECURITY_DATABASE_GUID`: `db`, `dbx`.
const DATABASE: Guid = Guid(
    0xd719b2cb,
    0x3d3a,
    0x4596,
    [0xa3, 0xbc, 0xda, 0xd0, 0x0e, 0x67, 0x65, 0x6f],
);
const RT_SET_VARIABLE: usize = 8;
type SetVariable = extern "efiapi" fn(*const u16, *const Guid, u32, usize, *const c_void) -> Status;

fn set(name: &str, attrs: u32, data: &[u8]) -> Status {
    let mut wide = [0u16; 8];
    for (dst, unit) in wide[..7].iter_mut().zip(name.encode_utf16()) {
        *dst = unit;
    }
    let vendor = if matches!(name, "PK" | "KEK") {
        &GLOBAL
    } else {
        &DATABASE
    };
    // SAFETY: SetVariable per UEFI 2.10 §8.2; the name is 0-terminated, `data` holds `len` bytes.
    let sv: SetVariable = unsafe { core::mem::transmute(uefi::runtime_fn(RT_SET_VARIABLE)) };
    sv(
        wide.as_ptr(),
        vendor,
        attrs,
        data.len(),
        data.as_ptr().cast(),
    )
}

/// `SB-AUTH: <file> <text>` as one line.
fn say(file: &str, text: &str) {
    let mut buf = [0u8; 160];
    let mut n = 0;
    for part in ["SB-AUTH: ", file, " ", text, "\r\n"] {
        for &b in part.as_bytes() {
            if let Some(dst) = buf.get_mut(n) {
                *dst = b;
                n += 1;
            }
        }
    }
    uefi::print(core::str::from_utf8(&buf[..n]).unwrap_or("SB-AUTH: ?"));
}

fn hex(v: usize, out: &mut [u8; 16]) -> &str {
    for (i, b) in out.iter_mut().enumerate() {
        *b = b"0123456789abcdef"[(v >> (60 - 4 * i)) & 15];
    }
    core::str::from_utf8(out).unwrap_or("?")
}

fn update(esp: Handle, line: &str) {
    let mut words = line.split_whitespace();
    let (Some(name), Some(attrs), Some(file)) = (words.next(), words.next(), words.next()) else {
        return say(line, "line not understood");
    };
    let mut path = [0u8; 64];
    let mut n = 0;
    for &b in b"\\EFI\\ULTAR\\".iter().chain(file.as_bytes()) {
        if let Some(dst) = path.get_mut(n) {
            *dst = b;
            n += 1;
        }
    }
    let path = core::str::from_utf8(&path[..n]).unwrap_or("");
    let Ok((mut data, len)) = uefi::read_file(esp, path, 64 << 10) else {
        return say(file, "not readable");
    };
    let Ok(attrs) = u32::from_str_radix(attrs, 16) else {
        return say(file, "attributes not understood");
    };
    let mut digits = [0u8; 16];
    say(file, hex(set(name, attrs, &data.bytes()[..len]), &mut digits));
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
    uefi::print("\r\n");
    let Ok((mut list, len)) = uefi::read_file(esp, "\\EFI\\ULTAR\\AUTH.TXT", 4096) else {
        say("AUTH.TXT", "not readable");
        return NOT_FOUND;
    };
    for line in core::str::from_utf8(&list.bytes()[..len])
        .unwrap_or("")
        .lines()
    {
        update(esp, line);
    }
    say("all", "done");
    0
}
