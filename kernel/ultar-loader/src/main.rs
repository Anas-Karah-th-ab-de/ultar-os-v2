//! UEFI entry of the Ultar loader: binds the decision logic of the library to the firmware.
//!
//! Flow: own start partition → its whole disk (Block I/O) → partitions by GPT name →
//! [`ultar_loader::boot::run`] (decision written and flushed before every start) → kernel image
//! from `ultar-kernel-<slot>` → `LoadImage` from memory → load options → `StartImage`.
//! Every image is checked before `LoadImage`: its start-image signature (`ultar_verity::kernsig`)
//! over exactly the bytes in memory that the firmware then gets; a refused image is not started
//! and a line says why (`msg::refused`).
//! Rescue: `\EFI\ULTAR\RESCUE.EFI` on the start partition if present, signed as the rescue
//! image and not below the rescue floor (started with `ultar.rescue=1`), otherwise a message and a
//! return to the firmware, which goes on with its next boot option (installation medium).
//! Rollback floor: variable + TPM anchor at entry (`nvfloor::start`), raised at a confirmed start
//! together with the rescue floor (`nvfloor::rescue_look`), handed to the kernel (`ultar.floor=`).
//! TPM (PCR 9, `EV_IPL`): slot entry, verity root, image, load options (`ultar_loader::measure`);
//! with a TPM an image whose measurement failed is not started (B-09, fail-closed).
//! Sealed data key (VS-1, `sealfw`): enrolment record sealed / PIN asked once at entry, the key handed
//! only to a slot kernel (UEFI protocol on its image handle), never to `RESCUE.EFI`.
#![no_std]
#![no_main]
#![deny(clippy::unwrap_used, clippy::expect_used)]

mod blockio;
mod firmware;
mod nvfloor;
mod sealfw;
mod uefi;

use blockio::{path_bytes, BootDisk};
use uefi::{
    FileError, Handle, LoadedImage, Pages, Status, SystemTable, LOADED_IMAGE, LOAD_ERROR, NOT_FOUND,
};
use ultar_loader::boot::{self, Start};
use ultar_loader::disk::{self, Parts, MAX_BLOCK};
use ultar_loader::floor::{self, Floor, Gate};
use ultar_loader::image::{self as img, ImageError};
use ultar_loader::measure;
use ultar_loader::msg::{self, Why};
use ultar_loader::msg_anker::{self, Line};
use ultar_loader::sig;
use ultar_slots::layout::{BootOptions, KERNEL_IMAGE_MAX_BYTES, OPTIONS_MAX};
use ultar_slots::Slot;
use ultar_verity::kernsig::{Signed, TRAILER_LEN};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    uefi::reset()
}

/// Processor time stamp (x86_64: TSC; aarch64: virtual counter).
#[cfg(target_arch = "x86_64")]
fn ticks() -> u64 {
    // SAFETY: RDTSC has no preconditions and touches no memory.
    unsafe { core::arch::x86_64::_rdtsc() }
}

/// Processor time stamp (x86_64: TSC; aarch64: virtual counter).
#[cfg(target_arch = "aarch64")]
fn ticks() -> u64 {
    let value: u64;
    // SAFETY: reading CNTVCT_EL0 is allowed at EL1/EL2 under UEFI and touches no memory.
    unsafe { core::arch::asm!("mrs {}, cntvct_el0", out(reg) value) };
    value
}

/// Firmware device path = `base` + a file path node `file` + end node, in `out`.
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

struct Ctx {
    image: Handle,
    esp: Handle,
    entry_ticks: u64,
    parts: Parts,
    scratch: Pages,
    /// The rollback floor read at entry (P3.3), raised by a confirmed start.
    floor: Floor,
    /// Its TPM half, when there is a TPM and the anchor is in order (`nvfloor`).
    anchor: Option<nvfloor::Anchor>,
    /// The sealed data key of this start (VS-1, `sealfw`); only a slot kernel gets it.
    sealed: sealfw::Sealed,
}

/// Prints why `what` is not started.
fn refuse(what: &str, reason: &str) {
    refuse_for(what, Why::Signature, reason);
}

