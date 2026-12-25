//! USB-Netzwerk über CDC-ECM (Ethernet Networking Control Model): der Weg vieler USB-C-zu-Ethernet-
//! Dongles. Wie `rndis` bindet dieses Geschwister-Modul an [`NetDev`], nur **ohne** RNDIS-Kopf: rohe
//! Ethernet-Rahmen über die Bulk-Endpunkte der Daten-Schnittstelle.
//!
//! Eine ECM-Funktion hat eine Steuer-Schnittstelle (CDC, Klasse 0x02, Unterklasse 0x06) und eine
//! Daten-Schnittstelle (Klasse 0x0A) mit zwei Alternativen (0 ohne, 1 mit Bulk-Endpunkten). Der
//! Union-Deskriptor nennt die Daten-Schnittstelle, der „Ethernet Networking Functional Descriptor"
//! den Zeiger auf die MAC-Zeichenkette (iMACAddress, ein USB-Zeichenketten-Deskriptor). Vor dem
//! Datenbetrieb schaltet der Treiber per `SET_INTERFACE` auf die Daten-Alternative. Der Interrupt-
//! Endpunkt der Steuer-Schnittstelle meldet `NETWORK_CONNECTION`/`SPEED_CHANGE` → Linkzustand und
//! Geschwindigkeit.
//!
//! CDC-NCM (Unterklasse 0x0D, viele neuere Dongles und Handys) hat denselben Aufbau; nur liegen die
//! Rahmen in Bündeln (NTB16). Beim Anbinden fragt der Treiber die NTB-Parameter und setzt die
//! Bündelgröße auf eine Übertragung (`SET_NTB_INPUT_SIZE`, `ultar_usbnetz::ncm`), beim Empfang
//! nimmt er jeden Rahmen eines Bündels einzeln (Versätze und Längen geprüft), beim Senden packt er
//! jeden Rahmen in ein eigenes Bündel: der Netzstapel übergibt Rahmen einzeln und wartet auf das
//! Senden, zum Sammeln gibt es hier nichts.

use crate::iommu::dma_alloc;
use super::free_dma_page;
use super::net_common::{controllers, rd16, rd32, rd8, wr32, InEp, RX_MAX, TD};
use super::{config_ep, w32, Desc, Hc, TRB_NORMAL};
use crate::driver::{NetDev, Result, NET};

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

/// Bytes Batterie-Rahmen je Bulk-IN-Übertragung.
pub(super) const TX: usize = 4096;

/// Zustand einer ECM-Netzkarte: armierter Empfang, Sendepuffer, Meldungs-Endpunkt und Warteschlange.
struct Nic {
    hc_index: usize,
    slot: u32,
    name: String,
    in_ep: InEp,
    tx: u64,
    /// Interrupt-IN (Meldungen); `0`: das Gerät hat keinen.
    intr_dci: u32,
    intr_buf: u64,
    intr_mp: u32,
    link: bool,
    speed: u32,
    rx: VecDeque<Vec<u8>>,
    /// CDC-NCM: Rahmen in Bündeln (NTB16).
    ncm: bool,
    /// Bündel, die verworfen wurden (kaputter Kopf oder Tabelle).
    ntb_bad: u32,
}
static NICS: Mutex<Vec<Nic>> = Mutex::new(Vec::new());

/// Handle in der Netzliste: hält Kennungen, Sendepuffer und MAC; Link/Geschwindigkeit kommen aus
/// `NICS`, die Warteschlange ebenso.
struct EcmHandle {
    name: String,
    hc_index: usize,
    slot: u32,
    in_dci: u32,
    out_dci: u32,
    /// Paketgröße von Bulk-OUT.
    out_mp: usize,
    mac: [u8; 6],
    tx: u64,
    /// CDC-NCM: Rahmen in Bündeln; Folgenummer des nächsten Bündels.
    ncm: bool,
    seq: u16,
    /// Der letzte Rahmen wartet auf den Controller.
    full: bool,
}

