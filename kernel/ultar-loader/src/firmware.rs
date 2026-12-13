//! The firmware services of the start's trust chain: the rollback floor variables (P3.3,
//! `ultar_loader::floor`, `ultar_loader::rescue`), the TPM measurements of the start (P3.1, B-09:
//! images, slot entry, verity root, load options; `EFI_TCG2_PROTOCOL.HashLogExtendEvent`, TCG PC
//! Client Platform Firmware Profile) and the raw TPM commands of the floor anchor
//! (`SubmitCommand`, `ultar_loader::tpm`).

use core::ffi::c_void;

use crate::uefi::{self, Guid, Status, NOT_FOUND};
use ultar_loader::floor::{self, Found, Read};
use ultar_loader::measure;
use ultar_loader::rescue;

/// Vendor GUID of the loader's variables (`UltarKernelFloor`, `UltarRescueFloor`).
pub const VENDOR: Guid = Guid(
    0x62e253e5,
    0x4fb7,
    0x4346,
    [0x9a, 0x54, 0x50, 0xa1, 0x50, 0x0e, 0x19, 0xd2],
);

const RT_GET_VARIABLE: usize = 6;
const RT_SET_VARIABLE: usize = 8;

type GetVariable =
    extern "efiapi" fn(*const u16, *const Guid, *mut u32, *mut usize, *mut c_void) -> Status;
type SetVariable = extern "efiapi" fn(*const u16, *const Guid, u32, usize, *const c_void) -> Status;

fn var_name(var: &str) -> [u16; 32] {
    let mut name = [0u16; 32];
    for (dst, unit) in name[..31].iter_mut().zip(var.encode_utf16()) {
        *dst = unit;
    }
    name
}

/// Writes the loader's variable `var` (size 0 deletes it).
pub fn set_variable(var: &str, attrs: u32, data: &[u8]) -> Status {
    // SAFETY: SetVariable per UEFI 2.10 §8.2; the name is 0-terminated, `data` holds `len` bytes.
    let sv: SetVariable = unsafe { core::mem::transmute(uefi::runtime_fn(RT_SET_VARIABLE)) };
    let name = var_name(var);
    sv(
        name.as_ptr(),
        &VENDOR,
        attrs,
        data.len(),
        data.as_ptr().cast(),
    )
}

/// `MemoryOverwriteRequestControl` (TCG Platform Reset Attack Mitigation): bit 0 set = the firmware
/// clears the memory at the next start unless the operating system ended cleanly (it clears the bit
/// then). Set once the data key is handed to the kernel (cold-boot attack after a reset).
pub fn request_memory_overwrite() -> bool {
    const MOR: Guid = Guid(
        0xe20939be,
        0x32d4,
        0x41be,
        [0xa1, 0x50, 0x89, 0x7f, 0x85, 0xd4, 0x98, 0x29],
    );
    // SAFETY: SetVariable per UEFI 2.10 §8.2; name 0-terminated, one data byte.
    let sv: SetVariable = unsafe { core::mem::transmute(uefi::runtime_fn(RT_SET_VARIABLE)) };
    let name = var_name("MemoryOverwriteRequestControl");
    // non-volatile, boot services, runtime
    sv(name.as_ptr(), &MOR, 0x7, 1, [1u8].as_ptr().cast()) == 0
}

/// Reads the loader's variable `var` into `buf` (room for whatever is stored there).
pub fn get_variable<'a>(var: &str, buf: &'a mut [u8]) -> Read<'a> {
    // SAFETY: GetVariable per UEFI 2.10 §8.2; `size` is the room in `buf`.
    let gv: GetVariable = unsafe { core::mem::transmute(uefi::runtime_fn(RT_GET_VARIABLE)) };
    let name = var_name(var);
    let (mut attrs, mut size) = (0u32, buf.len());
    let status = gv(
        name.as_ptr(),
        &VENDOR,
        &mut attrs,
        &mut size,
        buf.as_mut_ptr().cast(),
    );
    match status {
        0 => Read::Found {
            attrs,
            data: &buf[..size.min(buf.len())],
        },
        NOT_FOUND => Read::NotFound,
        _ => Read::Error,
    }
}