/// Prints why `what` is not started, for `why`.
fn refuse_for(what: &str, why: Why, reason: &str) {
    let mut buf = [0u8; 512];
    uefi::print(msg::not_started(what, why, reason, &mut buf));
}

/// Loads `image` (said to come from `file` on the start partition); a refusal of the firmware
/// (Secure Boot: no valid Authenticode signature in `db`) is printed with its status.
fn load(ctx_image: Handle, esp: Handle, file: &str, what: &str, image: &[u8]) -> Option<Handle> {
    let mut buf = [0u8; 1024];
    let path = path_bytes(esp).and_then(|base| file_path(base, file, &mut buf))?;
    match uefi::load_image(ctx_image, path.as_ptr(), image) {
        Ok(child) => Some(child),
        Err(status) => {
            let reason = match status & !(1 << 63) {
                15 => "access-denied",
                26 => "security-violation",
                _ => "load-error",
            };
            refuse_for(what, Why::Firmware, reason);
            None
        }
    }
}

/// Measures `data` with the event data `event` into the TPM (if there is one) for the image `what`.
/// `false`: with a TPM the measurement failed – `what` must not be started (B-09, fail-closed,
/// `measure::Outcome`); a line says so.
#[must_use]
fn measure_data(data: &[u8], event: &str, name: &str, what: &str) -> bool {
    let status = firmware::measure(data, event).map(|s| s as u64);
    let outcome = measure::Outcome::of(status);
    let mut buf = [0u8; 512];
    match outcome {
        measure::Outcome::NoTpm | measure::Outcome::Measured => {}
        measure::Outcome::LogFull => {
            uefi::print(msg_anker::line(Line::MeasureLogFull, name, &mut buf));
        }
        measure::Outcome::Failed(status) => {
            let mut reason = [0u8; 64];
            refuse_for(
                what,
                Why::Measurement,
                failed_reason(name, status, &mut reason),
            );
        }
    }
    outcome.may_start()
}

/// `<event name> 0x<status, 16 hex digits>` in `out`.
fn failed_reason<'a>(name: &str, status: u64, out: &'a mut [u8; 64]) -> &'a str {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let n = name.len().min(out.len() - 19);
    out[..n].copy_from_slice(&name.as_bytes()[..n]);
    out[n..n + 3].copy_from_slice(b" 0x");
    for i in 0..16 {
        out[n + 3 + i] = HEX[((status >> (60 - 4 * i)) & 15) as usize];
    }
    core::str::from_utf8(&out[..n + 19]).unwrap_or("ultar")
}

/// Measures the image `what` (event `ultar:<kind>:v<version>`) that is about to be loaded into the
/// TPM (if there is one); `false`: not to be started.
#[must_use]
fn measure(image: &[u8], kind: &str, version: u64, what: &str) -> bool {
    let mut text = [0u8; 64];
    let event = firmware::event_text(kind, version, &mut text);
    measure_data(image, event, event, what)
}

/// Measures one of the texts of [`measure`] (its own event data) for the image `what`; `false`: not
/// to be started. No text (options that do not encode) measures nothing.
#[must_use]
fn measure_text(text: Option<measure::Text>, what: &str) -> bool {
    match text {
        Some(t) => measure_data(t.as_str().as_bytes(), t.as_str(), t.name(), what),
        None => true,
    }
}

/// Reads the kernel's switches on the start partition (`ultar_loader::schalter`); when one weakens the
/// kernel, measures what was found into PCR 9 and says so (`true`). Only the beginning of a file is
/// read, as the kernel does – a longer file counts by it; one that is there but unreadable counts as
/// weakening.
fn weakening_switches(esp: Handle) -> bool {
    use ultar_loader::schalter::{Found, FILES, MAX};
    let mut found = Found::default();
    for (i, path) in FILES.iter().enumerate() {
        let mut head = [0u8; MAX];
        match uefi::read_prefix(esp, path, &mut head) {
            Ok((_, n)) => found.note(i, Some(&head[..n])),
            Err(FileError::NotFound) => found.note(i, None),
            Err(FileError::Unusable) => found.note_unreadable(i),
        }
    }
    if found.any() {
        let mut buf = [0u8; 96];
        let text = found.text(&mut buf);
        // a failed measurement changes nothing here: the key stays closed either way
        let _ = firmware::measure(text.as_bytes(), text);
    }
    found.any()
}

