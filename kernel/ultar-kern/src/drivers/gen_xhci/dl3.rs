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

/// A framed message: 16 bytes of header (`0 0 | size = total - 4 | type | sub | sub_len_dw | seq`,
/// little endian) and the body. `sub_len_dw` is given by the caller: the dock wants fixed values
/// that are not the body's length.
fn frame(out: &mut alloc::vec::Vec<u8>, kind: u32, sub: u16, sub_len_dw: u16, seq: u32, body: &[u8]) {
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&((12 + body.len()) as u16).to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&sub.to_le_bytes());
    out.extend_from_slice(&sub_len_dw.to_le_bytes());
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(body);
}

/// The three plaintext messages that open a session, in the order the dock wants them.
fn opening() -> [alloc::vec::Vec<u8>; 3] {
    let mut first = alloc::vec::Vec::new();
    frame(&mut first, 1, 0, 0, 0, &[]);
    let mut second = alloc::vec::Vec::new();
    frame(&mut second, 2, 0x25, 0, 0, &[5, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut third = alloc::vec::Vec::new();
    frame(&mut third, 2, 4, 0, 0, &[4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut probe = [0u8; 32];
    probe[0] = 0x14;
    probe[2] = 0x90;
    frame(&mut third, 4, 4, 0x0a, 0, &probe);
    [first, second, third]
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::new();
    for b in bytes {
        s += &format!("{b:02x} ");
    }
    s
}

/// Open the plaintext session with the display function of the device in `slot` (`iface`: its
/// interface number, `dout`/`din`: the configured control endpoints): the vendor requests, the
/// three opening messages, and the dock's acknowledgment. Returns what the dock answered.
pub(super) fn bring_up(hc: &mut super::Hc, slot: u32, iface: u8, (dout, din): (u32, u32)) -> Result<String, String> {
    let buf = crate::mem::alloc_pages(1).ok_or("no memory")?;
    let bytes = |n: usize| -> &'static [u8] {
        // SAFETY: `buf` is a page this function owns for the life of the kernel; `n` ≤ 4096.
        unsafe { core::slice::from_raw_parts(buf as *const u8, n.min(4096)) }
    };
    // identity over the vendor request, the interface's alternate 0, then the pair that starts
    // the authentication path; each may stall, only the bulk messages are required
    if hc.control(slot, 0xc1, 0xfe, 0, 1, 16, buf).is_some() {
        crate::kprintln!("[dl3] identity request: {}", hex(bytes(16)));
    }
    hc.control(slot, 0x01, 11, 0, u16::from(iface), 0, 0);
    let started = hc.control(slot, 0x40, 0x24, 3, 0, 0, 0).is_some();
    if hc.control(slot, 0xc1, 0x22, 1, 0, 28, buf).is_some() {
        crate::kprintln!("[dl3] interface state (start request {}): {}", if started { "taken" } else { "stalled" }, hex(bytes(28)));
    }
    let msgs = opening();
    for (i, m) in msgs.iter().enumerate() {
        if i == 2 {
            // two string reads the dock expects before the third message
            hc.control(slot, 0x80, 6, 0x0300, 0, 255, buf);
            hc.control(slot, 0x80, 6, 0x0303, 0x0409, 255, buf);
        }
        // SAFETY: the page is ours; a message is at most 80 bytes.
        unsafe { core::ptr::copy_nonoverlapping(m.as_ptr(), buf as *mut u8, m.len()) };
        hc.transfer(slot, dout, buf, m.len(), 2000).ok_or(format!("opening message {} not taken", i + 1))?;
    }
    let n = hc.transfer(slot, din, buf, 1024, 3000).ok_or("no acknowledgment")?;
    Ok(format!("acknowledged with {n} bytes: {}", hex(bytes(n.min(48)))))
}