impl NetDev for EcmHandle {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn driver(&self) -> &'static str {
        if self.ncm {
            "usb-ncm"
        } else {
            "usb-ecm"
        }
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn link(&self) -> Option<bool> {
        let link = NICS.lock().iter().find(|n| n.hc_index == self.hc_index && n.slot == self.slot).map(|n| n.link).unwrap_or(false);
        Some(link)
    }
    fn speed_mbit(&self) -> Option<u32> {
        let s = NICS.lock().iter().find(|n| n.hc_index == self.hc_index && n.slot == self.slot).map(|n| n.speed).unwrap_or(0);
        (s != 0).then_some(s)
    }
    fn send(&mut self, frame: &[u8]) -> Result<()> {
        let n = if self.ncm {
            // SAFETY: tx ist eine identisch abgebildete DMA-Seite ≥ TX Byte, nur dieser Handle schreibt sie.
            let page = unsafe { core::slice::from_raw_parts_mut(self.tx as *mut u8, TX) };
            self.seq = self.seq.wrapping_add(1);
            ultar_usbnetz::ncm::buendel(self.seq, frame, page).ok_or("NCM: Rahmen passt nicht in ein Buendel")?
        } else {
            let n = frame.len().min(TX);
            // SAFETY: tx ist eine identisch abgebildete DMA-Seite ≥ TX Byte.
            unsafe { core::ptr::copy_nonoverlapping(frame.as_ptr(), self.tx as *mut u8, n) };
            n
        };
        let hcs = controllers();
        self.full = hcs.is_none();
        let mut hcs = hcs.ok_or("USB-Controller belegt")?;
        let hc = hcs.iter_mut().find(|h| h.index == self.hc_index).ok_or("USB-Controller weg")?;
        hc.transfer(self.slot, self.out_dci, self.tx, n, 100).ok_or("USB-Senden fehlgeschlagen")?;
        // endet auf einer Paketgrenze: erst ein Nullpaket schließt Rahmen oder Bündel ab (ECM 1.2 §3.3.1, NCM §3.8.2)
        if self.out_mp != 0 && n % self.out_mp == 0 {
            hc.transfer(self.slot, self.out_dci, self.tx, 0, 100);
        }
        Ok(())
    }
    fn tx_full(&self) -> bool {
        self.full
    }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        if let Some(hc) = controllers().as_mut().and_then(|all| all.iter_mut().find(|h| h.index == self.hc_index)) {
            w32(hc.db + self.slot as u64 * 4, self.in_dci);
            hc.pump();
        }
        let mut list = NICS.lock();
        let nic = list.iter_mut().find(|n| n.hc_index == self.hc_index && n.slot == self.slot)?;
        let f = nic.rx.pop_front()?;
        let n = f.len().min(buf.len());
        buf[..n].copy_from_slice(&f[..n]);
        Some(n)
    }
}

/// Eine fertige Bulk-IN- oder Interrupt-IN-Übertragung: Rahmen (rohes Ethernet) in die Warteschlange
/// legen bzw. die Meldung auswerten, Übertragung neu armieren.
pub(super) fn report(hc: &mut Hc, (slot, dci): (u32, u32), trb: u64, code: u32, left: u32) -> bool {
    let mut list = NICS.lock();
    let Some(nic) = list.iter_mut().find(|n| n.hc_index == hc.index && n.slot == slot && (n.in_ep.dci == dci || (n.intr_dci != 0 && n.intr_dci == dci))) else {
        return false;
    };
    let is_intr = dci == nic.intr_dci && nic.intr_dci != 0;
    if is_intr {
        if matches!(code, 1 | 13) {
            let t = rd8(nic.intr_buf, 1);
            match t {
                0x00 => nic.link = rd16(nic.intr_buf, 2) != 0,
                0x2a => {
                    // 4 Byte Upstream + 4 Byte Downstream (Bit/s), Little-Endian
                    if rd16(nic.intr_buf, 6) >= 8 {
                        nic.speed = rd32(nic.intr_buf, 12) / 1_000_000;
                    }
                }
                _ => {}
            }
        }
        let Some(ring) = hc.ring(slot, dci) else { return true };
        ring.push(nic.intr_buf, nic.intr_mp.max(8), (TRB_NORMAL << 10) | (1 << 5) | (1 << 2));
        w32(hc.db + slot as u64 * 4, dci);
        return true;
    }
    let part = nic.in_ep.part(trb);
    if matches!(code, 1 | 13) {
        let got = TD.saturating_sub(left) as usize;
        if got > 0 && nic.ncm {
            let base = nic.in_ep.base(part);
            // SAFETY: die Seite `part` ist TD Byte groß, das Gerät schrieb `got` ≤ TD davon.
            take_ntb(nic, unsafe { core::slice::from_raw_parts(base as *const u8, got) });
        } else if got > 0 && nic.rx.len() < RX_MAX {
            let base = nic.in_ep.base(part);
            let mut f: Vec<u8> = Vec::new();
            if !crate::heap::kernel(|| f.try_reserve_exact(got).is_err()) {
                // SAFETY: Quelle liegt im Teil `part` der DMA-Seite innerhalb `got`.
                unsafe { f.extend_from_slice(core::slice::from_raw_parts(base as *const u8, got)) };
                nic.rx.push_back(f);
            }
        }
    }
    nic.in_ep.arm(hc, slot, part);
    w32(hc.db + slot as u64 * 4, dci);
    true
}

