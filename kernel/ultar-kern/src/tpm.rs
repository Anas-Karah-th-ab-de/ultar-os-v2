//! TPM 2.0 at the end of a run: `TPM2_Shutdown(TPM_SU_CLEAR)` before the machine is switched off or
//! restarted (OFFEN-PLAN 7.25). Without it every power-off is "not orderly" for the TPM, and a TPM by the
//! reference counts one failed try at the next start once a dictionary-protected authorization ran since the
//! last orderly end – here the PIN of the sealed data key (VS-1): ordinary starts would lock the PIN.
//!
//! The kernel speaks to the TPM only for this one command, at locality 0, through the interface the
//! firmware's ACPI table `TPM2` names: the FIFO interface (TIS / PTP FIFO, start method 6; QEMU `tpm-tis`)
//! or the command response buffer (CRB, start method 7 or 8; Intel PTT, QEMU `tpm-crb`). Only when the
//! firmware offered a TPM to the loader (`crypt::tpm_present`). Not after a kernel stop: the restart of
//! `panik` leaves the TPM alone (its state is unknown; that start counts as not orderly, as a power cut).
//!
//! Registers: TCG PC Client Platform TPM Profile (PTP) Specification for TPM 2.0, sections 6.3 (FIFO) and
//! 6.4 (CRB); the command: TPM 2.0 Library Part 3, 9.4 (`TPM2_Shutdown`, code 0x145).

use core::sync::atomic::{AtomicU64, AtomicU8, Ordering};

/// The interface found at start: 0 none, 1 FIFO, 2 CRB.
static ART: AtomicU8 = AtomicU8::new(0);
/// FIFO: register base of locality 0. CRB: the control area.
static BASIS: AtomicU64 = AtomicU64::new(0);

const FIFO: u8 = 1;
const CRB: u8 = 2;
/// TPM_ST_NO_SESSIONS, size 12, TPM_CC_Shutdown, TPM_SU_CLEAR
const SHUTDOWN: [u8; 12] = [0x80, 0x01, 0, 0, 0, 12, 0, 0, 0x01, 0x45, 0, 0];
/// Longest wait for one step (the PTP's TIMEOUT_B is 2 s; a shutdown is answered at once).
const FRIST_US: u64 = 2_000_000;

/// One 32-bit register of the TPM's MMIO page.
fn r32(a: u64) -> u32 {
    // SAFETY: `a` lies in the TPM's register page (FIFO base or CRB control area, both from the ACPI table
    // `TPM2`) or in the CRB command/response buffer the control area names; all below 4 GiB (checked) in the
    // kernel's identity mapping, where the firmware's MTRRs keep the device hole uncached.
    unsafe { core::ptr::read_volatile(a as *const u32) }
}
fn w32(a: u64, v: u32) {
    // SAFETY: as for `r32`; the callers write only the registers named in the PTP for this step.
    unsafe { core::ptr::write_volatile(a as *mut u32, v) }
}
fn r8(a: u64) -> u8 {
    // SAFETY: as for `r32` (FIFO registers are byte registers).
    unsafe { core::ptr::read_volatile(a as *const u8) }
}
fn w8(a: u64, v: u8) {
    // SAFETY: as for `w32`.
    unsafe { core::ptr::write_volatile(a as *mut u8, v) }
}

/// Waits until `ok()` holds, at most `FRIST_US`.
fn warte(mut ok: impl FnMut() -> bool) -> bool {
    let mut t = 0;
    while !ok() {
        if t >= FRIST_US {
            return false;
        }
        crate::arch::sleep_us(50);
        t += 50;
    }
    true
}

/// At start, after `power::init`: finds the TPM's interface in the ACPI table `TPM2`.
pub fn init(rsdp: u64) {
    crate::efi::idkey::melden();
    if !crate::crypt::tpm_present() {
        return;
    }
    // SAFETY: `rsdp` is the firmware's RSDP (`efi::Boot::rsdp`), as `acpi::find_table` requires.
    let Some(t) = (unsafe { crate::acpi::find_table(rsdp, b"TPM2") }) else {
        crate::kprintln!("[tpm] firmware has a TPM, but no ACPI table TPM2 - no TPM2_Shutdown at power-off");
        return;
    };
    // SAFETY: the table lies in identity-mapped firmware memory; its length is at offset 4.
    if unsafe { core::ptr::read_unaligned((t + 4) as *const u32) } < 52 {
        return;
    }
    // SAFETY: as above; the header gives at least 52 bytes (control area at 40, start method at 48).
    let (ctrl, method) = unsafe { (core::ptr::read_unaligned((t + 40) as *const u64), core::ptr::read_unaligned((t + 48) as *const u32)) };
    let (art, basis) = match method {
        // FIFO: the control area field is 0 or reserved; locality 0 is at the fixed address of the PTP
        6 => (FIFO, 0xFED4_0000),
        7 | 8 if ctrl != 0 && ctrl < 1 << 32 => (CRB, ctrl),
        _ => {
            crate::kprintln!("[tpm] start method {method} (control area {ctrl:#x}) not supported - no TPM2_Shutdown at power-off");
            return;
        }
    };
    crate::paging::map_identity(basis & !0xfff, (basis & !0xfff) + 0x1000, true);
    BASIS.store(basis, Ordering::Relaxed);
    ART.store(art, Ordering::Relaxed);
    crate::kprintln!("[tpm] {} at {basis:#x}: TPM2_Shutdown at power-off and restart", if art == FIFO { "fifo" } else { "crb" });
}