/// Measures every driver opt-in file of the start partition that exists into PCR 9
/// (`ultar_loader::schalter::OPT_INS`): name, length and content in the digest
/// (`schalter::opt_in_payload`), also for an empty, a longer or an unreadable file. `false`: with a
/// TPM a measurement failed – nothing is started (B-09, as for an image).
#[must_use]
fn measure_opt_ins(esp: Handle) -> bool {
    use ultar_loader::schalter::{opt_in_event, opt_in_payload, MAX, OPT_INS, PAYLOAD};
    let mut all = true;
    for path in OPT_INS {
        let mut head = [0u8; MAX];
        let file = match uefi::read_prefix(esp, path, &mut head) {
            Ok((size, n)) => Some((size, &head[..n])),
            Err(FileError::NotFound) => continue,
            Err(FileError::Unusable) => None,
        };
        let (mut name, mut data) = ([0u8; 48], [0u8; PAYLOAD]);
        let event = opt_in_event(path, &mut name);
        all &= measure_data(opt_in_payload(path, file, &mut data), event, event, "start");
    }
    all
}

/// Measures the started slot's entry of the slot table and the verity root of its record (B-09);
/// `false`: the slot's kernel is not started.
#[must_use]
fn measure_slot(ctx: &mut Ctx, disk: &mut BootDisk, start: &Start) -> bool {
    let what = slot_name(start.slot);
    let (flags, record) = measure::slot_facts(disk, &ctx.parts, ctx.scratch.bytes(), start.slot);
    measure_text(
        Some(measure::slot(
            start.slot,
            flags,
            start.trial,
            start.confirmed,
        )),
        what,
    ) && measure_text(Some(measure::verity(start.slot, record)), what)
}

/// The rollback floor handed to the kernel: the one in force after this start's raise (B-04).
fn floor_value(floor: Floor) -> Option<u64> {
    match floor {
        Floor::Known(f) => Some(f),
        Floor::Unreadable => None,
    }
}

fn slot_name(slot: Slot) -> &'static str {
    if slot == Slot::A {
        "kernel-a"
    } else {
        "kernel-b"
    }
}

/// The rollback floor for a kernel of `signed.version` (P3.3): `false` = not started. A confirmed
/// start of a newer kernel raises the floor first.
fn admit(ctx: &mut Ctx, what: &str, signed: &Signed, confirmed: bool) -> bool {
    let anchor = &mut ctx.anchor;
    let gate = floor::gate(&mut ctx.floor, signed.version, confirmed, &mut |v| {
        let stored = firmware::write_floor(v);
        if let Some(a) = anchor.as_mut() {
            a.raise(v, stored);
        }
        stored
    });
    let mut digits = [0u8; 20];
    let mut buf = [0u8; 512];
    match gate {
        Err(e) => {
            refuse_for(what, Why::Older, e.text());
            return false;
        }
        Ok(Gate::Raised(v)) => uefi::print(msg::floor_line(
            true,
            floor::decimal(v, &mut digits),
            &mut buf,
        )),
        Ok(Gate::RaiseFailed(v)) => uefi::print(msg::floor_line(
            false,
            floor::decimal(v, &mut digits),
            &mut buf,
        )),
        Ok(Gate::Admitted) => {}
    }
    true
}

/// Reads image + signature of `slot`'s kernel into fresh pages and checks the signature.
fn read_checked(
    ctx: &mut Ctx,
    disk: &mut BootDisk,
    entry: &ultar_slots::gpt::Entry,
) -> Result<(Pages, Signed), ImageError> {
    let ext = img::kernel_extent(disk, entry, ctx.scratch.bytes())?;
    let mut pages = Pages::new(ext.read).ok_or(ImageError::Buffer)?;
    let signed = img::read_kernel(disk, entry, ext, pages.bytes(), sig::keys().as_slice())?;
    Ok((pages, signed))
}

/// The kernel image of `slot` in fresh pages and what its signature says – only when it is valid.
fn read_kernel(ctx: &mut Ctx, disk: &mut BootDisk, slot: Slot) -> Option<(Pages, Signed)> {
    let entry = ctx.parts.kernel(slot)?;
    match read_checked(ctx, disk, &entry) {
        Ok(found) => Some(found),
        Err(e) => {
            refuse(slot_name(slot), e.text());
            None
        }
    }
}

