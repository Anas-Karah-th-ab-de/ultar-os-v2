//! Pointers with absolute coordinates (graphics tablets, the pointer of a virtual machine or a
//! KVM switch): an HID interface without the boot protocol whose report descriptor describes X, Y
//! and buttons becomes a virtual tablet of the kernel (`/dev/ultar/uinput`).

use crate::geraete::{Endpoint, Kind, Usb, UsbDevice};
use std::io;
use ultar_hal_linux::uinput::Shape;
use ultar_usbtreiber::{boot_device, hid, Interface};

/// Bytes of a report descriptor read from a device.
const DESCRIPTOR_MAX: u16 = 1024;

impl Usb<'_> {
    /// Binds the interface if it is such a pointer; `false`: it is something else and left alone.
    pub(crate) fn tablet_start(&mut self, d: &mut UsbDevice, i: &Interface) -> io::Result<bool> {
        if i.class != 3 || boot_device(i).is_some() {
            return Ok(false);
        }
        let report_in = |e: &&(u8, u8, u16, u8)| e.0 & 0x80 != 0 && e.1 & 3 == 3 && e.0 & 0xf != 0;
        let Some(&(addr, _, packet, b_interval)) = i.eps.iter().find(report_in) else {
            return Ok(false);
        };
        let get = (0x81, 6, 0x2200, i.number as u16, DESCRIPTOR_MAX);
        let Some(n) = self.control(d, get) else {
            return Ok(false);
        };
        let mut desc = vec![0u8; n.min(DESCRIPTOR_MAX as usize)];
        self.c.a.read(d.buf, &mut desc);
        let Some(pointer) = hid::pointer(&desc) else {
            return Ok(false);
        };
        let (width, height) = pointer.area();
        let packet = packet.clamp(1, 64);
        let shape = Shape::Tablet { width, height };
        let name = "USB-Tablett (Treiberprozess)";
        let made = self.input_endpoint(d, (addr, packet, b_interval), shape, name)?;
        let Some((dci, ring, buf, out)) = made else {
            return Ok(false);
        };
        // reports only when something changes, where the device can do that
        self.control(d, (0x21, 0x0a, 0, i.number as u16, 0));
        let ep = Endpoint {
            dci,
            ring,
            buf,
            len: packet as u32,
            kind: Kind::Tablet(pointer, out),
            last: [0; 8],
            errors: 0,
        };
        self.add_endpoint(d, ep);
        Ok(true)
    }
}
