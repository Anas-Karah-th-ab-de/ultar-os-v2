//! USB-Netzadapter mit eigenem Protokoll: ASIX AX88179 und Realtek RTL8153. Gebunden wie `cdc_ecm` an
//! [`NetDev`], wenn das Gerät keine CDC-Funktion anbietet. Einrichtung, Verbindung und Rahmen macht
//! `ultar_usbnetz::start` (dasselbe wie im USB-Treiberprozess, `ultar-usbtreiber`); hier liegen nur
//! Endpunkt 0, die Übertragungen und die Karte in der Netzliste.
//!
//! Der Baustein meldet am Interrupt-Endpunkt eine Änderung der Verbindung; gelesen wird die PHY beim
//! nächsten Empfangsruf, außerhalb der Ereignisschleife. Vorher gilt die Verbindung als nicht da.

use super::free_dma_page;
use super::net_common::{controllers, RX_MAX};
use super::{config_ep, w32, Hc, TRB_NORMAL};
use crate::driver::{NetDev, Result, NET};
use crate::iommu::{dma_alloc, dma_free};
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;
use ultar_usbnetz::hersteller::{self, Baustein};
use ultar_usbnetz::start::{self, Anfrage, Weg};

/// Armierte Empfangsübertragungen und Seiten je Puffer (32 KiB: der Zuteiler richtet sie auf ihre
/// Größe aus, so kreuzt keiner eine 64-KiB-Grenze, was ein TRB nicht darf).
const RX_TDS: usize = 4;
const RX_SEITEN: usize = 8;
const RX_LAENGE: usize = RX_SEITEN * 4096;
const _: () = assert!(RX_LAENGE >= start::EMPFANG_MAX);
/// NORMAL-TRB mit Meldung am Ende und bei kurzem Paket.
const TRB: u32 = (TRB_NORMAL << 10) | (1 << 5) | (1 << 2);

/// Endpunkt 0 mit einer DMA-Seite.
struct Ep0<'a> {
    hc: &'a mut Hc,
    slot: u32,
    buf: u64,
}

impl Weg for Ep0<'_> {
    fn senden(&mut self, (rt, req, wert, index): Anfrage, daten: &[u8]) -> bool {
        let n = daten.len().min(4096);
        // SAFETY: `buf` ist eine DMA-Seite dieses Controllers; höchstens 4096 Byte werden geschrieben.
        unsafe { core::ptr::copy_nonoverlapping(daten.as_ptr(), self.buf as *mut u8, n) };
        self.hc.control(self.slot, rt, req, wert, index, n as u16, self.buf).is_some()
    }

    fn lesen(&mut self, (rt, req, wert, index): Anfrage, aus: &mut [u8]) -> bool {
        let n = aus.len().min(4096);
        let got = self.hc.control(self.slot, rt, req, wert, index, n as u16, self.buf);
        if got.is_none_or(|g| g < aus.len()) {
            return false;
        }
        // SAFETY: die Übertragung in die DMA-Seite `buf` brachte alle `n` ≤ 4096 Byte.
        aus.copy_from_slice(unsafe { core::slice::from_raw_parts(self.buf as *const u8, n) });
        true
    }

    fn warten(&mut self, ms: u32) {
        self.hc.breathe(u64::from(ms) * 1000);
    }
}

/// Die DMA-Seiten eines Adapters.
struct Seiten {
    rx: [u64; RX_TDS],
    tx: u64,
    ep0: u64,
    meldung: u64,
}

impl Seiten {
    fn neu(dma: crate::iommu::DmaDev) -> Option<Seiten> {
        let mut s = Seiten { rx: [0; RX_TDS], tx: 0, ep0: 0, meldung: 0 };
        for i in 0..RX_TDS {
            s.rx[i] = dma_alloc(dma, RX_SEITEN).unwrap_or(0);
        }
        s.tx = dma_alloc(dma, 1).unwrap_or(0);
        s.ep0 = dma_alloc(dma, 1).unwrap_or(0);
        s.meldung = dma_alloc(dma, 1).unwrap_or(0);
        let kreuzt = |p: &u64| (p & 0xffff) as usize + RX_LAENGE > 0x1_0000;
        if [s.tx, s.ep0, s.meldung].contains(&0) || s.rx.iter().any(|p| *p == 0 || kreuzt(p)) {
            s.frei();
            return None;
        }
        Some(s)
    }

    fn frei(&self) {
        self.rx.iter().filter(|p| **p != 0).for_each(|p| dma_free(*p, RX_SEITEN));
        [self.tx, self.ep0, self.meldung].into_iter().filter(|p| *p != 0).for_each(free_dma_page);
    }
}

/// Zustand eines Adapters für die Ereignisschleife.
struct Nic {
    hc_index: usize,
    slot: u32,
    name: String,
    chip: Baustein,
    seiten: Seiten,
    in_dci: u32,
    trb: [u64; RX_TDS],
    /// Interrupt-IN: (DCI, Paketgröße); ohne ihn wird die PHY bei jedem [`OHNE_MELDUNG`]-ten Ruf gelesen.
    meldung: Option<(u32, u32)>,
    steht: bool,
    mbit: u32,
    nachsehen: bool,
    rx: VecDeque<Vec<u8>>,
    /// Übertragungen und Rahmen empfangen.
    zahl: [u64; 2],
}

