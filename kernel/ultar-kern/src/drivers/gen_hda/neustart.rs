//! The card set up again while a program holds it (OFFEN-PLAN 7.18): a running output that does not move, or a controller
//! that reads all ones, is reset and gets everything it knew back – command rings, the way through the codec, the
//! streams. The program notices a short gap; before 24.12.2026 the sound was gone until the machine was started
//! again. At most three times in ten minutes.

use super::bild::Bild;
use super::{befehlsringe, r16, r32, w32, wait, Hda, GCTL, HDA, INTCTL, STATESTS};
use crate::driver::Result;
use crate::pci::PciDev;
use ultar_ringe::neustart::Versuche;
use ultar_ringe::wache::{Wache, TON_MS};

/// What a restart needs: the device, the watch over the output, the restarts so far.
pub(super) struct Neuanfang {
    dev: PciDev,
    wache: Wache,
    pub(super) versuche: Versuche,
}

impl Neuanfang {
    pub(super) fn new(d: &PciDev) -> Neuanfang {
        Neuanfang { dev: d.clone(), wache: Wache::default(), versuche: Versuche::default() }
    }

    pub(super) fn device(&self) -> &PciDev {
        &self.dev
    }
}

/// The controller through its reset (4.2.2): CRST 0 → 1, then the codecs need at least 521 µs.
pub(super) fn zuruecksetzen(m: u64) -> Result<()> {
    w32(m + GCTL, r32(m + GCTL) & !1);
    if !wait(|| r32(m + GCTL) & 1 == 0, 100) {
        return Err("ruecksetzen haengt".into());
    }
    crate::arch::sleep_us(200);
    w32(m + GCTL, r32(m + GCTL) | 1);
    if !wait(|| r32(m + GCTL) & 1 != 0, 100) {
        return Err("controller kommt nicht aus dem ruecksetzen".into());
    }
    crate::arch::sleep_us(2000);
    w32(m + INTCTL, 0);
    // a codec may say something without being asked (3.3.7: UNSOL)
    w32(m + GCTL, r32(m + GCTL) | 1 << 8);
    Ok(())
}

impl Hda {
    /// Whether the card stands still although a program plays: the position of the output is where it was a second ago,
    /// and does not move while it is watched for a moment (a running ring can be at the same place by chance). Looked at is
    /// the built-in output, while that is closed the monitor's.
    fn steht(&mut self, now: u64) -> bool {
        if r32(self.m + GCTL) == u32::MAX {
            return true;
        }
        let own = self.offen.plays().then_some(self.out.sd);
        let playing = own.or_else(|| self.bild.as_ref().and_then(Bild::playing));
        let sd = playing.unwrap_or(self.out.sd);
        let at = r32(sd + 4);
        self.neu.wache.blick(now, playing.is_some(), at as u64, TON_MS) && !wait(|| r32(sd + 4) != at, 60)
    }

    /// Resets the controller and sets it up as it was: rings, codec, streams of the program that holds it.
    pub(super) fn neustart(&mut self) -> Result<()> {
        self.neu.dev.enable();
        zuruecksetzen(self.m)?;
        self.ringe = befehlsringe(self.m, self.ringe.corb);
        if !wait(|| r16(self.m + STATESTS) & (1 << self.codec) != 0, 100) {
            return Err("codec meldet sich nicht".into());
        }
        self.ways_again();
        if self.ringe.deaf {
            return Err("codec antwortet nicht".into());
        }
        self.pcm_start(self.offen, true);
        self.bild_again();
        Ok(())
    }
}

/// About once a second (`devices/recover.rs`): a card that stands still starts anew.
pub fn watch(now: u64) {
    let Some(mut g) = HDA.try_lock() else { return };
    let Some(h) = g.as_mut() else { return };
    super::bild::look(h, now);
    if !h.steht(now) {
        // (a codec that does not answer is asked again when a program plays)
        if !h.ringe.deaf {
            h.look_at_sockets();
        }
        return;
    }
    if !h.neu.versuche.noch_einmal(now) {
        h.neu.wache = Wache::default();
        return;
    }
    match h.neustart() {
        Ok(()) => crate::kprintln!("[hda] {}: Ausgabe stand still, Controller neu gestartet", h.name),
        Err(e) => crate::kprintln!("[hda] {}: Ausgabe steht still, Neustart scheitert: {e}", h.name),
    }
}

/// Test kernels only (`testfehler stumm`): the controller forgets everything, the driver learns nothing of it.
pub fn mute() -> bool {
    HDA.lock().as_ref().is_some_and(|h| zuruecksetzen(h.m).is_ok())
}