/// NCM: die Rahmen eines empfangenen Bündels einzeln in die Warteschlange (ein kaputtes Bündel wird gezählt).
fn take_ntb(nic: &mut Nic, ntb: &[u8]) {
    let Ok(list) = ultar_usbnetz::ntb32::rahmen_alle(ntb) else {
        nic.ntb_bad = nic.ntb_bad.saturating_add(1);
        return;
    };
    for (at, len) in list {
        if nic.rx.len() >= RX_MAX {
            break;
        }
        let mut f: Vec<u8> = Vec::new();
        if !crate::heap::kernel(|| f.try_reserve_exact(len).is_err()) {
            f.extend_from_slice(&ntb[at..at + len]);
            nic.rx.push_back(f);
        }
    }
}

/// Ob die Schnittstelle eine ECM- oder NCM-Steuer-Schnittstelle ist (CDC, Unterklasse 0x06 bzw. 0x0D).
pub(super) fn is_ctrl(d: &Desc) -> bool {
    d.class == 0x02 && (d.sub == 0x06 || d.sub == ultar_usbnetz::ncm::UNTERKLASSE)
}

/// NCM: NTB-Parameter lesen und die Größe der Empfangsbündel auf eine Übertragung setzen. Ein Gerät,
/// das keine NTB16 oder nur zu kleine Bündel kann, wird nicht gebunden.
fn ncm_setup(hc: &mut Hc, slot: u32, ctrl_iface: u16, buf: u64) -> core::result::Result<(), String> {
    use ultar_usbnetz::ncm;
    let n = hc.control(slot, 0xa1, ncm::GET_NTB_PARAMETERS, 0, ctrl_iface, 28, buf).ok_or("NCM: GET_NTB_PARAMETERS fehlgeschlagen")?;
    let mut a = [0u8; 28];
    for (i, b) in a.iter_mut().enumerate().take(n.min(28)) {
        *b = rd8(buf, i);
    }
    let p = ncm::parameter(&a[..n.min(28)]).ok_or("NCM: NTB-Parameter zu kurz")?;
    let size = ncm::set_input_size(&p, TD).ok_or_else(|| format!("NCM: Buendel {} Byte, NTB16 {}", p.ein_max, p.ntb16))?;
    wr32(buf, 0, size);
    hc.control(slot, 0x21, ncm::SET_NTB_INPUT_SIZE, 0, ctrl_iface, 4, buf).ok_or("NCM: SET_NTB_INPUT_SIZE fehlgeschlagen")?;
    Ok(())
}

