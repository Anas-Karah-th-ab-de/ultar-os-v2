//! Sound out of the monitor (HDMI, DisplayPort; OFFEN-PLAN 4.12): the controller's second codec, whose pins are the
//! graphics chip's plugs (`ultar_hda::digital`). Node `/dev/ultar/pcm-bild` (svcdev/pcm.rs), there while a monitor
//! that plays sound shows a picture (`intel_display::ton`); an output stream and a ring of its own, so that the
//! built-in microphone and speakers stay usable beside it.
//!
//! Without a monitor that plays, or with the display's word `-ton`, nothing here asks the codec for anything.

use super::strom::{Position, Ring, RING_PAGES};
use super::wege::Line;
use super::{r16, Hda, PcmError, FORMAT, GCAP, HDA, STATESTS};
use crate::drivers::intel_display::ton;
use crate::iommu::{dma_alloc, dma_free, DmaDev};
use alloc::vec::Vec;
use ultar_hda::digital::{self, Pin, Way};

/// Stream tag (output and input of the built-in codec have 1 and 2).
const TAG: u8 = 3;

/// The display's codec and the way to the monitor.
pub(super) struct Bild {
    codec: u8,
    /// Its plugs; none: it is not there, or does not answer.
    pins: Vec<Pin>,
    /// The clock it came up with (`ton::clock`).
    clock: u32,
    pub(super) ring: Ring,
    /// Open: the way, and the monitor it leads to (`ton::sink`).
    open: Option<(Way, u64)>,
}

impl Bild {
    /// A program holds the node.
    pub(super) fn in_use(&self) -> bool {
        self.open.is_some()
    }

    /// The registers of its stream while that plays to the monitor it was opened for.
    pub(super) fn playing(&self) -> Option<u64> {
        let (serial, ..) = ton::sink()?;
        self.open.filter(|o| o.1 == serial).map(|_| self.ring.sd)
    }
}

impl Hda {
    /// The display's codec among the others at this controller, and its plugs.
    fn display_codec(&mut self) -> Option<(u8, Vec<Pin>)> {
        let others = r16(self.m + STATESTS) & 0x7fff & !(1 << self.codec);
        (0..15u8).filter(|c| others & 1 << c != 0).find_map(|codec| {
            let mut line = Line { hda: self, codec };
            digital::wake(&mut line);
            let pins = digital::pins(&mut line);
            (!pins.is_empty()).then_some((codec, pins))
        })
    }

    /// The second output stream and a ring for it; `None`: the controller has one stream only, or there is no memory.
    fn second_ring(&self) -> Option<Ring> {
        let gcap = r16(self.m + GCAP);
        let (iss, oss) = (u64::from(gcap >> 8 & 0xf), gcap >> 12 & 0xf);
        if oss < 2 {
            return None;
        }
        let dma = DmaDev::of(self.neu.device());
        let bdl = dma_alloc(dma, 1)?;
        let Some(buf) = dma_alloc(dma, RING_PAGES) else {
            dma_free(bdl, 1);
            return None;
        };
        Some(Ring::new(self.m + 0x80 + (iss + 1) * 0x20, bdl, buf))
    }

    /// Looks for the display's codec. One whose clock (`clock`) started after this controller did not say that it is there,
    /// and one that lost its power knows nothing any more: then the controller starts anew. (A program that plays notices a
    /// short gap.)
    fn look(&mut self, clock: u32) {
        let before = self.bild.take();
        before.iter().for_each(|b| b.ring.stop());
        let mut found = if before.is_none() { self.display_codec() } else { None };
        if found.is_none() && self.neustart().is_ok() {
            found = self.display_codec();
        }
        let Some((codec, pins)) = found else {
            crate::kprintln!("[hda] no codec of the display (codecs {:#x})", r16(self.m + STATESTS));
            self.bild = before.map(|b| Bild { pins: Vec::new(), clock, ..b });
            return;
        };
        self.tell(codec, &pins);
        // (who still holds the stream of before learns with the next sound that its monitor is gone)
        let (ring, open) = match before {
            Some(b) => (b.ring, b.open),
            None => match self.second_ring() {
                Some(ring) => (ring, None),
                None => return,
            },
        };
        self.bild = Some(Bild { codec, pins, clock, ring, open });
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

    /// The controller was reset: its codec forgot the way, an open stream starts again and counts on.
    pub(super) fn bild_again(&mut self) {
        let Some((way, _)) = self.bild.as_mut().and_then(|b| b.open.take()) else { return };
        if self.bild_open(Ring::again).is_err() {
            // (its holder learns it with the next sound, and closes it)
            self.bild.iter_mut().for_each(|b| b.open = Some((way, 0)));
        }
    }

    fn bild_open(&mut self, start: fn(&mut Ring, u8)) -> Result<(), PcmError> {
        let (serial, port, eld) = ton::sink().ok_or(PcmError::Gone)?;
        let b = self.bild.as_ref().ok_or(PcmError::Gone)?;
        if b.open.is_some() {
            return Err(PcmError::Busy);
        }
        let node = digital::intel_pin(port).ok_or(PcmError::Gone)?;
        let pin = b.pins.iter().find(|p| p.node == node).cloned().ok_or(PcmError::Gone)?;
        let mut line = Line { codec: b.codec, hda: self };
        digital::wake(&mut line);
        let way = digital::play(&mut line, &pin, eld.plug, TAG, FORMAT);
        let b = self.bild.as_mut().ok_or(PcmError::Gone)?;
        let Some(way) = way else {
            // (it is silent: there is no node until it was looked for anew, and the sound goes elsewhere)
            b.pins.clear();
            self.looked = (0, 0);
            return Err(PcmError::Gone);
        };
        start(&mut b.ring, TAG);
        b.open = Some((way, serial));
        Ok(())
    }

    pub(super) fn bild_close(&mut self) {
        let Some(b) = self.bild.as_mut() else { return };
        b.ring.stop();
        // (a codec without its clock does not answer, and every silence takes its time)
        let answers = ton::clock() == Some(b.clock);
        if let Some((way, _)) = b.open.take().filter(|_| answers) {
            let codec = b.codec;
            digital::stop(&mut Line { hda: self, codec }, &way);
        }
    }

    /// The ring while the monitor it was opened for is there.
    fn bild_ring(&mut self) -> Option<&mut Ring> {
        self.bild.as_mut().filter(|b| b.playing().is_some()).map(|b| &mut b.ring)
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
    HDA.lock().as_mut().ok_or(PcmError::Gone)?.bild_open(Ring::start)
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

/// About once a second (`neustart::watch`): a monitor plays sound. Its codec is looked for when nobody did since its clock
/// runs; one that was not there with every monitor that comes, one that fell silent as often as the card may start anew.
pub(super) fn look(h: &mut Hda, now: u64) {
    let (Some(clock), Some((serial, ..))) = (ton::clock(), ton::sink()) else { return };
    let same = h.bild.as_ref().filter(|b| b.clock == clock);
    if same.is_some_and(|b| !b.pins.is_empty()) || h.looked == (clock, serial) {
        return;
    }
    let silent = same.is_some() && h.looked == (0, 0);
    if silent && !h.neu.versuche.noch_einmal(now) {
        return;
    }
    h.looked = (clock, serial);
    h.look(clock);
}
