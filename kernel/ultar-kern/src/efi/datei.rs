//! Files of the own start partition and the image's load options, through the firmware's boot
//! services (before ExitBootServices).

use super::{
    protokoll, u16z, FileProto, Handle, SimpleFs, SystemTable, LOADED_IMAGE_GUID, SIMPLE_FS_GUID,
};
use core::ffi::c_void;

/// The load options this image was started with (UTF-16 units, as the parent set them), copied
/// into `out`; empty when there are none.
// SAFETY: callers pass the image handle and system table the firmware gave and call it before
// ExitBootServices (boot services and the loaded image protocol are valid then).
pub unsafe fn load_options(image: Handle, st: *mut SystemTable, out: &mut [u16]) -> usize {
    let li = protokoll(st, image, &LOADED_IMAGE_GUID) as *const u8;
    if li.is_null() {
        return 0;
    }
    // SAFETY: EFI_LOADED_IMAGE_PROTOCOL (UEFI 2.10 §9.1): LoadOptionsSize (u32) at offset 48,
    // LoadOptions (pointer) at offset 56; the firmware keeps both valid while the image runs.
    let size = core::ptr::read_unaligned(li.add(48) as *const u32) as usize;
    let ptr = core::ptr::read_unaligned(li.add(56) as *const *const u16);
    if ptr.is_null() {
        return 0;
    }
    let n = (size / 2).min(out.len());
    for (i, slot) in out.iter_mut().take(n).enumerate() {
        // SAFETY: inside the LoadOptionsSize bytes the firmware gave (n ≤ size / 2).
        *slot = core::ptr::read_unaligned(ptr.add(i));
    }
    n
}

/// Systemsprache von der eigenen Startpartition (\ultar\sprache: ar/de/en) – noch vor ExitBootServices,
/// damit schon das erste Bild in der gewählten Sprache erscheint.
///
/// # Safety
/// As for [`datei_lesen`].
// SAFETY: (contract) see `# Safety`; `datei_lesen` bounds the read to `buf`.
pub unsafe fn sprache_lesen(image: Handle, st: *mut SystemTable) -> Option<u8> {
    let mut buf = [0u8; 16];
    let n = datei_lesen(image, st, "\\ultar\\sprache", &mut buf)?;
    let s = core::str::from_utf8(&buf[..n.min(buf.len())]).ok()?;
    crate::sprache::aus_code(s)
}

/// Liest bis zu `buf.len()` Bytes der Datei `pfad` (UEFI-Pfad) der eigenen Startpartition – vor
/// ExitBootServices; liefert die Zahl der gelesenen Bytes.
// SAFETY: (Aufrufer) nur in der Firmware-Phase, mit `image`/`st` so, wie die Firmware sie übergab.
pub unsafe fn datei_lesen(
    image: Handle,
    st: *mut SystemTable,
    pfad: &str,
    buf: &mut [u8],
) -> Option<usize> {
    let li = protokoll(st, image, &LOADED_IMAGE_GUID);
    if li.is_null() {
        return None;
    }
    let eigenes = *((li as *const u8).add(24) as *const Handle);
    let fs = protokoll(st, eigenes, &SIMPLE_FS_GUID) as *mut SimpleFs;
    if fs.is_null() {
        return None;
    }
    let mut root: *mut FileProto = core::ptr::null_mut();
    if ((*fs).open_volume)(fs, &mut root) != 0 || root.is_null() {
        return None;
    }
    let mut b = [0u16; 64];
    let mut f: *mut FileProto = core::ptr::null_mut();
    let mut erg = None;
    if ((*root).open)(root, &mut f, u16z(pfad, &mut b), 1, 0) == 0 && !f.is_null() {
        let mut n = buf.len();
        if ((*f).read)(f, &mut n, buf.as_mut_ptr() as *mut c_void) == 0 {
            erg = Some(n.min(buf.len()));
        }
        ((*f).close)(f);
    }
    ((*root).close)(root);
    erg
}

/// Writes `data` at the start of the file `pfad` (UEFI path) of the own start partition, created
/// when missing (its folder must exist) – before ExitBootServices. Whether all bytes were written.
// SAFETY: (Aufrufer) nur in der Firmware-Phase, mit `image`/`st` so, wie die Firmware sie übergab.
pub unsafe fn datei_schreiben(
    image: Handle,
    st: *mut SystemTable,
    pfad: &str,
    data: &[u8],
) -> bool {
    let li = protokoll(st, image, &LOADED_IMAGE_GUID);
    if li.is_null() {
        return false;
    }
    let eigenes = *((li as *const u8).add(24) as *const Handle);
    let fs = protokoll(st, eigenes, &SIMPLE_FS_GUID) as *mut SimpleFs;
    let mut root: *mut FileProto = core::ptr::null_mut();
    if fs.is_null() || ((*fs).open_volume)(fs, &mut root) != 0 || root.is_null() {
        return false;
    }
    let mut b = [0u16; 64];
    let mut f: *mut FileProto = core::ptr::null_mut();
    let mut ok = false; // mode: EFI_FILE_MODE_READ | WRITE | CREATE (UEFI 2.10 §13.5.2)
    if ((*root).open)(root, &mut f, u16z(pfad, &mut b), 0x8000_0000_0000_0003, 0) == 0
        && !f.is_null()
    {
        let mut n = data.len();
        ok = ((*f).write)(f, &mut n, data.as_ptr() as *const c_void) == 0 && n == data.len();
        ok &= ((*f).close)(f) == 0; // closing flushes the file to the medium
    }
    ((*root).close)(root);
    ok
}
