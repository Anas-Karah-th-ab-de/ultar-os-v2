//! DisplayLink DL3 display function of a USB dock (vendor 17e9, interface class ff/00/03): what
//! the device says about itself. Test branch only – the screens of such a dock are driven with a
//! vendor protocol (protocol notes after the Vino driver, GPL-2.0); nothing here is in a release.
//!
//! Step 1: read the identity. Every such device carries a sixteen-byte vendor descriptor of type
//! 0x40 in its configuration descriptor (firmware version, eight characters of platform name).

use super::Desc;
use crate::iommu::dma_alloc;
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
        s += &format!(
            " if{}.{}={:02x}/{:02x}/{:02x}[",
            d.iface, d.alt, d.class, d.sub, d.proto
        );
        for (addr, attr, mps, _) in &d.eps {
            s += &format!("{addr:02x}:{}:{mps} ", attr & 3);
        }
        s += "]";
    }
    match identity(cd) {
        Some(id) => {
            let name: String = id
                .iter()
                .rev()
                .take(8)
                .rev()
                .map(|b| {
                    if b.is_ascii_graphic() {
                        *b as char
                    } else {
                        '.'
                    }
                })
                .collect();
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
mod mirror;
mod video;
pub use mirror::hot as pictures_move;
pub use mirror::tick as mirror;

fn hex(bytes: &[u8]) -> String {
    let mut s = String::new();
    for b in bytes {
        s += &format!("{b:02x} ");
    }
    s
}

/// Most bytes of one read from the dock.
const IN_MAX: usize = 4096;
/// Pages and bytes of one transfer to the dock, and the size of a packet on its pipe.
const OUT_PAGES: usize = 16;
const OUT_MAX: usize = OUT_PAGES * 4096;
const PACKET: usize = 1024;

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
    fn new(dma: crate::iommu::DmaDev, slot: u32, (dout, din): (u32, u32)) -> Option<Self> {
        Some(Self {
            slot,
            dout,
            din,
            obuf: dma_alloc(dma, OUT_PAGES)?,
            ibuf: dma_alloc(dma, 1)?,
            reading: false,
        })
    }

    /// Send `m`, in transfers of at most [`OUT_MAX`] bytes. A message whose length is a whole
    /// number of packets would not end on a short one: its last 16 bytes then go separately (what
    /// the vendor's driver does on this family).
    fn send(&mut self, hc: &mut super::Hc, m: &[u8]) -> Result<(), String> {
        let split = if !m.is_empty() && m.len() % PACKET == 0 {
            m.len() - 16
        } else {
            m.len()
        };
        for part in [&m[..split], &m[split..]] {
            for chunk in part.chunks(OUT_MAX) {
                // SAFETY: `obuf` is OUT_PAGES pages this link owns; a chunk is at most that long.
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        chunk.as_ptr(),
                        self.obuf as *mut u8,
                        chunk.len(),
                    )
                };
                hc.transfer(self.slot, self.dout, self.obuf, chunk.len(), 2000)
                    .ok_or_else(|| format!("{} of {} bytes not taken", chunk.len(), m.len()))?;
            }
        }
        Ok(())
    }

    /// The next frame from the dock within `ms` (`None`: nothing came). A read that timed out
    /// stays queued and is the one the next call waits for – a second one would let two frames
    /// land in the same page.
    fn recv(&mut self, hc: &mut super::Hc, ms: u64) -> Option<alloc::vec::Vec<u8>> {
        if !self.reading {
            let ring = hc.ring(self.slot, self.din)?;
            ring.push(
                self.ibuf,
                IN_MAX as u32,
                (super::TRB_NORMAL << 10) | (1 << 5),
            );
            super::w32(hc.db + u64::from(self.slot) * 4, self.din);
            self.reading = true;
        }
        let (slot, din) = (self.slot, self.din);
        let e = hc.wait_for(
            |e| e.typ() == super::EV_TRANSFER && e.slot() == slot && e.ep() == din,
            ms,
        )?;
        self.reading = false;
        if !matches!(e.code(), 1 | 13) {
            return None;
        }
        let n = IN_MAX - ((e.status & 0xff_ffff) as usize).min(IN_MAX);
        // SAFETY: `ibuf` is a page this link owns, the controller wrote `n` ≤ 4096 bytes of it.
        Some(unsafe { core::slice::from_raw_parts(self.ibuf as *const u8, n) }.to_vec())
    }
}

/// One DL3 chip in use: its pipe, the sealed channel and the picture streams of its connectors.
struct Dock {
    hc: usize,
    slot: u32,
    link: Link,
    channel: control::Channel,
    /// When the dock last heard from us on the sealed channel (it drops a silent session).
    beat: u64,
    /// The dock stopped taking messages.
    dead: bool,
    /// The picture streams of the two connectors, and which of them has a screen that was lit.
    streams: [Option<video::Stream>; 2],
    lit: [bool; 2],
}

/// A display function that was attached and waits for its session (opened from [`poll`], not
/// while the device is being attached).
struct Waiting {
    hc: usize,
    slot: u32,
    iface: u8,
    eps: (u32, u32),
}

