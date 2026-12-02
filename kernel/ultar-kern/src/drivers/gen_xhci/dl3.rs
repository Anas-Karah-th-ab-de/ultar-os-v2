//! DisplayLink DL3 display function of a USB dock (vendor 17e9, interface class ff/00/03): what
//! the device says about itself. Test branch only – the screens of such a dock are driven with a
//! vendor protocol (protocol notes after the Vino driver, GPL-2.0); nothing here is in a release.
//!
//! Step 1: read the identity. Every such device carries a sixteen-byte vendor descriptor of type
//! 0x40 in its configuration descriptor (firmware version, eight characters of platform name).

use super::Desc;
use alloc::format;
use alloc::string::String;

/// Vendor id of DisplayLink.
pub(super) const VENDOR: u16 = 0x17e9;
/// The vendor descriptor with the identity.
const IDENTITY: u8 = 0x40;

/// Whether the interface is a DL3 display function.
pub(super) fn is_display(d: &Desc) -> bool {
    d.class == 0xff && d.sub == 0 && d.proto == 3
}

/// The identity descriptor in configuration descriptor `cd` (its bytes without length and type).
fn identity(cd: &[u8]) -> Option<&[u8]> {
    let mut o = 0usize;
    while o + 2 <= cd.len() {
        let l = cd[o] as usize;
        if l < 2 || o + l > cd.len() {
            return None;
        }
        if cd[o + 1] == IDENTITY {
            return Some(&cd[o + 2..o + l]);
        }
        o += l;
    }
    None
}

/// One line per interface and the identity, for the kernel log.
pub(super) fn describe(cd: &[u8], ifs: &[Desc]) -> String {
    let mut s = String::new();
    for d in ifs {
        s += &format!(" if{}.{}={:02x}/{:02x}/{:02x}[", d.iface, d.alt, d.class, d.sub, d.proto);
        for (addr, attr, mps, _) in &d.eps {
            s += &format!("{addr:02x}:{}:{mps} ", attr & 3);
        }
        s += "]";
    }
    match identity(cd) {
        Some(id) => {
            let name: String = id.iter().rev().take(8).rev().map(|b| if b.is_ascii_graphic() { *b as char } else { '.' }).collect();
            s += &format!(" identity \"{name}\" raw");
            for b in id {
                s += &format!(" {b:02x}");
            }
        }
        None => s += " no identity descriptor",
    }
    s
}

mod ake;
mod control;
mod head;

fn hex(bytes: &[u8]) -> String {
    let mut s = String::new();
    for b in bytes {
        s += &format!("{b:02x} ");
    }
    s
}

/// Most bytes of one read from the dock.
const IN_MAX: usize = 4096;

/// The control pipe of one display function: its two bulk endpoints and a page for each.
pub(super) struct Link {
    slot: u32,
    dout: u32,
    din: u32,
    obuf: u64,
    ibuf: u64,
    /// A read is queued at the dock-to-host endpoint and has not completed.
    reading: bool,
}

impl Link {
    fn new(slot: u32, (dout, din): (u32, u32)) -> Option<Self> {
        Some(Self { slot, dout, din, obuf: crate::mem::alloc_pages(1)?, ibuf: crate::mem::alloc_pages(1)?, reading: false })
    }

    /// Send one message (at most a page).
    fn send(&mut self, hc: &mut super::Hc, m: &[u8]) -> Result<(), String> {
        let n = m.len().min(4096);
        // SAFETY: `obuf` is a page this link owns; `n` ≤ 4096.
        unsafe { core::ptr::copy_nonoverlapping(m.as_ptr(), self.obuf as *mut u8, n) };
        hc.transfer(self.slot, self.dout, self.obuf, n, 2000).map(|_| ()).ok_or_else(|| format!("message of {n} bytes not taken"))
    }