/// Steuer-Schnittstelle einer ECM-Funktion anbinden: Daten-Alternative wählen, Endpunkte einrichten,
/// MAC aus der Zeichenkette, Empfang armieren, Netzkarte anmelden.
pub(super) fn attach(
    hc: &mut Hc,
    slot: u32,
    ctx: (u64, u64, u32),
    ctrl: &Desc,
    ifs: &[Desc],
    cd: &[u8],
    buf: u64,
) -> core::result::Result<Option<String>, String> {
    // Daten-Schnittstelle (Klasse 0x0A) mit einer Daten-Alternative, die Bulk-Endpunkte trägt
    let Some(data) = ifs.iter().find(|d| d.class == 0x0a && d.alt != 0 && d.eps.iter().any(|e| e.1 & 3 == 2)) else {
        return Ok(None);
    };
    let data_iface = data.iface as u16;
    let data_alt = data.alt as u16;
    let Some(&(ina, _, inmp, _)) = data.eps.iter().find(|e| e.0 & 0x80 != 0 && e.1 & 3 == 2) else { return Ok(None) };
    let Some(&(outa, _, outmp, _)) = data.eps.iter().find(|e| e.0 & 0x80 == 0 && e.1 & 3 == 2) else { return Ok(None) };
    let in_dci = (ina as u32 & 0xf) * 2 + 1;
    let out_dci = (outa as u32 & 0xf) * 2;

    // Interrupt-IN (Meldung) der Steuer-Schnittstelle, falls vorhanden
    let intr = ctrl.eps.iter().find(|e| e.0 & 0x80 != 0 && e.1 & 3 == 3).copied();
    let (intr_dci, intr_mp, intr_iv) = match intr {
        Some((a, _, mp, iv)) => ((a as u32 & 0xf) * 2 + 1, (mp & 0x7ff) as u32, iv),
        None => (0, 0, 0),
    };

    let mut eps: Vec<(u32, u32, u32, u8)> = alloc::vec![(in_dci, 6, inmp as u32, 0), (out_dci, 2, outmp as u32, 0)];
    if intr_dci != 0 {
        eps.push((intr_dci, 7, intr_mp, intr_iv));
    }
    config_ep(hc, slot, ctx.0, ctx.1, ctx.2, &eps).map_err(|_| "ECM: Endpunkte nicht eingerichtet")?;

    // NCM: Bündelgröße setzen, solange die Daten-Schnittstelle noch auf Alternative 0 steht (§7.2)
    let ncm = ctrl.sub == ultar_usbnetz::ncm::UNTERKLASSE;
    if ncm {
        ncm_setup(hc, slot, ctrl.iface as u16, buf)?;
    }

    // Daten-Alternative einschalten
    hc.control(slot, 0x01, 0x0b, data_alt, data_iface, 0, 0).ok_or("ECM: SET_INTERFACE fehlgeschlagen")?;

    let mac = ecm_mac(hc, slot, cd, buf);

    let in_ep = InEp::new(hc.dma, in_dci).ok_or("kein Speicher")?;
    let tx = dma_alloc(hc.dma, 1).ok_or("kein Speicher")?;
    let intr_buf = if intr_dci != 0 { dma_alloc(hc.dma, 1).ok_or("kein Speicher")? } else { 0 };

    let mut nl = NET.lock();
    let name = format!("usb{}", nl.len());
    let m = mac;
    let kind = if ncm { "CDC-NCM" } else { "CDC-ECM" };
    crate::kprintln!("[usb-net] {name}: {kind} (slot {slot}) MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5]);
    nl.push(Box::new(EcmHandle { name: name.clone(), hc_index: hc.index, slot, in_dci, out_dci, out_mp: usize::from(outmp & 0x7ff), mac, tx, ncm, seq: 0, full: false }));
    drop(nl);
    arm_and_register(hc, Nic { hc_index: hc.index, slot, name: name.clone(), in_ep, tx, intr_dci, intr_buf, intr_mp, link: true, speed: 0, rx: VecDeque::new(), ncm, ntb_bad: 0 });
    Ok(Some(name))
}

/// MAC from the iMACAddress string of the Ethernet functional descriptor; a locally administered one
/// from the slot when the device does not give one.
fn ecm_mac(hc: &mut Hc, slot: u32, cd: &[u8], buf: u64) -> [u8; 6] {
    let mac = mac_string_index(cd).and_then(|idx| read_string(hc, slot, idx, buf)).and_then(|s| parse_mac(&s));
    match mac {
        Some(m) if m != [0; 6] => m,
        _ => [0x02, 0x55, 0x53, 0x42, 0x00, slot as u8],
    }
}

/// Arm the receive transfers (and the notification endpoint) and put the card into the list.
fn arm_and_register(hc: &mut Hc, mut nic: Nic) {
    let slot = nic.slot;
    nic.in_ep.arm_all(hc, slot);
    if let Some(ring) = hc.ring(slot, nic.intr_dci).filter(|_| nic.intr_dci != 0) {
        ring.push(nic.intr_buf, nic.intr_mp.max(8), (TRB_NORMAL << 10) | (1 << 5) | (1 << 2));
        w32(hc.db + slot as u64 * 4, nic.intr_dci);
    }
    NICS.lock().push(nic);
}

/// Das Gerät in `slot` wurde abgezogen: Netzkarte aus `NET` nehmen, DMA-Seiten freigeben.
pub(super) fn remove(hc_index: usize, slot: u32) {
    let names: Vec<(String, u32)> = NICS.lock().iter().filter(|n| n.hc_index == hc_index && n.slot == slot).map(|n| (n.name.clone(), n.ntb_bad)).collect();
    // erst aus der Netzliste nehmen (unter deren Sperre), dann die DMA-Seiten freigeben.
    for (name, bad) in &names {
        let _ = crate::driver::remove_net(name);
        crate::kprintln!("[usb-net] {name}: entfernt ({bad} verworfene NCM-Buendel)");
    }
    let mut list = NICS.lock();
    for n in list.iter().filter(|n| n.hc_index == hc_index && n.slot == slot) {
        n.in_ep.free();
        free_dma_page(n.tx);
        if n.intr_buf != 0 {
            free_dma_page(n.intr_buf);
        }
    }
    list.retain(|n| !(n.hc_index == hc_index && n.slot == slot));
}

/// iMACAddress aus dem „Ethernet Networking Functional Descriptor" (CS_INTERFACE, Untertyp 0x0F).
fn mac_string_index(cd: &[u8]) -> Option<u8> {
    let mut o = 0usize;
    while o + 3 <= cd.len() {
        let l = cd[o] as usize;
        if l < 3 || o + l > cd.len() {
            break;
        }
        if cd[o + 1] == 0x24 && cd[o + 2] == 0x0f && l >= 5 {
            return Some(cd[o + 3]);
        }
        o += l;
    }
    None
}

/// USB-Zeichenketten-Deskriptor lesen (Sprachkennung zuerst abfragen), Inhalt als UTF-16-Einheiten.
fn read_string(hc: &mut Hc, slot: u32, idx: u8, buf: u64) -> Option<Vec<u16>> {
    let n = hc.control(slot, 0x80, 6, 0x0300, 0, 255, buf)?;
    if n < 4 {
        return None;
    }
    let lang = rd16(buf, 2);
    let m = hc.control(slot, 0x80, 6, 0x0300 | idx as u16, lang, 255, buf)?;
    if m < 2 {
        return None;
    }
    let count = (m - 2) / 2;
    let mut s: Vec<u16> = Vec::with_capacity(count);
    for i in 0..count {
        s.push(rd16(buf, 2 + i * 2));
    }
    Some(s)
}

/// MAC aus einer Zeichenkette aus (üblicherweise 12) Hex-Ziffern; Trennzeichen wie `:`/`-` werden
/// übersprungen.
fn parse_mac(s: &[u16]) -> Option<[u8; 6]> {
    let mut hex: Vec<u8> = Vec::new();
    for &c in s {
        if c <= 0x7f && (c as u8).is_ascii_hexdigit() {
            hex.push(c as u8);
        }
    }
    if hex.len() < 12 {
        return None;
    }
    let mut mac = [0u8; 6];
    for i in 0..6 {
        mac[i] = (hexval(hex[i * 2])? << 4) | hexval(hex[i * 2 + 1])?;
    }
    Some(mac)
}

fn hexval(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}