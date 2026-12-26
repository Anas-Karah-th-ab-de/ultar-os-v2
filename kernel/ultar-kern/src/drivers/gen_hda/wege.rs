//! The ways through the built-in codec (`ultar_hda::ways`; OFFEN-PLAN 4.25): what is in the socket decides where the card
//! plays and what it hears, until somebody chooses (`/dev/ultar/pcm-weg`, svcdev/pcm.rs). A codec says by itself that
//! something was plugged in or pulled out ([`Hda::said`]): that is noticed with the next piece of sound. Once a second
//! the socket is asked besides ([`super::watch`]) – not every codec speaks unasked, and nobody may be playing.

use super::strom::{TAG_IN, TAG_OUT};
use super::{Hda, FORMAT, HDA};
use alloc::string::String;
use ultar_hda::digital::Codec;
use ultar_hda::ways::{Streams, Ways, Wish};

/// One codec of the controller as `ultar_hda` talks to it.
pub(super) struct Line<'a> {
    pub(super) hda: &'a mut Hda,
    pub(super) codec: u8,
}

impl Codec for Line<'_> {
    fn ask(&mut self, node: u8, verb: u32) -> Option<u32> {
        let own = core::mem::replace(&mut self.hda.codec, self.codec);
        let answer = self.hda.cmd(node, verb).ok();
        self.hda.codec = own;
        answer
    }

    fn pause(&mut self, ms: u32) {
        crate::arch::sleep_us(u64::from(ms) * 1000);
    }
}

impl Hda {
    fn streams(&self) -> Streams {
        Streams { format: FORMAT, out: TAG_OUT, inn: self.inn.as_ref().map(|_| TAG_IN) }
    }

    /// `f` with the ways and the codec they lead through.
    fn with_ways<R>(&mut self, f: impl FnOnce(&mut Ways, &mut Line<'_>) -> R) -> Option<R> {
        let mut ways = self.ways.take()?;
        let codec = self.codec;
        let out = f(&mut ways, &mut Line { hda: self, codec });
        self.ways = Some(ways);
        Some(out)
    }

    /// Finds the ways of codec `self.codec` and switches them on.
    pub(super) fn find_ways(&mut self) -> Option<&Ways> {
        let (codec, streams) = (self.codec, self.streams());
        self.ways = Ways::find(&mut Line { hda: self, codec }, streams);
        self.ways.as_ref()
    }

    /// The controller was reset: the codec forgot everything, what somebody chose stays.
    pub(super) fn ways_again(&mut self) {
        let streams = self.streams();
        self.with_ways(|w, line| w.switch_on(line, streams));
    }

    /// The converters carry the streams, before one starts.
    pub(super) fn carry(&mut self) {
        let streams = self.streams();
        self.with_ways(|w, line| w.carry(line, streams));
    }

    /// Whether there is something to hear with.
    pub(super) fn records(&self) -> bool {
        self.ways.as_ref().is_some_and(|w| w.adc.is_some())
    }

    /// Asks the sockets; the sound follows what was plugged in or pulled out.
    pub(super) fn look_at_sockets(&mut self) {
        if self.with_ways(|w, line| w.look(line)) == Some(true) {
            self.tell_ways();
        }
    }

    fn tell_ways(&self) {
        if let Some(w) = &self.ways {
            let inn = w.inn.as_ref().map_or(0, |side| side.pin());
            crate::kprintln!("[hda] {}: spielt an Pin {}, hoert an Pin {inn}", self.name, w.out.pin());
        }
    }
}

/// Somebody chooses which end of the card plays and which one hears (`None`: as it is). `false`: no card of this driver.
pub fn choose(out: Option<Wish>, inn: Option<Wish>) -> bool {
    let mut g = HDA.lock();
    let Some(h) = g.as_mut() else { return false };
    if h.with_ways(|w, line| w.choose(line, out, inn)) == Some(true) {
        h.tell_ways();
    }
    true
}

/// The card for `/proc/ultar/ton`: whether it records, what is behind its pins (`None`: no card).
pub fn about() -> Option<(bool, String)> {
    let g = HDA.lock();
    let ways = g.as_ref().and_then(|h| h.ways.as_ref()).map(|w| (w.adc.is_some(), w.about()));
    drop(g);
    ways.or_else(|| crate::drivers::gen_ac97::pcm_present().then(|| (true, String::new())))
}
