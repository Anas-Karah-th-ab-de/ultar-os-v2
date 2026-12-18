//! The device window of a process: which PCI devices the right `DEVICE_HANDLE` binds
//! (`prctl(PR_ULTAR_DEVICE_WINDOW)`, see `svcdev/pci.rs`).

use super::{EPERM, RIGHT};
use crate::pci::PciDev;
use crate::syscall::with;

const ENODATA: i64 = 61;
/// Device part of a window id that names every network controller of the vendor.
pub const ANY_NETWORK: u32 = 0xffff;
/// Device part of a window id that names every USB host controller of the vendor.
pub const ANY_USB: u32 = 0xfffe;
/// Device part of a window id that names every HDA sound controller of the vendor.
pub const ANY_SOUND: u32 = 0xfffd;

/// The devices a process may bind (`DEVICE_HANDLE`). Set once, then only narrowed; inherited by
/// children and kept across `execve` like the id window (`cred::IdWindow`).
///
/// An id with the device part [`ANY_NETWORK`] stands for every network controller (class 02) of
/// that vendor: a driver for a family of sixty ids fits no two slots. It widens nothing by itself –
/// a bind still needs the device to be one the kernel leaves to user mode. [`ANY_USB`] does the
/// same for the vendor's USB host controllers (class 0c, subclass 03), [`ANY_SOUND`] for its HDA
/// sound controllers (class 04, subclass 03) and AC'97 controllers (class 04, subclass 01).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DeviceWindow {
    ids: [u32; 2],
}

impl DeviceWindow {
    /// The window of a driver process the kernel starts itself (`proc::spawn_treiber`).
    pub fn of(ids: [u32; 2]) -> DeviceWindow {
        DeviceWindow { ids }
    }

    pub(super) fn allows(&self, d: &PciDev) -> bool {
        let id = (d.vendor as u32) << 16 | d.device as u32;
        let family = |part: u32| d.vendor != 0 && self.ids.contains(&((d.vendor as u32) << 16 | part));
        let usb = d.class == 0x0c && d.subclass == 0x03;
        let sound = d.class == 0x04 && matches!(d.subclass, 0x01 | 0x03);
        id != 0 && (self.ids.contains(&id) || d.class == 0x02 && family(ANY_NETWORK) || usb && family(ANY_USB) || sound && family(ANY_SOUND))
    }

    fn packed(&self) -> u64 {
        self.ids[0] as u64 | (self.ids[1] as u64) << 32
    }
}

/// `prctl(PR_ULTAR_DEVICE_WINDOW)`: the first call sets the window, every later one keeps only the
/// ids both name. Setting one needs `DEVICE_HANDLE` (without it the window would mean nothing).
pub fn set_window(arg: u64) -> i64 {
    let new = [arg as u32, (arg >> 32) as u32];
    with(|p| {
        let iso = &mut p.g.iso;
        if !iso.rights.has(RIGHT) {
            return -EPERM;
        }
        iso.devices = Some(match iso.devices {
            Some(old) => DeviceWindow { ids: new.map(|id| if id != 0 && old.ids.contains(&id) { id } else { 0 }) },
            None => DeviceWindow { ids: new },
        });
        0
    })
    .unwrap_or(-EPERM)
}

/// `prctl(PR_ULTAR_DEVICE_WINDOW_GET)`.
pub fn get_window() -> i64 {
    with(|p| p.g.iso.devices.map_or(-ENODATA, |w| w.packed() as i64)).unwrap_or(-ENODATA)
}