/// So oft wird die Verbindung eines Adapters ohne Interrupt-Endpunkt nachgesehen (Empfangsrufe).
const OHNE_MELDUNG: u32 = 1000;

static NICS: Mutex<Vec<Nic>> = Mutex::new(Vec::new());

/// Die Karte in der Netzliste.
struct Karte {
    name: String,
    hc_index: usize,
    slot: u32,
    chip: Baustein,
    in_dci: u32,
    out_dci: u32,
    out_mp: u16,
    mac: [u8; 6],
    tx: u64,
    ep0: u64,
    rufe: u32,
    /// Der letzte Rahmen wartet auf den Controller.
    voll: bool,
}

impl Karte {
    fn nic<T>(&self, f: impl FnOnce(&mut Nic) -> T) -> Option<T> {
        let mut list = NICS.lock();
        list.iter_mut().find(|n| n.hc_index == self.hc_index && n.slot == self.slot).map(f)
    }
}

impl NetDev for Karte {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn driver(&self) -> &'static str {
        match self.chip {
            Baustein::Ax88179 => "usb-ax88179",
            Baustein::Rtl8153 => "usb-rtl8153",
        }
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn link(&self) -> Option<bool> {
        Some(self.nic(|n| n.steht).unwrap_or(false))
    }
    fn speed_mbit(&self) -> Option<u32> {
        self.nic(|n| if n.steht { n.mbit } else { 0 }).filter(|s| *s != 0)
    }
    fn send(&mut self, frame: &[u8]) -> Result<()> {
        if !(ultar_usbnetz::RAHMEN_MIN..=ultar_usbnetz::RAHMEN_MAX).contains(&frame.len()) {
            return Err("USB-Netz: Rahmenlaenge".into());
        }
        let (b, null) = start::verpackt(self.chip, frame, self.out_mp);
        // SAFETY: `tx` ist eine DMA-Seite nur dieser Karte; ein Rahmen mit Kopf und Füllbyte ist kürzer als 4096.
        unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), self.tx as *mut u8, b.len()) };
        let hcs = controllers();
        self.voll = hcs.is_none();
        let mut hcs = hcs.ok_or("USB-Controller belegt")?;
        // abgezogen: die Seiten gehören der Karte nicht mehr
        let hc = hcs.iter_mut().find(|h| h.index == self.hc_index).ok_or("USB-Controller weg")?;
        hc.transfer(self.slot, self.out_dci, self.tx, b.len(), 100).ok_or("USB-Senden fehlgeschlagen")?;
        if null {
            hc.transfer(self.slot, self.out_dci, self.tx, 0, 100);
        }
        Ok(())
    }
    fn tx_full(&self) -> bool {
        self.voll
    }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        self.rufe = self.rufe.wrapping_add(1);
        let rufe = self.rufe;
        if let Some(hc) = controllers().as_mut().and_then(|all| all.iter_mut().find(|h| h.index == self.hc_index)) {
            let nachsehen = self.nic(|n| {
                let ohne = n.meldung.is_none() && rufe.is_multiple_of(OHNE_MELDUNG);
                core::mem::take(&mut n.nachsehen) || ohne
            });
            if nachsehen == Some(true) {
                let mut weg = Ep0 { hc: &mut *hc, slot: self.slot, buf: self.ep0 };
                if let Some(z) = start::zustand(self.chip, &mut weg) {
                    self.nic(|n| (n.steht, n.mbit) = z);
                }
            }
            w32(hc.db + self.slot as u64 * 4, self.in_dci);
            hc.pump();
        }
        let f = self.nic(|n| n.rx.pop_front())??;
        let n = f.len().min(buf.len());
        buf[..n].copy_from_slice(&f[..n]);
        Some(n)
    }
}

impl Nic {
    fn armieren(&mut self, hc: &mut Hc, i: usize) {
        let Some(ring) = hc.ring(self.slot, self.in_dci) else { return };
        self.trb[i] = ring.push(self.seiten.rx[i], RX_LAENGE as u32, TRB);
    }

    fn meldung_armieren(&self, hc: &mut Hc) {
        let Some((dci, mp)) = self.meldung else { return };
        if let Some(ring) = hc.ring(self.slot, dci) {
            ring.push(self.seiten.meldung, mp, TRB);
        }
        w32(hc.db + self.slot as u64 * 4, dci);
    }

    /// Die Rahmen einer Übertragung in die Warteschlange.
    fn nehmen(&mut self, daten: &[u8]) {
        self.zahl[0] += 1;
        for (at, len) in start::rahmen(self.chip, daten) {
            let mut f: Vec<u8> = Vec::new();
            if self.rx.len() >= RX_MAX || crate::heap::kernel(|| f.try_reserve_exact(len).is_err()) {
                break;
            }
            f.extend_from_slice(&daten[at..at + len]);
            self.rx.push_back(f);
            self.zahl[1] += 1;
        }
    }
}