static WAITING: spin::Mutex<alloc::vec::Vec<Waiting>> = spin::Mutex::new(alloc::vec::Vec::new());
static DOCKS: spin::Mutex<alloc::vec::Vec<Dock>> = spin::Mutex::new(alloc::vec::Vec::new());
/// Milliseconds between two heartbeats.
const BEAT_MS: u64 = 2000;

/// Note the display function of the device in `slot` (`iface`: its interface number, `eps`: the
/// configured control endpoints).
pub(super) fn attach(hc: &super::Hc, slot: u32, iface: u8, eps: (u32, u32)) {
    WAITING.lock().push(Waiting {
        hc: hc.index,
        slot,
        iface,
        eps,
    });
}

/// The device in `slot` left.
pub(super) fn remove(hc: &super::Hc, slot: u32) {
    WAITING
        .lock()
        .retain(|w| !(w.hc == hc.index && w.slot == slot));
    DOCKS
        .lock()
        .retain(|d| !(d.hc == hc.index && d.slot == slot));
}

/// From the driver's regular look at its controllers: open the session of one waiting display
/// function, and keep the open ones alive.
pub(super) fn poll(hc: &mut super::Hc) {
    let next = {
        let mut waiting = WAITING.lock();
        waiting
            .iter()
            .position(|w| w.hc == hc.index)
            .map(|i| waiting.remove(i))
    };
    if let Some(w) = next {
        match bring_up(hc, w.slot, w.iface, w.eps) {
            Ok(dock) => DOCKS.lock().push(dock),
            Err(e) => crate::kprintln!("[dl3] slot {}: bring-up failed: {e}", w.slot),
        }
        return;
    }
    let Some(mut docks) = DOCKS.try_lock() else {
        return;
    };
    let (now, index) = (crate::arch::uptime_ms(), hc.index);
    for d in docks
        .iter_mut()
        .filter(|d| d.hc == index && now > d.beat + BEAT_MS)
    {
        d.beat = now;
        if d.dead {
            continue;
        }
        // the heartbeat, and a status query (its answer carries the dock's own log)
        let beat = d
            .channel
            .say(hc, &mut d.link, 0x16, 0x75, &[0xe0, 0x2e])
            .and_then(|_| d.channel.say(hc, &mut d.link, 0x14, 0x0c, &[]));
        if let Err(e) = beat {
            crate::kprintln!(
                "[dl3] slot {}: the dock takes no more messages ({e}); session given up",
                d.slot
            );
            d.dead = true;
        }
    }
}

/// Open the session with a display function: the vendor requests, the three opening messages,
/// the dock's acknowledgment, the key exchange, the sealed channel, the connectors and their
/// screens; a screen that is there gets a mode and a picture.
fn bring_up(hc: &mut super::Hc, slot: u32, iface: u8, eps: (u32, u32)) -> Result<Dock, String> {
    let mut link = Link::new(hc.dma, slot, eps).ok_or("no memory")?;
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
        link.send(hc, m)
            .map_err(|e| format!("opening {}: {e}", i + 1))?;
    }
    let ack = link.recv(hc, 3000).ok_or("no acknowledgment")?;
    crate::kprintln!(
        "[dl3] slot {slot}: session acknowledged ({} bytes)",
        ack.len()
    );
    let session = ake::run(hc, &mut link)?;
    crate::kprintln!(
        "[dl3] slot {slot}: key exchange done, repeater={}, {} receiver byte(s)",
        session.repeater,
        session.receivers.len()
    );
    let mut channel = control::Channel::new(&session);
    let answers = control::open(hc, &mut link, &mut channel)?;
    crate::kprintln!("[dl3] slot {slot}: sealed channel open, {answers} verified answer(s)");
    let mut streams: [Option<video::Stream>; control::CONNECTORS as usize] = [None, None];
    for connector in 0..control::CONNECTORS {
        streams[usize::from(connector)] =
            head::authenticate(hc, &mut link, &mut channel, &session, connector)?
                .map(video::Stream::new);
    }
    // the vendor state request that commits the streams on this family, and its read-back
    hc.control(slot, 0x40, 0x24, 0, 0, 0, 0);
    hc.control(slot, 0xc1, 0x22, 1, 0, 28, link.ibuf);
    channel.drain(hc, &mut link, 30);
    let mut screens = [false; control::CONNECTORS as usize];
    for connector in 0..control::CONNECTORS {
        match head::edid(hc, &mut link, &mut channel, connector)? {
            Some(e) => {
                crate::kprintln!(
                    "[dl3] slot {slot} connector {connector}: {}",
                    head::describe_edid(&e)
                );
                screens[usize::from(connector)] = true;
            }
            None => crate::kprintln!("[dl3] slot {slot} connector {connector}: no EDID"),
        }
    }
    video::open_streams(hc, &mut link, &mut channel, &mut streams)?;
    let mut lit = [false; 2];
    if screens.iter().any(|s| *s) {
        match video::light(hc, &mut link, &mut channel, &mut streams, screens) {
            Ok(what) => {
                crate::kprintln!("[dl3] slot {slot}: {what}");
                lit = screens;
                mirror::offer();
            }
            Err(e) => crate::kprintln!("[dl3] slot {slot}: no picture: {e}"),
        }
    }
    Ok(Dock {
        hc: hc.index,
        slot,
        link,
        channel,
        beat: crate::arch::uptime_ms(),
        dead: false,
        streams,
        lit,
    })
}