/// Hands `opts` to the loaded image `child` as its load options.
fn set_options(child: Handle, opts: &BootOptions) -> bool {
    let child_image = uefi::protocol(child, &LOADED_IMAGE) as *mut LoadedImage;
    let Some(mut options) = Pages::new(2 * OPTIONS_MAX) else {
        return false;
    };
    let mut units = [0u16; OPTIONS_MAX];
    let (Some(n), false) = (opts.encode(&mut units), child_image.is_null()) else {
        return false;
    };
    for (i, u) in units[..n].iter().enumerate() {
        options.bytes()[2 * i..2 * i + 2].copy_from_slice(&u.to_le_bytes());
    }
    // SAFETY: `child_image` is the loaded image protocol of the image just loaded; UEFI lets
    // the parent set the load options before StartImage. The pages stay allocated (forgotten
    // below) for as long as the kernel may read them.
    unsafe {
        (*child_image).options_size = (2 * n) as u32;
        (*child_image).options = options.bytes().as_ptr().cast();
    }
    core::mem::forget(options);
    true
}

/// Loads and starts the kernel of `start.slot`; returns only when that failed.
fn start_slot(ctx: &mut Ctx, disk: &mut BootDisk, start: Start) {
    let Some((mut pages, signed)) = read_kernel(ctx, disk, start.slot) else {
        return;
    };
    let what = slot_name(start.slot);
    // the floor is checked before anything of the image is handed over, raised only once the
    // firmware has accepted it (Secure Boot) – a refused kernel never raises it
    if !admit(ctx, what, &signed, false) {
        return;
    }
    let name = if start.slot == Slot::A {
        "\\EFI\\ULTAR\\KERNEL-A.EFI"
    } else {
        "\\EFI\\ULTAR\\KERNEL-B.EFI"
    };
    // B-09: every measurement before the image runs; one that fails stops this slot (fail-closed)
    if !measure_slot(ctx, disk, &start) {
        return;
    }
    let image = &pages.bytes()[..signed.len];
    if !measure(image, what, signed.version, what) {
        return;
    }
    let Some(child) = load(ctx.image, ctx.esp, name, what, image) else {
        return;
    };
    drop(pages);
    if start.confirmed && !admit(ctx, what, &signed, true) {
        uefi::unload_image(child);
        return;
    }
    if start.confirmed {
        nvfloor::rescue_look(ctx.esp, RESCUE_PATH);
    }
    let opts = BootOptions {
        slot: Some(start.slot),
        trial: start.trial,
        loader_ticks: Some(ticks().wrapping_sub(ctx.entry_ticks)),
        disk: Some(ctx.parts.disk_guid),
        rescue: false,
        floor: floor_value(ctx.floor),
    };
    if !measure_text(measure::options(&opts), what) || !set_options(child, &opts) {
        uefi::unload_image(child);
        return;
    }
    // A counted attempt that hangs in the firmware phase is restarted by the firmware watchdog;
    // the kernel disarms it when it takes over the machine.
    if start.trial {
        uefi::watchdog(300);
    }
    // VS-1: the data key (or why there is none) for this kernel only; gone again if it returns
    let handoff = sealfw::Handoff::give(&ctx.sealed, child);
    let _ = uefi::start_image(child);
    drop(handoff);
    uefi::watchdog(0);
    uefi::unload_image(child);
}

const RESCUE_PATH: &str = "\\EFI\\ULTAR\\RESCUE.EFI";