    /// The next frame from the dock within `ms` (`None`: nothing came). A read that timed out
    /// stays queued and is the one the next call waits for – a second one would let two frames
    /// land in the same page.
    fn recv(&mut self, hc: &mut super::Hc, ms: u64) -> Option<alloc::vec::Vec<u8>> {
        if !self.reading {
            let ring = hc.ring(self.slot, self.din);
            ring.push(self.ibuf, IN_MAX as u32, (super::TRB_NORMAL << 10) | (1 << 5));
            super::w32(hc.db + u64::from(self.slot) * 4, self.din);
            self.reading = true;
        }
        let (slot, din) = (self.slot, self.din);
        let e = hc.wait_for(|e| e.typ() == super::EV_TRANSFER && e.slot() == slot && e.ep() == din, ms)?;
        self.reading = false;
        if !matches!(e.code(), 1 | 13) {
            return None;
        }
        let n = IN_MAX - ((e.status & 0xff_ffff) as usize).min(IN_MAX);
        // SAFETY: `ibuf` is a page this link owns, the controller wrote `n` ≤ 4096 bytes of it.
        Some(unsafe { core::slice::from_raw_parts(self.ibuf as *const u8, n) }.to_vec())
    }
}

/// Open the session with the display function of the device in `slot` (`iface`: its interface
/// number, `eps`: the configured control endpoints): the vendor requests, the three opening
/// messages, the dock's acknowledgment, then the key exchange. Returns what was reached.
pub(super) fn bring_up(hc: &mut super::Hc, slot: u32, iface: u8, eps: (u32, u32)) -> Result<String, String> {
    let mut link = Link::new(slot, eps).ok_or("no memory")?;
    // identity over the vendor request, the interface's alternate 0, then the pair that starts
    // the authentication path; each may stall, only the bulk messages are required
    hc.control(slot, 0xc1, 0xfe, 0, 1, 16, link.ibuf);
    hc.control(slot, 0x01, 11, 0, u16::from(iface), 0, 0);
    hc.control(slot, 0x40, 0x24, 3, 0, 0, 0);
    hc.control(slot, 0xc1, 0x22, 1, 0, 28, link.ibuf);
    for (i, m) in ultar_dl3::wire::opening().iter().enumerate() {
        if i == 2 {
            // two string reads the dock expects before the third message
            hc.control(slot, 0x80, 6, 0x0300, 0, 255, link.ibuf);
            hc.control(slot, 0x80, 6, 0x0303, 0x0409, 255, link.ibuf);
        }
        link.send(hc, m).map_err(|e| format!("opening {}: {e}", i + 1))?;
    }
    let ack = link.recv(hc, 3000).ok_or("no acknowledgment")?;
    crate::kprintln!("[dl3] slot {slot}: session acknowledged ({} bytes)", ack.len());
    let session = ake::run(hc, &mut link)?;
    crate::kprintln!("[dl3] slot {slot}: key exchange done, repeater={}, {} receiver byte(s)", session.repeater, session.receivers.len());
    let mut channel = control::Channel::new(&session);
    let answers = control::open(hc, &mut link, &mut channel)?;
    crate::kprintln!("[dl3] slot {slot}: sealed channel open, {answers} verified answer(s)");
    let mut sinks = 0;
    for connector in 0..control::CONNECTORS {
        match head::authenticate(hc, &mut link, &mut channel, &session, connector)? {
            Some(_video) => sinks += 1,
            None => crate::kprintln!("[dl3] slot {slot} connector {connector}: no screen behind it"),
        }
    }
    // the vendor state request that commits the streams on this family, and its read-back
    hc.control(slot, 0x40, 0x24, 0, 0, 0, 0);
    hc.control(slot, 0xc1, 0x22, 1, 0, 28, link.ibuf);
    channel.drain(hc, &mut link, 30);
    for connector in 0..control::CONNECTORS {
        match head::edid(hc, &mut link, &mut channel, connector)? {
            Some(e) => crate::kprintln!("[dl3] slot {slot} connector {connector}: {}", head::describe_edid(&e)),
            None => crate::kprintln!("[dl3] slot {slot} connector {connector}: no EDID"),
        }
    }
    Ok(format!("slot {slot}: {sinks} connector(s) authenticated"))
}
