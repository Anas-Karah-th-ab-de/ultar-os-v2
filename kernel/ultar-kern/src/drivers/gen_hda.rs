//! Ultar-Kern – Treiber „gen-hda“ (Treiber-Werkstatt).
//! Gerät: Intel High Definition Audio (Klasse 04.03) · Norm: „High Definition Audio Specification 1.0a“ (Intel, offen):
//! Abschnitt 3 (Register), 4.4 (CORB/RIRB), 4.5 (Ströme, Pufferliste), 7 (Codec-Verben und -Parameter).
//! Umfang: Controller zurücksetzen, Codecs über CORB/RIRB befragen, ihre Wege zwischen Pins und Wandlern einschalten
//! (`gen_hda/wege.rs`: Lautsprecher und Mikrofon, dazu die Buchsen), ein Ausgabestrom 48 kHz / 16 Bit / Stereo im
//! Abfragebetrieb. Schnittstelle: `spiele()`, `ton()`.
//! Dazu laufende Ströme für Programme (`/dev/ultar/pcm`, svcdev/pcm.rs): Ausgabe und Eingabe
//! (Mikrofon oder Line-In) als Ringe, siehe `gen_hda/strom.rs`.
//! Auftrag: werkstatt/auftraege/hda.md · Status: ausgeschrieben, in QEMU (ich9-intel-hda + hda-duplex) geprüft.

use crate::driver::{Driver, Result};
use crate::iommu::{dma_alloc, dma_free, DmaDev};
use crate::pci::PciDev;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;
use ultar_hda::ways::Ways;
use ultar_ringe::richtung::Dirs;

mod befehle;
pub mod bild;
pub mod irq;
mod neustart;
mod strom;
mod wege;
pub use neustart::{mute, watch};
pub use strom::Position;
pub use wege::{about, choose};
use befehle::{befehlsringe, Befehlsringe};
use strom::Ring;

pub struct Drv;
pub static DRV: Drv = Drv;

const GCAP: u64 = 0x00;
const GCTL: u64 = 0x08;
const STATESTS: u64 = 0x0e;
const INTCTL: u64 = 0x20;

/// Abspielpuffer: 64 Seiten = 256 KB ≈ 1,36 s bei 48 kHz/16 Bit/Stereo
const BUF_SEITEN: usize = 64;
const RATE: u64 = 48_000;
/// 48 kHz, 16 Bit, 2 Kanäle (Abschnitt 3.7.1)
const FORMAT: u16 = 0x0011;

struct Hda {
    m: u64,
    ringe: Befehlsringe,
    codec: u8,
    /// The ways through that codec (`None`: not found yet).
    ways: Option<Ways>,
    name: String,
    /// Output ring for programs (first pages of `buf`, same buffer list).
    out: Ring,
    /// Input ring, if the controller has one.
    inn: Option<Ring>,
    /// A program holds `/dev/ultar/pcm`.
    offen: Dirs,
    neu: neustart::Neuanfang,
    /// The codec of the display beside this controller, once it was found.
    bild: Option<bild::Bild>,
    /// For which clock and which sound of a monitor it was looked for last (`ton::clock`, `ton::sink`); zeros: for none, or
    /// it fell silent since.
    looked: (u32, u64),
}

static HDA: Mutex<Option<Hda>> = Mutex::new(None);

/// Volatile access of width `T`: in this driver `a` is always the controller's BAR0 (mapped uncached
/// by the PCI scan) plus a register offset (global, stream descriptor `sd`), or a field of its
/// own DMA pages (CORB/RIRB, buffer descriptor lists) – mapped and naturally aligned.
fn rd<T: Copy>(a: u64) -> T {
    // SAFETY: see above.
    unsafe { core::ptr::read_volatile(a as *const T) }
}
fn wr<T: Copy>(a: u64, v: T) {
    // SAFETY: as for `rd`.
    unsafe { core::ptr::write_volatile(a as *mut T, v) }
}
fn r8(a: u64) -> u8 {
    rd(a)
}
fn w8(a: u64, v: u8) {
    wr(a, v)
}
fn r16(a: u64) -> u16 {
    rd(a)
}
fn w16(a: u64, v: u16) {
    wr(a, v)
}
fn r32(a: u64) -> u32 {
    rd(a)
}
fn w32(a: u64, v: u32) {
    wr(a, v)
}