/// Reads the floor variable (`buf`: room for whatever is stored there). A variable the running
/// system made (runtime attribute) is deleted here, so that [`write_floor`] can create ours.
pub fn read_floor(buf: &mut [u8]) -> Found {
    let read = get_variable(floor::NAME, buf);
    let attrs = match read {
        Read::Found { attrs, .. } => attrs,
        _ => 0,
    };
    let found = floor::interpret(read);
    if found.foreign {
        // size 0 deletes (UEFI 2.10 §8.2: "a size of zero causes the variable to be deleted")
        set_variable(floor::NAME, attrs, &[]);
    }
    found
}

/// Stores the floor `version` (non-volatile, boot services only). `true` when the firmware took it.
pub fn write_floor(version: u64) -> bool {
    set_variable(floor::NAME, floor::ATTRS, &version.to_le_bytes()) == 0
}

/// Reads the rescue floor ([`rescue::NAME`]); a variable made at runtime is deleted, as in [`read_floor`].
pub fn read_rescue_floor() -> rescue::State {
    let mut buf = [0u8; 64];
    let read = get_variable(rescue::NAME, &mut buf);
    let attrs = match read {
        Read::Found { attrs, .. } => attrs,
        _ => 0,
    };
    let (state, foreign) = rescue::interpret(read);
    if foreign {
        set_variable(rescue::NAME, attrs, &[]);
    }
    state
}

/// Stores the rescue floor. `true` when the firmware took it.
pub fn write_rescue_floor(record: &rescue::Record) -> bool {
    set_variable(rescue::NAME, floor::ATTRS, &record.encode()) == 0
}

/// `EFI_TCG2_PROTOCOL`.
pub const TCG2: Guid = Guid(
    0x607f766c,
    0x7455,
    0x42be,
    [0x93, 0x0b, 0xe4, 0xd7, 0x6d, 0xb2, 0x72, 0x0f],
);

/// `EFI_TCG2_PROTOCOL` (TCG EFI Protocol Specification 2.0 §6), the functions used here.
#[repr(C)]
pub struct Tcg2 {
    /// GetCapability(this, EFI_TCG2_BOOT_SERVICE_CAPABILITY).
    pub get_capability: extern "efiapi" fn(*mut Tcg2, *mut u8) -> Status,
    /// GetEventLog(this, format, location, last entry, truncated).
    pub get_event_log: extern "efiapi" fn(*mut Tcg2, u32, *mut u64, *mut u64, *mut u8) -> Status,
    /// HashLogExtendEvent(this, flags, data address, data length, EFI_TCG2_EVENT).
    pub hash_log_extend_event: extern "efiapi" fn(*mut Tcg2, u64, u64, u64, *const u8) -> Status,
    /// SubmitCommand(this, input size, input, output size, output).
    pub submit_command: extern "efiapi" fn(*mut Tcg2, u32, *const u8, u32, *mut u8) -> Status,
}

/// The PCR the loader extends with every image it starts (as boot loaders use 8/9; the firmware
/// itself measures each loaded image into PCR 4 as well).
pub const PCR_IMAGE: u32 = 9;
/// `EV_IPL`: an event of the initial program loader.
pub const EV_IPL: u32 = 0x0D;

/// The firmware's TCG2 protocol, if there is a TPM 2.0.
pub fn tcg2() -> Option<*mut Tcg2> {
    let handle = *uefi::handles(&TCG2).first()?;
    let p = uefi::protocol(handle, &TCG2) as *mut Tcg2;
    (!p.is_null()).then_some(p)
}

