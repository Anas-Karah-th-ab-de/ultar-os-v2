//! `tpm-probe`: a test program of the TPM measurement (OFFEN-PLAN P3.1, `tools/kern-test/secureboot.py`).
//!
//! The loader starts it in place of a slot kernel (signed like one). It prints, on the firmware
//! console: PCR 9 (SHA-256 bank, read with `TPM2_PCR_Read` through `EFI_TCG2_PROTOCOL.SubmitCommand`)
//! and every event of the TPM event log in PCR 9 (type, SHA-256 digest, event text with `_` for a
//! space and `.` for other bytes that are not printable), then
//! `TPM-PROBE: END`. Never part of a system: built only with the feature `probe`.
#![no_std]
#![no_main]
#![allow(dead_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

#[path = "firmware.rs"]
mod firmware;
#[path = "uefi.rs"]
mod uefi;

use firmware::{Tcg2, PCR_IMAGE};
use uefi::{Handle, Status, SystemTable};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    uefi::reset()
}

/// A line buffer for the console.
struct Line {
    buf: [u8; 400],
    n: usize,
}

impl Line {
    fn new() -> Self {
        Self {
            buf: [0; 400],
            n: 0,
        }
    }
    fn text(&mut self, s: &str) -> &mut Self {
        for &b in s.as_bytes() {
            self.byte(b);
        }
        self
    }
    fn byte(&mut self, b: u8) {
        if let Some(dst) = self.buf.get_mut(self.n) {
            *dst = b;
            self.n += 1;
        }
    }
    fn hex(&mut self, bytes: &[u8]) -> &mut Self {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        for &b in bytes {
            self.byte(DIGITS[usize::from(b >> 4)]);
            self.byte(DIGITS[usize::from(b & 15)]);
        }
        self
    }
    fn print(&mut self) {
        self.text("\r\n");
        uefi::print(core::str::from_utf8(&self.buf[..self.n]).unwrap_or("TPM-PROBE: ?\r\n"));
        self.n = 0;
    }
}

/// PCR `pcr` of the SHA-256 bank.
fn pcr_read(tcg: *mut Tcg2, pcr: u32) -> Option<[u8; 32]> {
    let mut cmd = [0u8; 20];
    cmd[0..2].copy_from_slice(&0x8001u16.to_be_bytes()); // TPM_ST_NO_SESSIONS
    cmd[2..6].copy_from_slice(&20u32.to_be_bytes());
    cmd[6..10].copy_from_slice(&0x17Eu32.to_be_bytes()); // TPM_CC_PCR_Read
    cmd[10..14].copy_from_slice(&1u32.to_be_bytes());
    cmd[14..16].copy_from_slice(&0x000Bu16.to_be_bytes()); // TPM_ALG_SHA256
    cmd[16] = 3;
    cmd[17 + (pcr / 8) as usize] = 1 << (pcr % 8);
    let mut out = [0u8; 128];
    // SAFETY: `tcg` is the firmware's TCG2 protocol; `cmd` and `out` hold the sizes passed.
    let status = unsafe { ((*tcg).submit_command)(tcg, 20, cmd.as_ptr(), 128, out.as_mut_ptr()) };
    // header 10, update counter 4, selection 10, digest count 4, size 2, digest 32
    if status != 0 || out[6..10] != [0; 4] || out[28..30] != [0, 32] {
        return None;
    }
    let mut d = [0u8; 32];
    d.copy_from_slice(&out[30..62]);
    Some(d)
}

fn digest_len(alg: u16) -> Option<usize> {
    match alg {
        0x0004 => Some(20),
        0x000B | 0x0012 => Some(32),
        0x000C => Some(48),
        0x000D => Some(64),
        _ => None,
    }
}

fn u32_at(at: u64) -> u32 {
    // SAFETY: `at` lies inside the firmware's event log (checked by the caller's walk bounds).
    unsafe { core::ptr::read_unaligned(at as *const u32) }
}

fn u16_at(at: u64) -> u16 {
    // SAFETY: as `u32_at`.
    unsafe { core::ptr::read_unaligned(at as *const u16) }
}

fn bytes_at<'a>(at: u64, len: usize) -> &'a [u8] {
    // SAFETY: as `u32_at`; the log stays in memory during boot services.
    unsafe { core::slice::from_raw_parts(at as *const u8, len) }
}

/// Prints one crypto-agile event at `at` when it is in `pcr`; returns the next event's address.
fn event(at: u64, pcr: u32, line: &mut Line) -> Option<u64> {
    let (index, kind, count) = (u32_at(at), u32_at(at + 4), u32_at(at + 8));
    let mut p = at + 12;
    let mut sha256 = None;
    for _ in 0..count.min(8) {
        let alg = u16_at(p);
        let len = digest_len(alg)?;
        if alg == 0x000B {
            sha256 = Some(p + 2);
        }
        p += 2 + len as u64;
    }
    let size = u32_at(p) as usize;
    if index == pcr {
        line.text("TPM-PROBE event pcr=")
            .hex(&index.to_be_bytes())
            .text(" type=")
            .hex(&kind.to_be_bytes())
            .text(" sha256=");
        if let Some(d) = sha256 {
            line.hex(bytes_at(d, 32));
        }
        line.text(" data=");
        for &b in bytes_at(p + 4, size.min(ultar_loader::measure::MAX)) {
            line.byte(match b {
                b' ' => b'_',
                b if b.is_ascii_graphic() => b,
                _ => b'.',
            });
        }
        line.print();
    }
    Some(p + 4 + size as u64)
}

/// Walks the TCG 2 event log and prints the events of `pcr`.
fn events(tcg: *mut Tcg2, pcr: u32, line: &mut Line) {
    let (mut first, mut last, mut truncated) = (0u64, 0u64, 0u8);
    // SAFETY: `tcg` is the firmware's TCG2 protocol; format 2 = EFI_TCG2_EVENT_LOG_FORMAT_TCG_2.
    let status = unsafe { ((*tcg).get_event_log)(tcg, 2, &mut first, &mut last, &mut truncated) };
    if status != 0 || first == 0 {
        line.text("TPM-PROBE: no event log").print();
        return;
    }
    // the first entry is the TCG_PCR_EVENT of the Spec ID (SHA-1 format): 32 bytes + its data
    let mut at = first + 32 + u64::from(u32_at(first + 28));
    let mut n = 0;
    while at <= last && n < 4096 {
        match event(at, pcr, line) {
            Some(next) => at = next,
            None => break,
        }
        n += 1;
    }
    line.text("TPM-PROBE events walked=");
    line.hex(&(n as u32).to_be_bytes());
    line.text(if truncated != 0 { " truncated" } else { "" });
    line.print();
}

/// Firmware entry point.
#[no_mangle]
pub extern "efiapi" fn efi_main(_image: Handle, st: *mut SystemTable) -> Status {
    uefi::init(st);
    let mut line = Line::new();
    match firmware::tcg2() {
        None => {
            line.text("TPM-PROBE: no TPM").print();
        }
        Some(tcg) => {
            match pcr_read(tcg, PCR_IMAGE) {
                Some(d) => line.text("TPM-PROBE pcr9-sha256=").hex(&d).print(),
                None => line.text("TPM-PROBE: PCR read failed").print(),
            }
            events(tcg, PCR_IMAGE, &mut line);
        }
    }
    line.text("TPM-PROBE: END").print();
    uefi::stall(2_000_000);
    0
}