/// Eine fertige Übertragung eines Adapters: Rahmen oder Meldung nehmen, neu armieren. `false`:
/// keine von hier.
pub(super) fn report(hc: &mut Hc, (slot, dci): (u32, u32), trb: u64, code: u32, left: u32) -> bool {
    let mut list = NICS.lock();
    let meins = |n: &&mut Nic| n.hc_index == hc.index && n.slot == slot && (n.in_dci == dci || n.meldung.is_some_and(|m| m.0 == dci));
    let Some(nic) = list.iter_mut().find(meins) else {
        return false;
    };
    let gut = matches!(code, 1 | 13);
    if let Some((_, mp)) = nic.meldung.filter(|m| m.0 == dci) {
        if gut {
            let n = mp.saturating_sub(left) as usize;
            // SAFETY: `meldung` ist eine DMA-Seite dieses Adapters; `n` ≤ `mp` ≤ 64 Byte kamen an.
            let b = unsafe { core::slice::from_raw_parts(nic.seiten.meldung as *const u8, n) };
            nic.nachsehen |= start::meldung(nic.chip, b, nic.steht);
        }
        nic.meldung_armieren(hc);
        return true;
    }
    let Some(i) = nic.trb.iter().position(|&t| t == trb && t != 0) else {
        return true;
    };
    if gut {
        let got = RX_LAENGE.saturating_sub(left as usize);
        // SAFETY: Puffer `i` gehört diesem Adapter (`RX_LAENGE` Byte); der Controller schrieb `got`
        // davon und bekommt ihn erst nach dem Lesen wieder.
        let daten = unsafe { core::slice::from_raw_parts(nic.seiten.rx[i] as *const u8, got) };
        nic.nehmen(daten);
    }
    nic.armieren(hc, i);
    w32(hc.db + slot as u64 * 4, dci);
    true
}

/// Bindet den Baustein hinter der herstellereigenen Schnittstelle von `cd`; der Name der Karte.
pub(super) fn attach(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), chip: Baustein, cd: &[u8], buf: u64) -> core::result::Result<String, String> {
    let v = hersteller::schnittstelle(cd).ok_or("USB-Netz: Baustein ohne Bulk-Endpunkte")?;
    let (in_dci, out_dci) = ((u32::from(v.ein.0) & 0xf) * 2 + 1, (u32::from(v.aus.0) & 0xf) * 2);
    let meldung = v.meldung.map(|(a, mp, iv)| ((u32::from(a) & 0xf) * 2 + 1, u32::from(mp).clamp(2, 64), iv));
    let mut eps: Vec<(u32, u32, u32, u8)> = alloc::vec![(in_dci, 6, v.ein.1.into(), 0), (out_dci, 2, v.aus.1.into(), 0)];
    eps.extend(meldung.map(|(dci, mp, iv)| (dci, 7, mp, iv)));
    config_ep(hc, slot, ctx.0, ctx.1, ctx.2, &eps).map_err(|_| "USB-Netz: Endpunkte nicht eingerichtet")?;
    let mac = start::starten(chip, &mut Ep0 { hc: &mut *hc, slot, buf }, ctx.2 >= 4)?;
    let seiten = Seiten::neu(hc.dma).ok_or("kein Speicher")?;
    let (tx, ep0) = (seiten.tx, seiten.ep0);
    let mut nl = NET.lock();
    let name = format!("usb{}", nl.len());
    let karte = Karte { name: name.clone(), hc_index: hc.index, slot, chip, in_dci, out_dci, out_mp: v.aus.1, mac, tx, ep0, rufe: 0, voll: false };
    crate::kprintln!("[usb-net] {name}: {} (slot {slot}) MAC {}", karte.driver(), mac.map(|b| format!("{b:02x}")).join(":"));
    nl.push(Box::new(karte));
    drop(nl);
    let mut nic = Nic {
        hc_index: hc.index,
        slot,
        name: name.clone(),
        chip,
        seiten,
        in_dci,
        trb: [0; RX_TDS],
        meldung: meldung.map(|m| (m.0, m.1)),
        steht: false,
        mbit: 0,
        nachsehen: true,
        rx: VecDeque::new(),
        zahl: [0; 2],
    };
    (0..RX_TDS).for_each(|i| nic.armieren(hc, i));
    w32(hc.db + slot as u64 * 4, in_dci);
    nic.meldung_armieren(hc);
    NICS.lock().push(nic);
    Ok(name)
}

/// Das Gerät in `slot` ist weg: Karte aus der Netzliste, dann die Seiten zurück.
pub(super) fn remove(hc_index: usize, slot: u32) {
    let weg = |n: &Nic| n.hc_index == hc_index && n.slot == slot;
    let namen: Vec<String> = NICS.lock().iter().filter(|n| weg(n)).map(|n| n.name.clone()).collect();
    for name in &namen {
        let _ = crate::driver::remove_net(name);
    }
    NICS.lock().retain(|n| {
        if weg(n) {
            crate::kprintln!("[usb-net] {}: entfernt ({} Uebertragungen, {} Rahmen)", n.name, n.zahl[0], n.zahl[1]);
            n.seiten.frei();
        }
        !weg(n)
    });
}
