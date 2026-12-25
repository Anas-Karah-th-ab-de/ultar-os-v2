//! The way the system was started: through which PCI function of the first bus the firmware reached the volume this
//! kernel was loaded from. A port people plug into from outside is closed until somebody says yes
//! (`pcie/aussen.rs`) - except this one: what hangs there brought the kernel itself, and holds its data.

use super::{protokoll, Handle, SystemTable, DEVICE_PATH_GUID, LOADED_IMAGE_GUID};
use core::sync::atomic::{AtomicU32, Ordering};

/// device << 8 | function; all ones: not known.
static PORT: AtomicU32 = AtomicU32::new(u32::MAX);

/// Reads the device path of the volume this image was loaded from.
///
/// # Safety
/// As for [`super::protokoll`]; `image` is this image's handle.
// SAFETY: (contract) see `# Safety`; the walk stops at the end node, at a node shorter than its header or after 4 KiB.
pub unsafe fn firmware_phase(image: Handle, st: *mut SystemTable) {
    let li = protokoll(st, image, &LOADED_IMAGE_GUID);
    if li.is_null() {
        return;
    }
    let volume = *((li as *const u8).add(24) as *const Handle);
    let path = if volume.is_null() { core::ptr::null() } else { protokoll(st, volume, &DEVICE_PATH_GUID) as *const u8 };
    if path.is_null() {
        return;
    }
    let mut at = 0usize;
    while at < 4096 {
        let node = path.add(at);
        let (kind, sub) = (*node, *node.add(1));
        let len = u16::from_le_bytes([*node.add(2), *node.add(3)]) as usize;
        // hardware, PCI: function, device (UEFI 2.10 §10.3.2.1); the first one stands on the root bus
        if kind == 1 && sub == 1 && len == 6 {
            PORT.store((*node.add(5) as u32) << 8 | *node.add(4) as u32, Ordering::Relaxed);
            return;
        }
        if kind == 0x7f || len < 4 {
            return;
        }
        at += len;
    }
}

/// Device and function on the first bus.
pub fn port() -> Option<(u8, u8)> {
    let v = PORT.load(Ordering::Relaxed);
    (v != u32::MAX).then_some(((v >> 8) as u8, v as u8))
}
