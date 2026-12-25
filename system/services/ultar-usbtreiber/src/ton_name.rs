//! Who a sound card is (`ton.rs`): its strings, asked and written down with the same code as the
//! kernel's driver (`ultar_uac::who`), for the names in the settings (`/proc/ultar/ton`).

use crate::geraete::{Usb, UsbDevice};
use ultar_uac::who;

/// Bytes of a device descriptor.
const DEVICE: u16 = 18;

impl Usb<'_> {
    /// Asks the card `no` of device `d` who it is and tells the kernel. A card that does not say is
    /// one without a name: it plays all the same.
    pub(super) fn sound_name(&mut self, d: &mut UsbDevice, no: u8) {
        let mut ask = |request: who::Request| {
            let got = self.control(d, request)?;
            let mut said = vec![0u8; got.min(usize::from(request.4))];
            self.c.a.read(d.buf, &mut said).then_some(said)
        };
        let Some(dd) = ask((0x80, 6, 0x0100, 0, DEVICE)) else {
            return;
        };
        let strings = who::strings(&dd, ask);
        let about = who::report(&dd, &d.place.name(), &strings);
        if let Err(e) = self.c.dev.snd_name_n(no, &about) {
            ultar_hal_pci::meldung!("usbtreiber: tonkarte ohne namen: {e}");
        }
    }
}
