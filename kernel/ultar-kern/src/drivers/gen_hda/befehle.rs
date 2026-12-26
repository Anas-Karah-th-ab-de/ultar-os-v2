//! The command ring (CORB) and the answer ring (RIRB) of the controller, and the verbs sent through them
//! („High Definition Audio Specification 1.0a“ 4.4 and 7).

use super::{r16, r32, r8, w16, w32, w8, wait, Hda};
use crate::driver::Result;
use alloc::format;

const CORBLBASE: u64 = 0x40;
const CORBUBASE: u64 = 0x44;
const CORBWP: u64 = 0x48;
const CORBRP: u64 = 0x4a;
const CORBCTL: u64 = 0x4c;
const CORBSIZE: u64 = 0x4e;
const RIRBLBASE: u64 = 0x50;
const RIRBUBASE: u64 = 0x54;
const RIRBWP: u64 = 0x58;
const RINTCNT: u64 = 0x5a;
const RIRBCTL: u64 = 0x5c;
const RIRBSTS: u64 = 0x5d;
const RIRBSIZE: u64 = 0x5e;
/// Bit of an answer's upper word: the codec sent it without being asked (4.4.2.1).
const UNASKED: u32 = 1 << 4;

/// The rings of the codec commands and answers, in one page (`corb` is its address).
#[derive(Clone, Copy)]
pub(super) struct Befehlsringe {
    pub(super) corb: u64,
    rirb: u64,
    n_corb: u16,
    n_rirb: u16,
    /// Where the driver reads the next answer.
    rp: u16,
    /// A codec said something without being asked.
    said: bool,
    /// The last command got no answer.
    pub(super) deaf: bool,
}

/// Ringgröße aus dem Größenregister wählen (größte unterstützte): Bits 4..6 = 2/16/256 Einträge möglich
fn ring(reg: u64) -> u16 {
    let cap = r8(reg) >> 4;
    let (sel, n) = if cap & 4 != 0 {
        (2, 256)
    } else if cap & 2 != 0 {
        (1, 16)
    } else {
        (0, 2)
    };
    w8(reg, (r8(reg) & !3) | sel);
    n
}

/// Both rings stop.
pub(super) fn halt(m: u64) {
    w8(m + CORBCTL, 0);
    w8(m + RIRBCTL, 0);
}

/// CORB (Befehle) und RIRB (Antworten) in der Seite `ringe` einrichten und starten.
pub(super) fn befehlsringe(m: u64, ringe: u64) -> Befehlsringe {
    // CORB (Befehle) und RIRB (Antworten) in einer Seite: 1 KB + 2 KB
    halt(m);
    wait(|| r8(m + CORBCTL) & 2 == 0, 20);
    let n_corb = ring(m + CORBSIZE);
    let n_rirb = ring(m + RIRBSIZE);
    let (corb, rirb) = (ringe, ringe + 2048);
    w32(m + CORBLBASE, corb as u32);
    w32(m + CORBUBASE, (corb >> 32) as u32);
    w16(m + CORBWP, 0);
    w16(m + CORBRP, 0x8000);
    wait(|| r16(m + CORBRP) & 0x8000 != 0, 10);
    w16(m + CORBRP, 0);
    wait(|| r16(m + CORBRP) & 0x8000 == 0, 10);
    w32(m + RIRBLBASE, rirb as u32);
    w32(m + RIRBUBASE, (rirb >> 32) as u32);
    w16(m + RIRBWP, 0x8000);
    w16(m + RINTCNT, 1);
    w8(m + RIRBSTS, 0x05);
    // RINTCTL an: der Controller zählt Antworten und meldet sie in RIRBSTS (wird nach jeder Antwort quittiert);
    // eine Unterbrechung entsteht nicht, weil INTCTL aus ist (Abfragebetrieb)
    w8(m + RIRBCTL, 3);
    w8(m + CORBCTL, 2);
    Befehlsringe { corb, rirb, n_corb, n_rirb, rp: 0, said: false, deaf: false }
}

impl Hda {
    /// The next answer that came, and whether the codec sent it unasked. Acknowledged first (else the controller stops
    /// after RINTCNT of them): one that comes from now on is reported again.
    fn answer(&mut self) -> Option<(u32, bool)> {
        let r = &mut self.ringe;
        w8(self.m + RIRBSTS, 0x05);
        if r16(self.m + RIRBWP) & 0xff == r.rp {
            return None;
        }
        r.rp = (r.rp + 1) % r.n_rirb;
        let at = r.rirb + u64::from(r.rp) * 8;
        Some((r32(at), r32(at + 4) & UNASKED != 0))
    }

    /// Whether a codec said something without being asked since the last look: something was plugged in or pulled out.
    /// Answers that came too late go as well. (At most one ring of them: a controller that is gone reads all ones.)
    pub(super) fn said(&mut self) -> bool {
        let mut said = core::mem::take(&mut self.ringe.said);
        for _ in 0..self.ringe.n_rirb {
            let Some((_, unasked)) = self.answer() else { break };
            said |= unasked;
        }
        said
    }

    /// Verb (20 Bit) an einen Knoten senden, Antwort aus dem RIRB holen
    pub(super) fn cmd(&mut self, nid: u8, verb: u32) -> Result<u32> {
        let m = self.m;
        self.ringe.said = self.said();
        let wort = (self.codec as u32) << 28 | (nid as u32) << 20 | (verb & 0xf_ffff);
        let wp = ((r16(m + CORBWP) & 0xff) + 1) % self.ringe.n_corb;
        w32(self.ringe.corb + wp as u64 * 4, wort);
        w16(m + CORBWP, wp);
        let mut answer = None;
        wait(
            || {
                match self.answer() {
                    Some((_, true)) => self.ringe.said = true,
                    Some((v, false)) => answer = Some(v),
                    None => {}
                }
                answer.is_some()
            },
            100,
        );
        self.ringe.deaf = answer.is_none();
        answer.ok_or_else(|| format!("Codec {} antwortet nicht (Knoten {nid}, Verb {verb:#x})", self.codec))
    }
}
