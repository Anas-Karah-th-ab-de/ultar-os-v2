//! The command ring (CORB) and the answer ring (RIRB) of the controller, and the verbs sent through them
//! („High Definition Audio Specification 1.0a“ 4.4 and 7).

use super::{r16, r32, r8, w16, w32, w8, wait, Hda};
use crate::driver::Result;
use alloc::format;
use alloc::vec::Vec;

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

/// The rings of the codec commands and answers, in one page (`corb` is its address).
#[derive(Clone, Copy)]
pub(super) struct Befehlsringe {
    pub(super) corb: u64,
    rirb: u64,
    n_corb: u16,
    n_rirb: u16,
    /// Where the driver reads the next answer.
    rp: u16,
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
    Befehlsringe { corb, rirb, n_corb, n_rirb, rp: 0 }
}

impl Hda {
    /// Verb (20 Bit) an einen Knoten senden, Antwort aus dem RIRB holen
    pub(super) fn cmd(&mut self, nid: u8, verb: u32) -> Result<u32> {
        let m = self.m;
        let wort = (self.codec as u32) << 28 | (nid as u32) << 20 | (verb & 0xf_ffff);
        let wp = ((r16(m + CORBWP) & 0xff) + 1) % self.ringe.n_corb;
        w32(self.ringe.corb + wp as u64 * 4, wort);
        w16(m + CORBWP, wp);
        let rp = self.ringe.rp;
        if !wait(|| r16(m + RIRBWP) & 0xff != rp, 100) {
            return Err(format!("Codec {} antwortet nicht (Knoten {nid}, Verb {verb:#x})", self.codec));
        }
        self.ringe.rp = (self.ringe.rp + 1) % self.ringe.n_rirb;
        let v = r32(self.ringe.rirb + self.ringe.rp as u64 * 8);
        // Antwort bestätigen (sonst hält der Controller nach RINTCNT Antworten an)
        w8(m + RIRBSTS, 0x05);
        Ok(v)
    }
    pub(super) fn param(&mut self, nid: u8, id: u8) -> Result<u32> {
        self.cmd(nid, 0xF_0000 | id as u32)
    }
    /// Verbindungsliste eines Knotens (Abschnitt 7.3.3.3), Bereiche aufgelöst
    pub(super) fn verbindungen(&mut self, nid: u8) -> Vec<u8> {
        let mut aus = Vec::new();
        let Ok(len) = self.param(nid, 0x0e) else { return aus };
        let lang = len & 0x80 != 0;
        let n = (len & 0x7f) as usize;
        let je = if lang { 2 } else { 4 };
        let mut i = 0;
        while i < n {
            let Ok(r) = self.cmd(nid, 0xF_0200 | i as u32) else { break };
            for k in 0..je {
                if i + k >= n {
                    break;
                }
                let e = if lang { (r >> (16 * k)) & 0xffff } else { (r >> (8 * k)) & 0xff };
                let bereich = if lang { e & 0x8000 != 0 } else { e & 0x80 != 0 };
                let id = (if lang { e & 0x7fff } else { e & 0x7f }) as u8;
                match aus.last().copied() {
                    Some(l) if bereich => (l + 1..=id).for_each(|x| aus.push(x)),
                    _ => aus.push(id),
                }
            }
            i += je;
        }
        aus
    }
}