/// Before power-off and restart (`power::vorbereiten`, interrupts off): `TPM2_Shutdown(TPM_SU_CLEAR)`.
pub fn herunterfahren() {
    if crate::panik::aktiv() {
        return;
    }
    let basis = BASIS.load(Ordering::Relaxed);
    let ok = match ART.load(Ordering::Relaxed) {
        FIFO => fifo(basis),
        CRB => crb(basis),
        _ => return,
    };
    crate::kprintln!("[tpm] TPM2_Shutdown(CLEAR) {}", if ok { "ok" } else { "failed" });
}

/// The answer's response code (bytes 6..10, big endian): 0 = TPM_RC_SUCCESS; TPM_RC_INITIALIZE (0x100)
/// would mean no startup ran - nothing to end either.
fn erfolg(head: &[u8; 10]) -> bool {
    matches!(u32::from_be_bytes([head[6], head[7], head[8], head[9]]), 0 | 0x100)
}

/// FIFO interface, locality 0 (PTP 6.3): request the locality, command ready, bytes into the FIFO, go,
/// read the answer's head, ready again, give the locality back.
fn fifo(b: u64) -> bool {
    const ACCESS: u64 = 0x00;
    const STS: u64 = 0x18;
    const DATA: u64 = 0x24;
    const VALID: u8 = 0x80;
    const READY: u8 = 0x40;
    const GO: u8 = 0x20;
    const AVAIL: u8 = 0x10;
    w8(b + ACCESS, 0x02); // requestUse
    if !warte(|| r8(b + ACCESS) & 0xa0 == 0xa0) {
        return false;
    }
    w8(b + STS, READY);
    let ok = warte(|| r8(b + STS) & READY != 0) && {
        for &byte in SHUTDOWN.iter() {
            w8(b + DATA, byte);
        }
        w8(b + STS, GO);
        warte(|| r8(b + STS) & (VALID | AVAIL) == VALID | AVAIL)
    } && {
        let mut head = [0u8; 10];
        head.iter_mut().for_each(|h| *h = r8(b + DATA));
        erfolg(&head)
    };
    w8(b + STS, READY);
    w8(b + ACCESS, 0x20); // activeLocality: give it back
    ok
}

/// CRB interface, locality 0 (PTP 6.4): request the locality, command ready, command into the buffer,
/// start, wait, read the answer's head, idle again, give the locality back.
fn crb(ca: u64) -> bool {
    let regs = ca & !0xfff;
    const LOC_STATE: u64 = 0x00;
    const LOC_CTRL: u64 = 0x08;
    const REQ: u64 = 0x00;
    const START: u64 = 0x0c; // CRB_CTRL_START = locality base + 0x4c = control area + 0x0c
    w32(regs + LOC_CTRL, 1); // requestAccess
    if !warte(|| r32(regs + LOC_STATE) & 0x82 == 0x82) {
        return false;
    }
    let cmd = (r32(ca + 0x1c) as u64) | (r32(ca + 0x20) as u64) << 32;
    let rsp = (r32(ca + 0x28) as u64) | (r32(ca + 0x2c) as u64) << 32;
    let ok = cmd != 0
        && rsp != 0
        && cmd < 1 << 32
        && rsp < 1 << 32
        && {
            w32(ca + REQ, 1); // cmdReady
            warte(|| r32(ca + REQ) & 1 == 0)
        }
        && {
            for (i, &byte) in SHUTDOWN.iter().enumerate() {
                w8(cmd + i as u64, byte);
            }
            w32(ca + START, 1);
            warte(|| r32(ca + START) & 1 == 0)
        }
        && {
            let mut head = [0u8; 10];
            head.iter_mut().enumerate().for_each(|(i, h)| *h = r8(rsp + i as u64));
            erfolg(&head)
        };
    w32(ca + REQ, 2); // goIdle
    w32(regs + LOC_CTRL, 2); // relinquish
    ok
}