fn wait(mut f: impl FnMut() -> bool, ms: u64) -> bool {
    let end = crate::arch::uptime_ms() + ms;
    while crate::arch::uptime_ms() <= end {
        if f() {
            return true;
        }
        crate::arch::pause();
    }
    f()
}

impl Hda {
    /// Abtastwerte (16 Bit, Stereo verschachtelt) abspielen; wartet bis zum Ende. Liefert gespielte Bytes.
    fn spiele(&mut self, werte: &[i16]) -> Result<usize> {
        if self.offen.any() {
            // a program holds the streams (/dev/ultar/pcm): nothing is played
            return Ok(0);
        }
        let bytes = (werte.len() * 2).min(BUF_SEITEN * 4096) & !7;
        if bytes < 16 {
            return Ok(0);
        }
        // SAFETY: `bytes <= 2 * werte.len()` and `<= BUF_SEITEN * 4096`, the size of the output stream's
        // DMA buffer; the stream is stopped below before the device reads it again.
        unsafe { core::ptr::copy_nonoverlapping(werte.as_ptr() as *const u8, self.out.buf as *mut u8, bytes) };
        let (sd, bdl, buf) = (self.out.sd, self.out.bdl, self.out.buf);
        // Strom anhalten und zurücksetzen (3.3.35)
        w8(sd, r8(sd) & !2);
        wait(|| r8(sd) & 2 == 0, 20);
        w8(sd, 1);
        wait(|| r8(sd) & 1 != 0, 20);
        w8(sd, 0);
        wait(|| r8(sd) & 1 == 0, 20);
        // Pufferliste: mindestens zwei Einträge; Meldung (IOC) am Ende des letzten
        let halb = (bytes / 2) & !3;
        wr(bdl, buf);
        wr(bdl + 8, halb as u64);
        wr(bdl + 16, buf + halb as u64);
        wr(bdl + 24, (bytes - halb) as u64 | 1 << 32);
        w32(sd + 0x18, bdl as u32);
        w32(sd + 0x1c, (bdl >> 32) as u32);
        w32(sd + 0x08, bytes as u32);
        w16(sd + 0x0c, 1);
        w16(sd + 0x12, FORMAT);
        w8(sd + 2, strom::TAG_OUT << 4);
        w8(sd + 3, 0x1c);
        self.carry();
        w8(sd, 2);
        let dauer = bytes as u64 * 1000 / (RATE * 4);
        let fertig = wait(|| r8(sd + 3) & 0x04 != 0, dauer + 1500);
        w8(sd, 0);
        wait(|| r8(sd) & 2 == 0, 20);
        w8(sd + 3, 0x1c);
        if !fertig {
            return Err("Ausgabestrom läuft nicht (kein Pufferende gemeldet)".into());
        }
        Ok(bytes)
    }
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "gen-hda"
    }
    fn origin(&self) -> &'static str {
        "werkstatt"
    }
    fn matches(&self, d: &PciDev) -> bool {
        d.class == 0x04 && d.subclass == 0x03
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        let bar = d.bars[0].filter(|b| !b.io).ok_or("BAR0 fehlt")?;
        d.enable();
        let m = bar.addr;
        neustart::zuruecksetzen(m)?;
        match irq::setup(d, m) {
            Ok(v) => crate::kprintln!("[hda] interrupt vector {v:#x}"),
            Err(e) => crate::kprintln!("[hda] no interrupt ({e})"),
        }
        let gcap = r16(m + GCAP);
        let ringe = dma_alloc(DmaDev::of(d), 1).ok_or("kein Speicher")?;
        let bdl = dma_alloc(DmaDev::of(d), 1).ok_or("kein Speicher")?;
        let buf = dma_alloc(DmaDev::of(d), BUF_SEITEN).ok_or("kein Speicher")?;
        if gcap & 1 == 0 && (ringe | bdl | (buf + (BUF_SEITEN * 4096) as u64)) >> 32 != 0 {
            return Err("Controller kann nur 32-Bit-Adressen, Speicher liegt darüber".into());
        }
        let ringe = befehlsringe(m, ringe);
        let codecs = r16(m + STATESTS) & 0x7fff;
        if codecs == 0 {
            return Err("kein Codec angeschlossen".into());
        }
        // erster Ausgabestrom liegt hinter den Eingabeströmen
        let (iss, oss) = ((gcap >> 8) & 0xf, (gcap >> 12) & 0xf);
        if oss == 0 {
            return Err("Controller hat keinen Ausgabestrom".into());
        }
        let sd = m + 0x80 + iss as u64 * 0x20;
        // input ring on the first input stream, if the controller has one
        let inn = if iss > 0 {
            let cbdl = dma_alloc(DmaDev::of(d), 1).ok_or("kein Speicher")?;
            let cbuf = dma_alloc(DmaDev::of(d), strom::RING_PAGES).ok_or("kein Speicher")?;
            Some(Ring::new(m + 0x80, cbdl, cbuf))
        } else {
            None
        };
        let out = Ring::new(sd, bdl, buf);
        let h = Hda { m, ringe, codec: 0, ways: None, name: String::new(), out, inn, offen: Dirs::NONE, neu: neustart::Neuanfang::new(d), bild: None, looked: (0, 0) };
        h.codec_suchen(codecs, iss, oss)
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    /// A program holds `/dev/ultar/pcm` of this card.
    fn in_use(&self, d: &PciDev) -> bool {
        let m = d.bars[0].map_or(0, |b| b.addr);
        HDA.lock().as_ref().is_some_and(|h| h.m == m && (h.offen.any() || h.bild.as_ref().is_some_and(bild::Bild::in_use)))
    }
    /// Teardown: the card leaves the sound output first, then its interrupt and streams stop and the controller goes
    /// into reset (4.2.2: CRST = 0, confirmed: no DMA of streams or command rings), then its buffers go back.
    fn remove(&self, d: &PciDev) -> Result<()> {
        let m = d.bars[0].filter(|b| !b.io).ok_or("BAR0 missing")?.addr;
        let card = {
            let mut g = HDA.lock();
            if g.as_ref().is_some_and(|h| h.m == m) { g.take() } else { None }
        };
        irq::release(m);
        if let Some(h) = &card {
            h.pcm_stop(Dirs::BOTH);
            h.bild.iter().for_each(|b| b.ring.stop());
        }
        befehle::halt(m);
        w32(m + GCTL, r32(m + GCTL) & !1);
        if !wait(|| r32(m + GCTL) & 1 == 0 || r32(m + GCTL) == u32::MAX, 100) {
            return Err("controller does not enter reset".into());
        }
        if let Some(h) = card {
            dma_free(h.ringe.corb, 1);
            let others = h.inn.iter().chain(h.bild.iter().map(|b| &b.ring)).map(|r| (r, strom::RING_PAGES));
            for (r, pages) in core::iter::once((&h.out, BUF_SEITEN)).chain(others) {
                dma_free(r.bdl, 1);
                dma_free(r.buf, pages);
            }
        }
        Ok(())
    }
}