/// The TCG2 protocol for measuring: only when the firmware also reports a TPM present
/// (`GetCapability`, `measure::tpm_present`). Some firmware installs the protocol with the TPM
/// switched off in its setup and then fails every measurement; that device has no TPM here, so it
/// does not stop at the fail-closed rule (B-09).
pub fn measuring_tpm() -> Option<*mut Tcg2> {
    let tcg = tcg2()?;
    let mut caps = [0u8; measure::CAPABILITY_LEN];
    caps[0] = measure::CAPABILITY_LEN as u8;
    // SAFETY: `tcg` is the firmware's TCG2 protocol; `caps` holds the size given in its first byte.
    let status = unsafe { ((*tcg).get_capability)(tcg, caps.as_mut_ptr()) };
    measure::tpm_present((status == 0).then_some(&caps)).then_some(tcg)
}

/// Measures `data` into [`PCR_IMAGE`] as an `EV_IPL` event with the event data `event` (an image:
/// `ultar:kernel-a:v7`; the texts of `ultar_loader::measure`, which are their own data). `None`
/// without a TPM ([`measuring_tpm`]); otherwise the firmware's status. The caller decides with
/// `measure::Outcome` (B-09: with a TPM a failed measurement stops that image's start).
pub fn measure(data: &[u8], event: &str) -> Option<Status> {
    let tcg = measuring_tpm()?;
    // EFI_TCG2_EVENT (packed): Size u32, Header { HeaderSize u32 = 14, HeaderVersion u16 = 1,
    // PCRIndex u32, EventType u32 }, Event[]
    let text = event.as_bytes();
    let mut ev = [0u8; 18 + measure::MAX];
    let n = text.len().min(measure::MAX);
    let size = 18 + n;
    ev[0..4].copy_from_slice(&(size as u32).to_le_bytes());
    ev[4..8].copy_from_slice(&14u32.to_le_bytes());
    ev[8..10].copy_from_slice(&1u16.to_le_bytes());
    ev[10..14].copy_from_slice(&PCR_IMAGE.to_le_bytes());
    ev[14..18].copy_from_slice(&EV_IPL.to_le_bytes());
    ev[18..size].copy_from_slice(&text[..n]);
    // SAFETY: `tcg` is the firmware's TCG2 protocol; the data stays valid during the call and `ev`
    // is a complete EFI_TCG2_EVENT of `size` bytes.
    let status = unsafe {
        ((*tcg).hash_log_extend_event)(tcg, 0, data.as_ptr() as u64, data.len() as u64, ev.as_ptr())
    };
    Some(status)
}

/// Hands the marshalled command `cmd` to the TPM (`SubmitCommand`); the answer in `out`, cut to its
/// size field. `None` when the firmware reports an error.
pub fn submit<'a>(tcg: *mut Tcg2, cmd: &[u8], out: &'a mut [u8; 256]) -> Option<&'a [u8]> {
    out.fill(0);
    // SAFETY: `tcg` is the firmware's TCG2 protocol; `cmd` and `out` hold the sizes passed.
    let status = unsafe {
        ((*tcg).submit_command)(
            tcg,
            cmd.len() as u32,
            cmd.as_ptr(),
            out.len() as u32,
            out.as_mut_ptr(),
        )
    };
    let size = u32::from_be_bytes([out[2], out[3], out[4], out[5]]) as usize;
    (status == 0 && size >= 10 && size <= out.len()).then(|| &out[..size])
}

/// The event text `ultar:<what>:v<version>` in `out`.
pub fn event_text<'a>(what: &str, version: u64, out: &'a mut [u8; 64]) -> &'a str {
    let mut digits = [0u8; 20];
    let v = floor::decimal(version, &mut digits);
    let mut n = 0;
    for part in ["ultar:", what, ":v", v] {
        let b = part.as_bytes();
        let Some(dst) = out.get_mut(n..n + b.len()) else {
            break;
        };
        dst.copy_from_slice(b);
        n += b.len();
    }
    core::str::from_utf8(&out[..n]).unwrap_or("ultar")
}
