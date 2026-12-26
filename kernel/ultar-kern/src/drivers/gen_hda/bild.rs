//! Sound out of the monitor (HDMI, DisplayPort; OFFEN-PLAN 4.12): the controller's second codec, whose pins are the
//! graphics chip's plugs (`ultar_hda::digital`). Node `/dev/ultar/pcm-bild` (svcdev/pcm.rs), there while a monitor
//! that plays sound shows a picture (`intel_display::ton`); an output stream and a ring of its own, so that the
//! built-in microphone and speakers stay usable beside it.
//!
//! Off with the display's switch `ton`: then nothing here asks the codec for anything.

use super::strom::{Position, Ring, RING_PAGES};
use super::{r16, Hda, PcmError, FORMAT, GCAP, HDA, STATESTS};
use crate::drivers::intel_display::ton;
use crate::iommu::{dma_alloc, dma_free, DmaDev};
use alloc::vec::Vec;
use ultar_hda::digital::{self, Codec, Pin, Way};

/// Stream tag (output and input of the built-in codec have 1 and 2).
const TAG: u8 = 3;

/// The display's codec and the way to the monitor.
pub(super) struct Bild {
    codec: u8,
    pins: Vec<Pin>,
    pub(super) ring: Ring,
    /// Open: the way, and the monitor it leads to (`ton::sink`).
    open: Option<(Way, u64)>,
}

impl Bild {
    /// A program holds the node.
    pub(super) fn in_use(&self) -> bool {
        self.open.is_some()
    }
}

/// One codec of the controller as `ultar_hda` talks to it.
struct Line<'a> {
    hda: &'a mut Hda,
    codec: u8,
}

impl Codec for Line<'_> {
    fn ask(&mut self, node: u8, verb: u32) -> Option<u32> {
        let own = core::mem::replace(&mut self.hda.codec, self.codec);
        let answer = self.hda.cmd(node, verb).ok();
        self.hda.codec = own;
        answer
    }
}

impl Hda {
    /// Looks for the display's codec once a monitor plays sound: a controller that came up before the display's
    /// clock ran does not see it and is started anew, unless a program holds it.
    fn look(&mut self) {
        let others = |h: &Hda| r16(h.m + STATESTS) & 0x7fff & !(1 << h.codec);
        if others(self) == 0 && !self.offen.any() && self.neustart().is_err() {
            return;
        }
        let codecs = others(self);
        let gcap = r16(self.m + GCAP);
        let (iss, oss) = (u64::from(gcap >> 8 & 0xf), gcap >> 12 & 0xf);
        if oss < 2 {
            return;
        }
        for codec in (0..15u8).filter(|c| codecs & 1 << c != 0) {
            let mut line = Line { hda: self, codec };
            digital::wake(&mut line);
            let pins = digital::pins(&mut line);
            if pins.is_empty() {
                continue;
            }
            let dma = DmaDev::of(self.neu.device());
            let Some(bdl) = dma_alloc(dma, 1) else { return };
            let Some(buf) = dma_alloc(dma, RING_PAGES) else { return dma_free(bdl, 1) };
            self.tell(codec, &pins);
            // the second output stream
            let ring = Ring::new(self.m + 0x80 + (iss + 1) * 0x20, bdl, buf);
            self.bild = Some(Bild { codec, pins, ring, open: None });
            return;
        }
    }

    /// For the log: the plugs, and what the codec sees at the one the monitor should be at.
    fn tell(&mut self, codec: u8, pins: &[Pin]) {
        let nodes: Vec<u8> = pins.iter().map(|p| p.node).collect();
        let Some((_, port, _)) = ton::sink() else { return };
        let Some(node) = digital::intel_pin(port).filter(|n| nodes.contains(n)) else {
            crate::kprintln!("[hda] codec {codec}: plugs {nodes:?} of the display, none for port {port}");
            return;
        };
        let at = digital::sense(&mut Line { hda: self, codec }, node);
        crate::kprintln!("[hda] codec {codec}: plugs {nodes:?} of the display, port {port} is {node}: {at:?}");
    }

    /// The controller was reset: its codec forgot the way, an open stream starts again.
    pub(super) fn bild_again(&mut self) {
        let Some(b) = self.bild.as_mut() else { return };
        if b.open.take().is_some() {
            let _ = self.bild_open();
        }
    }

    fn bild_open(&mut self) -> Result<(), PcmError> {
        let (serial, port, eld) = ton::sink().ok_or(PcmError::Gone)?;
        let b = self.bild.as_ref().ok_or(PcmError::Gone)?;
        if b.open.is_some() {
            return Err(PcmError::Busy);
        }
        let node = digital::intel_pin(port).ok_or(PcmError::Gone)?;
        let pin = b.pins.iter().find(|p| p.node == node).cloned().ok_or(PcmError::Gone)?;
        let mut line = Line { codec: b.codec, hda: self };
        digital::wake(&mut line);
        let way = digital::play(&mut line, &pin, eld.plug, TAG, FORMAT).ok_or(PcmError::Gone)?;
        if let Some(b) = self.bild.as_mut() {
            b.ring.start(TAG);
            b.open = Some((way, serial));
        }
        Ok(())
    }

    pub(super) fn bild_close(&mut self) {
        let Some(b) = self.bild.as_mut() else { return };
        b.ring.stop();
        if let Some((way, _)) = b.open.take() {
            let codec = b.codec;
            digital::stop(&mut Line { hda: self, codec }, &way);
        }
    }

    /// The ring while the monitor it was opened for is there.
    fn bild_ring(&mut self) -> Option<&mut Ring> {
        let b = self.bild.as_mut()?;
        let (serial, ..) = ton::sink()?;
        b.open.filter(|o| o.1 == serial)?;
        Some(&mut b.ring)
    }
}

/// Whether the node exists: a monitor plays sound and the codec has its plug.
pub fn present() -> bool {
    let Some((_, port, _)) = ton::sink() else { return false };
    let node = digital::intel_pin(port);
    let g = HDA.lock();
    let bild = g.as_ref().and_then(|h| h.bild.as_ref());
    bild.is_some_and(|b| b.pins.iter().any(|p| Some(p.node) == node))
}

/// Opens the stream for one program.
pub fn open() -> Result<(), PcmError> {
    HDA.lock().as_mut().ok_or(PcmError::Gone)?.bild_open()
}

/// The program let go.
pub fn close() {
    if let Some(h) = HDA.lock().as_mut() {
        h.bild_close();
    }
}

/// Queues sound; `None`: the monitor it was opened for is gone.
pub fn write(data: &[u8]) -> Option<usize> {
    Some(HDA.lock().as_mut()?.bild_ring()?.write(data))
}

/// Whether the output has room (or an error waits).
pub fn writable() -> bool {
    HDA.lock().as_mut().and_then(|h| h.bild_ring().map(Ring::writable)).unwrap_or(true)
}

/// Where the stream is; `None`: the monitor is gone.
pub fn position() -> Option<Position> {
    let mut g = HDA.lock();
    let ring = g.as_mut()?.bild_ring()?;
    ring.writable();
    Some(Position::of_rings(ring.place(), (0, 0)))
}

/// About once a second (`neustart::watch`): a monitor plays sound and nobody looked for its codec yet.
pub(super) fn look(h: &mut Hda) {
    if h.bild.is_none() && !h.looked && ton::sink().is_some() {
        h.looked = true;
        h.look();
        if h.bild.is_none() {
            crate::kprintln!("[hda] no codec of the display (codecs {:#x})", r16(h.m + STATESTS));
        }
    }
}