impl Hda {
    /// Den ersten Codec mit Ausgabeweg (und, wenn vorhanden, Eingang) einrichten und eintragen.
    fn codec_suchen(mut self, codecs: u16, iss: u16, oss: u16) -> Result<()> {
        for c in (0..15u8).filter(|c| codecs & 1 << c != 0) {
            self.codec = c;
            let Some(ways) = self.find_ways() else { continue };
            let name = format!("Codec {c} {:04x}:{:04x}", ways.id >> 16, ways.id & 0xffff);
            let (pin, dac) = (ways.out.pin(), ways.dac);
            crate::kprintln!("[hda] {name}: Ausgang Pin {pin} ← DAC {dac}, 48 kHz 16 Bit Stereo ({iss} Ein-/{oss} Ausgabeströme)");
            match (&ways.inn, ways.adc) {
                (Some(side), Some(adc)) => crate::kprintln!("[hda] {name}: Eingang Pin {} → ADC {adc}", side.pin()),
                _ => crate::kprintln!("[hda] {name}: kein Eingang (Mikrofon/Line-In) gefunden"),
            }
            self.name = name;
            *HDA.lock() = Some(self);
            return Ok(());
        }
        Err("kein Codec mit Ausgabeweg (Pin ← DAC)".into())
    }
}

/// Both channels summed into each (`/dev/ultar/pcm-mono`, setting `accessibility.mono_audio`).
static MONO: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Sums both channels into each from now on (`true`) or plays them apart (`false`).
pub fn set_mono(on: bool) {
    MONO.store(on, core::sync::atomic::Ordering::Relaxed);
}

