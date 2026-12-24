//! USB keyboards of the xHCI driver: attached and read in boot protocol, or in report protocol when a pointer sits
//! on the same interface (`pointer::attach_both`).

use super::{config_ep, hid_chars, pointer, w32, Desc, Hc, Kbd, TRB_NORMAL};
use crate::iommu::dma_alloc;
use alloc::string::String;

/// Set up the boot keyboard `d` of the device in `slot`; its kind for the log, `Ok(None)`: no interrupt endpoint.
pub(super) fn attach(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), d: &Desc) -> Result<Option<&'static str>, String> {
    if pointer::attach_both(hc, slot, ctx, d)? {
        // keyboard and pointer on one interface: its reports arrive in pointer.rs (no endpoint of its own, dci 0)
        hc.kbds.push(Kbd { slot, dci: 0, buf: 0, last: [0; 8] });
        return Ok(Some("Tastatur mit Maus"));
    }
    let Some(&(addr, _, mp, interval)) = d.eps.iter().find(|e| e.0 & 0x80 != 0 && e.1 & 3 == 3) else { return Ok(None) };
    let dci = (addr as u32 & 0xf) * 2 + 1;
    config_ep(hc, slot, ctx.0, ctx.1, ctx.2, &[(dci, 7, mp as u32, interval)])?;
    hc.control(slot, 0x21, 0x0B, 0, d.iface as u16, 0, 0); // SET_PROTOCOL: Boot
    hc.control(slot, 0x21, 0x0A, 0, d.iface as u16, 0, 0); // SET_IDLE
    let buf = dma_alloc(hc.dma, 1).ok_or("kein Speicher")?;
    hc.kbds.push(Kbd { slot, dci, buf, last: [0; 8] });
    let ring = hc.ring(slot, dci).ok_or("Endpunkt ohne Ring")?;
    ring.push(buf, 8, (TRB_NORMAL << 10) | (1 << 5) | (1 << 2));
    w32(hc.db + slot as u64 * 4, dci);
    Ok(Some("Tastatur"))
}

impl Hc {
    /// The keys of one boot report of keyboard `k`: to its input node when a program reads it, else to the console.
    pub(super) fn kbd_keys(&mut self, k: usize, rep: [u8; 8]) {
        crate::input::touched();
        let last = self.kbds[k].last;
        crate::ferntest::usb_bericht(&last, &rep);
        let (shift, altgr, ctrl) = (rep[0] & 0x22 != 0, rep[0] & 0x40 != 0, rep[0] & 0x11 != 0);
        let raw = crate::input::usb_report(self.index, self.kbds[k].slot, &rep, crate::eingabe::roh());
        for &u in rep[2..8].iter().filter(|_| !raw) {
            if u > 3 && !last[2..8].contains(&u) {
                for c in hid_chars(u, shift, altgr, ctrl) {
                    self.keys.push_back(c);
                }
            }
        }
        self.kbds[k].last = rep;
    }

    /// A transfer of keyboard `k` completed (`code`): its keys, then the next report is asked for.
    pub(super) fn kbd_report(&mut self, k: usize, code: u32) {
        let (slot, dci, buf) = (self.kbds[k].slot, self.kbds[k].dci, self.kbds[k].buf);
        if matches!(code, 1 | 13) {
            let mut rep = [0u8; 8];
            // SAFETY: `buf` is the keyboard's own DMA page (`dma_alloc` in `attach`); the transfer that
            // filled its first 8 bytes has completed (code 1/13), the next is queued only below.
            unsafe { core::ptr::copy_nonoverlapping(buf as *const u8, rep.as_mut_ptr(), 8) };
            self.kbd_keys(k, rep);
        }
        // nächsten Bericht anfordern
        let Some(ring) = self.ring(slot, dci) else { return };
        ring.push(buf, 8, (TRB_NORMAL << 10) | (1 << 5) | (1 << 2));
        w32(self.db + slot as u64 * 4, dci);
    }
}
