//! The loader's rollback floor as an installation medium finds it (OFFEN-PLAN 7.35 l). The medium starts this kernel
//! without the loader, and the floor's variable can only be read before ExitBootServices: read here, with the
//! loader's own rules (`ultar_loader::{floor, anchor, tpm}`), nothing is written. The installer reads it at
//! `/sys/kernel/ultar/floor` and refuses a medium below it before it erases anything – the loader would refuse the
//! installed kernel afterwards.

use super::{bs, Guid, Status, SystemTable, BS_LOCATE_PROTOCOL, RT_GET_VARIABLE};
use alloc::string::{String, ToString};
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use ultar_loader::anchor::{decide, Index, Tpm, Var};
use ultar_loader::floor::{interpret, Floor, Read, NAME, VENDOR};
use ultar_loader::tpm::{self, Kind, Seen, BASE, COUNTER};

/// The floor in force, valid when [`KNOWN`] is set.
static FLOOR: AtomicU64 = AtomicU64::new(0);
static KNOWN: AtomicBool = AtomicBool::new(false);

const TCG2: Guid = Guid(0x607f766c, 0x7455, 0x42be, [0x93, 0x0b, 0xe4, 0xd7, 0x6d, 0xb2, 0x72, 0x0f]);
/// `EFI_NOT_FOUND`.
const NOT_FOUND: Status = 1 << 63 | 14;

/// `EFI_TCG2_PROTOCOL` up to `SubmitCommand` (TCG EFI Protocol Specification 2.0 §6).
#[repr(C)]
struct Tcg2 {
    before: [usize; 3],
    submit: extern "efiapi" fn(*mut Tcg2, u32, *const u8, u32, *mut u8) -> Status,
}

/// Contents of `/sys/kernel/ultar/floor`: the number, or `none` (no medium's start, or not readable).
pub fn text() -> String {
    if KNOWN.load(Ordering::Relaxed) {
        FLOOR.load(Ordering::Relaxed).to_string()
    } else {
        String::from("none")
    }
}

/// Reads the floor when this kernel was started from an installation medium.
///
/// # Safety
/// Firmware phase; `st` as the firmware passed it.
// SAFETY: (contract) see `# Safety`; the protocol pointer is checked for null before use.
pub(super) unsafe fn firmware_phase(st: *mut SystemTable) {
    if !super::VOM_INSTALLER.load(Ordering::Relaxed) {
        return;
    }
    let mut buf = [0u8; 64];
    let var = Var::of(interpret(variable(st, &mut buf)));
    let locate: extern "efiapi" fn(*const Guid, *mut c_void, *mut *mut c_void) -> Status = core::mem::transmute(bs(st, BS_LOCATE_PROTOCOL));
    let mut p: *mut c_void = core::ptr::null_mut();
    let state = if locate(&TCG2, core::ptr::null_mut(), &mut p) != 0 || p.is_null() {
        Tpm::Absent
    } else {
        let tcg = p as *mut Tcg2;
        match (index(tcg, COUNTER, Kind::Counter), index(tcg, BASE, Kind::Base)) {
            (Some(counter), Some(base)) => Tpm::Found { counter, base },
            _ => Tpm::Error,
        }
    };
    if let Floor::Known(f) = decide(var, state).floor {
        FLOOR.store(f, Ordering::Relaxed);
        KNOWN.store(true, Ordering::Relaxed);
    }
}

/// The floor's variable.
// SAFETY: (contract) firmware phase, `st` valid; GetVariable per UEFI 2.10 §8.2, the name is 0-terminated and `size`
// is the room in `buf`.
unsafe fn variable<'a>(st: *mut SystemTable, buf: &'a mut [u8]) -> Read<'a> {
    let get: extern "efiapi" fn(*const u16, *const Guid, *mut u32, *mut usize, *mut c_void) -> Status = core::mem::transmute((*(*st).runtime).f[RT_GET_VARIABLE]);
    let mut name = [0u16; 64];
    let guid = Guid(VENDOR.0, VENDOR.1, VENDOR.2, VENDOR.3);
    let (mut attrs, mut size) = (0u32, buf.len());
    match get(super::u16z(NAME, &mut name), &guid, &mut attrs, &mut size, buf.as_mut_ptr() as *mut c_void) {
        0 => Read::Found { attrs, data: &buf[..size.min(buf.len())] },
        NOT_FOUND => Read::NotFound,
        _ => Read::Error,
    }
}

/// The TPM's answer to `cmd` in `out`.
// SAFETY: (contract) firmware phase, `tcg` is the firmware's TCG2 protocol; both sizes are the buffers' own.
unsafe fn submit<'a>(tcg: *mut Tcg2, cmd: tpm::Command, out: &'a mut [u8; 256]) -> Option<&'a [u8]> {
    let c = cmd.bytes();
    if ((*tcg).submit)(tcg, c.len() as u32, c.as_ptr(), out.len() as u32, out.as_mut_ptr()) != 0 {
        return None;
    }
    let n = u32::from_be_bytes([out[2], out[3], out[4], out[5]]) as usize;
    out.get(..n)
}

/// What the TPM holds at `nv`; `None`: no usable answer.
// SAFETY: (contract) as for `submit`.
unsafe fn index(tcg: *mut Tcg2, nv: u32, kind: Kind) -> Option<Index> {
    let mut out = [0u8; 256];
    let public = tpm::parse_read_public(submit(tcg, tpm::read_public(nv), &mut out)?, nv).ok()?;
    match tpm::classify(kind, public) {
        Seen::State(state) => Some(state),
        Seen::ReadValue => tpm::parse_read(submit(tcg, tpm::read(nv), &mut out)?).ok().map(Index::Value),
    }
}

/// The firmware's TPM for the commands of `ultar_loader::idkey`, while boot services are valid.
pub(super) struct FirmwareTpm(*mut Tcg2);

/// The firmware's TPM; `None`: it has none.
///
/// # Safety
/// Firmware phase; `st` as the firmware passed it. The answer is valid until ExitBootServices.
// SAFETY: (contract) see `# Safety`; LocateProtocol per UEFI 2.10 §7.3.16, its pointer is checked
// for null.
pub(super) unsafe fn firmware_tpm(st: *mut SystemTable) -> Option<FirmwareTpm> {
    let locate: extern "efiapi" fn(*const Guid, *mut c_void, *mut *mut c_void) -> Status =
        core::mem::transmute(bs(st, BS_LOCATE_PROTOCOL));
    let mut p: *mut c_void = core::ptr::null_mut();
    let found = locate(&TCG2, core::ptr::null_mut(), &mut p) == 0 && !p.is_null();
    found.then_some(FirmwareTpm(p as *mut Tcg2))
}

impl ultar_loader::seal::Tpm for FirmwareTpm {
    fn submit(&mut self, cmd: &[u8], out: &mut [u8; ultar_loader::seal::BUF]) -> Option<usize> {
        let (sent, room) = (cmd.len() as u32, out.len() as u32);
        // SAFETY: the protocol pointer comes from `firmware_tpm`, whose caller keeps it to the
        // firmware phase; both sizes are the buffers' own.
        let status =
            unsafe { ((*self.0).submit)(self.0, sent, cmd.as_ptr(), room, out.as_mut_ptr()) };
        let n = u32::from_be_bytes([out[2], out[3], out[4], out[5]]) as usize;
        (status == 0 && (10..=out.len()).contains(&n)).then_some(n)
    }
}