/// Whether both channels are summed into each.
pub fn mono() -> bool {
    MONO.load(core::sync::atomic::Ordering::Relaxed)
}

/// Why `/dev/ultar/pcm` cannot be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcmError {
    /// No sound card with output.
    Gone,
    /// Another program holds it.
    Busy,
}

/// Opens the running streams of `dirs` for one program; those of the other direction may be somebody else's.
pub fn pcm_open(dirs: Dirs) -> core::result::Result<(), PcmError> {
    let mut g = HDA.lock();
    let Some(h) = g.as_mut() else {
        // without HDA the AC'97 card (`gen_ac97`) serves the node
        return super::gen_ac97::pcm_open(dirs);
    };
    if !h.offen.take(dirs) {
        return Err(PcmError::Busy);
    }
    h.pcm_start(dirs, false);
    Ok(())
}

/// The program let go: the streams of its directions stop.
pub fn pcm_close(dirs: Dirs) {
    match HDA.lock().as_mut() {
        Some(h) => {
            h.pcm_stop(dirs);
            h.offen.give(dirs);
        }
        None => super::gen_ac97::pcm_close(dirs),
    }
}

/// Queues sound (48 kHz, 16 bit, stereo interleaved, little endian); returns the bytes taken.
pub fn pcm_write(data: &[u8]) -> usize {
    match HDA.lock().as_mut() {
        Some(h) => h.pcm_write(data),
        None => super::gen_ac97::pcm_write(data),
    }
}

/// Reads recorded sound (same format); returns the bytes read.
pub fn pcm_read(out: &mut [u8]) -> usize {
    match HDA.lock().as_mut() {
        Some(h) => h.pcm_read(out),
        None => super::gen_ac97::pcm_read(out),
    }
}

/// Whether recorded sound is waiting.
pub fn pcm_readable() -> bool {
    match HDA.lock().as_mut() {
        Some(h) => h.pcm_readable(),
        None => super::gen_ac97::pcm_readable(),
    }
}

/// Whether the output has room.
pub fn pcm_writable() -> bool {
    match HDA.lock().as_mut() {
        Some(h) => h.pcm_writable(),
        None => super::gen_ac97::pcm_writable(),
    }
}

/// Where the open streams are (`None`: no card).
pub fn pcm_position() -> Option<Position> {
    match HDA.lock().as_mut() {
        Some(h) => Some(h.pcm_position()),
        None => super::gen_ac97::pcm_position(),
    }
}

/// Whether a sound card is there (the node exists).
pub fn pcm_present() -> bool {
    HDA.lock().is_some() || super::gen_ac97::pcm_present()
}

/// Beschreibung der Tonausgabe (für `ton` ohne Angaben und die Geräteliste)
pub fn info() -> Option<String> {
    HDA.lock()
        .as_ref()
        .and_then(|h| h.ways.as_ref().map(|w| (&h.name, w)))
        .map(|(name, w)| format!("{name} · Pin {} ← DAC {} · 48 kHz 16 Bit Stereo", w.out.pin(), w.dac))
        .or_else(super::gen_ac97::info)
}

/// Abtastwerte (16 Bit, Stereo verschachtelt, 48 kHz) ausgeben – höchstens ~1,36 s je Aufruf
pub fn spiele(werte: &[i16]) -> Result<usize> {
    HDA.lock().as_mut().ok_or("keine Tonausgabe (gen-hda nicht aktiv)")?.spiele(werte)
}

/// Prüfton: `hz` Hertz für `ms` Millisekunden (Sinus-Näherung, weiches Ein-/Ausblenden)
pub fn ton(hz: u64, ms: u64) -> Result<usize> {
    let hz = hz.clamp(20, 20_000);
    let n = (RATE * ms.clamp(10, 1300) / 1000) as usize;
    let halb = RATE / 2;
    let mut w = Vec::with_capacity(n * 2);
    for i in 0..n {
        let ph = (i as u64 * hz) % RATE;
        let (vz, q) = if ph < halb { (1i64, ph) } else { (-1i64, ph - halb) };
        let y = (4 * q * (halb - q)) as i64 * 9000 / (halb * halb) as i64;
        let rand = i.min(n - 1 - i).min(240) as i64;
        let s = (vz * y * rand / 240) as i16;
        w.push(s);
        w.push(s);
    }
    spiele(&w)
}
