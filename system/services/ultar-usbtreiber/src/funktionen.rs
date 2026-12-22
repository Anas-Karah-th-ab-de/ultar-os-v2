//! The functions this process serves behind a bridge of the kernel (sound card, camera, Bluetooth
//! controller): which endpoints are theirs, where a completed transfer goes, what goes with the
//! device.

use crate::geraete::{Usb, UsbDevice};
use crate::xhci::Controller;
use ultar_usbtreiber::Event;

/// Whether `d` has one of these functions.
pub(crate) fn any(d: &UsbDevice) -> bool {
    d.sound.is_some() || d.camera.is_some() || d.bt.is_some()
}

/// Whether endpoint `dci` of `d` belongs to one of these functions.
pub(crate) fn owns(d: &UsbDevice, dci: u32) -> bool {
    d.sound.as_ref().is_some_and(|s| s.has(dci))
        || d.camera.as_ref().is_some_and(|c| c.has(dci))
        || d.bt.as_ref().is_some_and(|b| b.has(dci))
}

/// Passes a completed transfer of one of these functions of `d` on; `false` if it is none of them.
pub(crate) fn done(d: &mut UsbDevice, c: &mut Controller, e: &Event) -> bool {
    if let Some(s) = d.sound.as_mut().filter(|s| s.has(e.ep())) {
        s.done(c, d.slot, e);
    } else if let Some(cam) = d.camera.as_mut().filter(|cam| cam.has(e.ep())) {
        cam.done(c, d.slot, e);
    } else if let Some(bt) = d.bt.as_mut().filter(|bt| bt.has(e.ep())) {
        bt.done(c, d.slot, e);
    } else {
        return false;
    }
    true
}

impl Usb<'_> {
    /// The device went: the kernel's nodes of its functions go; their pages.
    pub(crate) fn functions_gone(&self, d: &UsbDevice) -> Vec<usize> {
        if let Some(s) = d.sound.as_ref() {
            let _ = self.c.dev.snd_detach_n(s.no);
        }
        if d.camera.is_some() {
            let _ = self.c.dev.cam_detach();
        }
        self.bt_gone(d);
        let sound = d.sound.iter().flat_map(|s| s.pages());
        let camera = d.camera.iter().flat_map(|c| c.pages());
        sound
            .chain(camera)
            .chain(d.bt.iter().flat_map(|b| b.pages()))
            .collect()
    }
}