/// Starts the rescue image of `len` bytes in `pages` if its signature is valid and its version is not
/// below the rescue floor (`ultar_loader::rescue`); returns only when it was not started.
fn start_rescue(
    image: Handle,
    esp: Handle,
    disk_guid: Option<[u8; 16]>,
    mut pages: Pages,
    len: usize,
) -> Option<Status> {
    let bytes = &pages.bytes()[..len];
    let signed = match nvfloor::check_rescue(bytes, len) {
        Ok(signed) => signed,
        Err(e) => {
            refuse("RESCUE.EFI", e.text());
            return None;
        }
    };
    if let Err(e) = nvfloor::rescue_admit(signed.version) {
        refuse_for("RESCUE.EFI", Why::Older, e.text());
        return None;
    }
    let rescue_image = &bytes[..signed.len];
    // B-09: the rescue image too – it could otherwise extend PCR 9 itself to a genuine start's value
    if !measure(rescue_image, "rescue", signed.version, "RESCUE.EFI") {
        return None;
    }
    let child = load(image, esp, RESCUE_PATH, "RESCUE.EFI", rescue_image)?;
    drop(pages);
    let opts = BootOptions {
        disk: disk_guid,
        rescue: true,
        ..BootOptions::default()
    };
    if measure_text(measure::options(&opts), "RESCUE.EFI") && set_options(child, &opts) {
        uefi::print(msg::RESCUE);
        return Some(uefi::start_image(child));
    }
    uefi::unload_image(child);
    None
}

/// Starts the rescue image if it is there, signed as such and not below its floor; otherwise prints
/// `text` and returns to the firmware.
fn rescue(image: Handle, esp: Handle, disk_guid: Option<[u8; 16]>, text: &str) -> Status {
    let max = KERNEL_IMAGE_MAX_BYTES as usize + TRAILER_LEN;
    match uefi::read_file(esp, RESCUE_PATH, max) {
        Err(FileError::NotFound) => {}
        Err(FileError::Unusable) => refuse("RESCUE.EFI", "read-error"),
        Ok((pages, len)) => {
            if let Some(status) = start_rescue(image, esp, disk_guid, pages, len) {
                return status;
            }
        }
    }
    uefi::print(text);
    uefi::stall(5_000_000);
    NOT_FOUND
}

/// Firmware entry point.
#[no_mangle]
pub extern "efiapi" fn efi_main(image: Handle, st: *mut SystemTable) -> Status {
    let entry_ticks = ticks();
    uefi::init(st);
    core::hint::black_box(&sig::KENNUNG);
    if sig::LAB {
        uefi::print(msg::LAB);
    }
    let own = uefi::protocol(image, &LOADED_IMAGE) as *const LoadedImage;
    if own.is_null() {
        return LOAD_ERROR;
    }
    // SAFETY: the firmware's loaded image protocol of this program.
    let esp = unsafe { (*own).device };
    let (Some(mut scratch), Some(mut block)) = (Pages::new(64 * 1024), Pages::new(MAX_BLOCK))
    else {
        return LOAD_ERROR;
    };
    // SA-3 N-02: switches of the start partition that weaken the kernel – measured, and the sealed key
    // stays closed while one of them is there; the drivers' opt-in files – measured. Before anything
    // is started, the rescue image included: it reads the same files.
    let weakened = weakening_switches(esp);
    if !measure_opt_ins(esp) {
        return LOAD_ERROR;
    }
    let Some(mut disk) = BootDisk::of_partition(esp) else {
        return rescue(image, esp, None, msg::NO_LAYOUT);
    };
    let parts = match disk::find_parts(&mut disk, scratch.bytes()) {
        Ok(p) => p,
        Err(_) => return rescue(image, esp, None, msg::NO_LAYOUT),
    };
    let (floor, anchor) = nvfloor::start(scratch.bytes());
    // VS-1: before any image is loaded (PCR 4 = firmware + this loader only)
    // a laboratory loader with the marker of a remote installation opens with the known PIN (G1)
    let lab = ultar_loader::sig::LAB && {
        let mut head = [0u8; 1];
        uefi::read_prefix(esp, ultar_loader::seal::LAB_PIN_FILE, &mut head).is_ok()
    };
    let sealed = sealfw::run(&mut disk, &parts, block.bytes(), weakened, lab);
    let mut ctx = Ctx {
        image,
        esp,
        entry_ticks,
        parts,
        scratch,
        floor,
        anchor,
        sealed,
    };
    let _why = boot::run(&mut disk, &parts, block.bytes(), &mut |d, s| {
        start_slot(&mut ctx, d, s)
    });
    // the sealed key never reaches the rescue image: overwritten before it is looked at
    drop(ctx);
    rescue(image, esp, Some(parts.disk_guid), msg::NO_SLOT)
}
