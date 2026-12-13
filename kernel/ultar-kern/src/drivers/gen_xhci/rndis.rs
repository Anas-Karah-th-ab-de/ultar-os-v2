//! USB-Netzwerk über RNDIS (Remote NDIS): der Weg für Handy-USB-Tethering (Android) und für QEMUs
//! `usb-net`. Die Steuerung läuft als „eingekapselte" Befehle über Endpunkt 0 (SEND/GET ENCAPSULATED),
//! die Ethernet-Rahmen über zwei Bulk-Endpunkte, jeder mit einem 44-Byte-RNDIS-Kopf.
//!
//! So kann man ein Ultar-Gerät künftig per USB-C ans Netz bringen. CDC-ECM/NCM (viele USB-C-zu-
//! Ethernet-Dongles) liegt als Geschwister-Modul `cdc_ecm` daneben – dieselbe Bindung an [`NetDev`],
//! nur ohne RNDIS-Kopf und mit Umschalten auf die Daten-Alternative. Den gemeinsamen Unterbau
//! (armierter Bulk-IN, 8/16/32-Bit-Zugriffe) stellt `net_common`.
//!
//! Empfang wie bei Bluetooth (`bt`): mehrere Bulk-IN-Übertragungen sind **dauerhaft** armiert; wenn
//! eine fertig wird, ruft die Ereignisschleife `report`, das den Rahmen in eine Warteschlange legt
//! und die Übertragung neu armiert. `recv` läutet die IN-Türklingel, pumpt den Controller und nimmt
//! aus der Warteschlange. `send` schickt synchron über Bulk-OUT.

use super::free_dma_page;
use super::net_common::{rd32, wr32, InEp, RX_MAX, TD};
use super::{w32, Desc, Hc};
use crate::driver::{NetDev, Result, NET};
use crate::iommu::dma_alloc;

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

// RNDIS-Nachrichtentypen
const INIT_MSG: u32 = 0x0000_0002;
const INIT_CMPLT: u32 = 0x8000_0002;
const QUERY_MSG: u32 = 0x0000_0004;
const QUERY_CMPLT: u32 = 0x8000_0004;
const SET_MSG: u32 = 0x0000_0005;
const SET_CMPLT: u32 = 0x8000_0005;
const PACKET_MSG: u32 = 0x0000_0001;

// OIDs
const OID_PERMANENT_ADDR: u32 = 0x0101_0101;
const OID_PACKET_FILTER: u32 = 0x0001_010E;

/// Zustand einer USB-Netzkarte: der armierte Empfang, der Sendepuffer (als DMA-Seite, hier verwaltet,
/// damit `remove` ihn freigibt) und die Warteschlange der Rahmen.
struct Nic {
    hc_index: usize,
    slot: u32,
    name: String,
    in_ep: InEp,
    tx: u64,
    rx: VecDeque<Vec<u8>>,
}
static NICS: Mutex<Vec<Nic>> = Mutex::new(Vec::new());

/// Handle in der Netzliste: hält nur Kennungen, den Sendepuffer und die MAC; den Controller holt es
/// je Zugriff aus `HC`, die Empfangs-Warteschlange aus `NICS`.
struct RndisHandle {
    name: String,
    hc_index: usize,
    slot: u32,
    in_dci: u32,
    out_dci: u32,
    mac: [u8; 6],
    tx: u64,
}

const TX: usize = 2048;

impl NetDev for RndisHandle {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn driver(&self) -> &'static str {
        "usb-rndis"
    }
    fn mac(&self) -> [u8; 6] {
        self.mac
    }
    fn link(&self) -> Option<bool> {
        Some(true)
    }
    fn send(&mut self, frame: &[u8]) -> Result<()> {
        let n = frame.len().min(TX - 44);
        wr32(self.tx, 0, PACKET_MSG);
        wr32(self.tx, 4, (44 + n) as u32);
        wr32(self.tx, 8, 36); // DataOffset ab Byte 8
        wr32(self.tx, 12, n as u32);
        for off in (16..44).step_by(4) {
            wr32(self.tx, off, 0);
        }
        // SAFETY: tx ist eine ≥ TX Byte große, identisch abgebildete Seite.
        unsafe { core::ptr::copy_nonoverlapping(frame.as_ptr(), (self.tx + 44) as *mut u8, n) };
        let mut hcs = super::HC.lock();
        let hc = hcs
            .iter_mut()
            .find(|h| h.index == self.hc_index)
            .ok_or("USB-Controller weg")?;
        hc.transfer(self.slot, self.out_dci, self.tx, 44 + n, 100)
            .ok_or("USB-Senden fehlgeschlagen")?;
        Ok(())
    }
    fn recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        // IN-Türklingel läuten und pumpen, damit fertige Bulk-IN-Übertragungen in die Warteschlange kommen.
        {
            let mut hcs = super::HC.lock();
            if let Some(hc) = hcs.iter_mut().find(|h| h.index == self.hc_index) {
                w32(hc.db + self.slot as u64 * 4, self.in_dci);
                hc.pump();
            }
        }
        let mut list = NICS.lock();
        let nic = list
            .iter_mut()
            .find(|n| n.hc_index == self.hc_index && n.slot == self.slot)?;
        let f = nic.rx.pop_front()?;
        let n = f.len().min(buf.len());
        buf[..n].copy_from_slice(&f[..n]);
        Some(n)
    }
}

/// Steuerbefehl einkapseln (SEND_ENCAPSULATED_COMMAND, Klassen-Anfrage auf EP0).
fn send_cmd(hc: &mut Hc, slot: u32, iface: u16, buf: u64, msg: &[u8]) -> bool {
    // SAFETY: `buf` is a DMA page (4096 bytes) and every control message is shorter than a page.
    unsafe { core::ptr::copy_nonoverlapping(msg.as_ptr(), buf as *mut u8, msg.len()) };
    hc.control(slot, 0x21, 0x00, 0, iface, msg.len() as u16, buf)
        .is_some()
}
/// Antwort abholen (GET_ENCAPSULATED_RESPONSE), Länge zurück.
fn get_resp(hc: &mut Hc, slot: u32, iface: u16, buf: u64, len: u16) -> Option<usize> {
    hc.control(slot, 0xA1, 0x01, 0, iface, len, buf)
}

/// Eine fertige Bulk-IN-Übertragung der USB-Netzkarte: Rahmen aus dem RNDIS-Paket nehmen, in die
/// Warteschlange legen, Übertragung neu armieren. Aus der Ereignisschleife (`pump`).
pub(super) fn report(hc: &mut Hc, (slot, dci): (u32, u32), trb: u64, code: u32, left: u32) -> bool {
    let mut list = NICS.lock();
    let Some(nic) = list
        .iter_mut()
        .find(|n| n.hc_index == hc.index && n.slot == slot && n.in_ep.dci == dci)
    else {
        return false;
    };
    let part = nic.in_ep.part(trb);
    if matches!(code, 1 | 13) {
        let got = TD.saturating_sub(left) as usize;
        let base = nic.in_ep.base(part);
        if got >= 44 && rd32(base, 0) == PACKET_MSG {
            let data_off = rd32(base, 8) as usize + 8;
            let data_len = rd32(base, 12) as usize;
            if data_off + data_len <= got && data_len > 0 && nic.rx.len() < RX_MAX {
                let mut f: Vec<u8> = Vec::new();
                if !crate::heap::kernel(|| f.try_reserve_exact(data_len).is_err()) {
                    // SAFETY: the source lies in part `part` of the DMA page, within `got`.
                    unsafe {
                        f.extend_from_slice(core::slice::from_raw_parts(
                            (base + data_off as u64) as *const u8,
                            data_len,
                        ))
                    };
                    nic.rx.push_back(f);
                }
            }
        }
    }
    nic.in_ep.arm(hc, slot, part);
    w32(hc.db + slot as u64 * 4, dci);
    true
}

/// RNDIS INITIALIZE and its completion.
fn rndis_init(hc: &mut Hc, slot: u32, iface: u16, buf: u64) -> core::result::Result<(), String> {
    let mut msg = [0u8; 24];
    wr32(msg.as_mut_ptr() as u64, 0, INIT_MSG);
    wr32(msg.as_mut_ptr() as u64, 4, 24);
    wr32(msg.as_mut_ptr() as u64, 8, 1);
    wr32(msg.as_mut_ptr() as u64, 12, 1);
    wr32(msg.as_mut_ptr() as u64, 16, 0);
    wr32(msg.as_mut_ptr() as u64, 20, 0x4000);
    if !send_cmd(hc, slot, iface, buf, &msg) {
        return Err("RNDIS: INIT not accepted".into());
    }
    let r = get_resp(hc, slot, iface, buf, 1025).ok_or("RNDIS: no INIT answer")?;
    if r < 16 || rd32(buf, 0) != INIT_CMPLT || rd32(buf, 12) != 0 {
        return Err("RNDIS: INIT failed".into());
    }
    Ok(())
}

/// Sets the packet filter (turns the data path on). A refusal is logged, not enforced: some devices
/// do not need the filter.
fn set_packet_filter(hc: &mut Hc, slot: u32, iface: u16, buf: u64) {
    // the buffer follows the 28-byte header; `InformationBufferOffset` counts from the RequestID (+8),
    // so the filter lies at byte 28 = offset 20 + 8. A 28-byte SET made QEMU drop every received frame.
    let mut set = [0u8; 32];
    wr32(set.as_mut_ptr() as u64, 0, SET_MSG);
    wr32(set.as_mut_ptr() as u64, 4, 32);
    wr32(set.as_mut_ptr() as u64, 8, 2);
    wr32(set.as_mut_ptr() as u64, 12, OID_PACKET_FILTER);
    wr32(set.as_mut_ptr() as u64, 16, 4);
    wr32(set.as_mut_ptr() as u64, 20, 20);
    wr32(set.as_mut_ptr() as u64, 24, 0);
    wr32(set.as_mut_ptr() as u64, 28, 0x2F);
    if send_cmd(hc, slot, iface, buf, &set) {
        if let Some(rl) = get_resp(hc, slot, iface, buf, 1025) {
            if rl < 16 || rd32(buf, 0) != SET_CMPLT || rd32(buf, 12) != 0 {
                crate::kprintln!(
                    "[usb-net] slot {slot}: packet filter not set (rl={rl}, status={})",
                    rd32(buf, 12)
                );
            }
        }
    }
}

/// The permanent MAC address of the device; a locally administered one from the slot when the
/// device does not answer.
fn query_mac(hc: &mut Hc, slot: u32, iface: u16, buf: u64) -> [u8; 6] {
    let mut mac = [0u8; 6];
    let mut q = [0u8; 28];
    wr32(q.as_mut_ptr() as u64, 0, QUERY_MSG);
    wr32(q.as_mut_ptr() as u64, 4, 28);
    wr32(q.as_mut_ptr() as u64, 8, 3);
    wr32(q.as_mut_ptr() as u64, 12, OID_PERMANENT_ADDR);
    wr32(q.as_mut_ptr() as u64, 16, 0);
    wr32(q.as_mut_ptr() as u64, 20, 0);
    if send_cmd(hc, slot, iface, buf, &q) {
        if let Some(rl) = get_resp(hc, slot, iface, buf, 1025) {
            if rl >= 24 && rd32(buf, 0) == QUERY_CMPLT && rd32(buf, 12) == 0 {
                let off = rd32(buf, 20) as usize + 8;
                if rd32(buf, 16) as usize >= 6 && off + 6 <= rl {
                    // SAFETY: `off + 6 <= rl`, and `rl` bytes of the answer lie in the page `buf`.
                    unsafe {
                        core::ptr::copy_nonoverlapping(
                            (buf + off as u64) as *const u8,
                            mac.as_mut_ptr(),
                            6,
                        )
                    };
                }
            }
        }
    }
    if mac == [0; 6] {
        mac = [0x02, 0x55, 0x53, 0x42, 0x00, slot as u8];
    }
    mac
}

/// Daten-Schnittstelle (CDC-Daten, Klasse 0x0A) einer RNDIS-Funktion anbinden: Bulk-Endpunkte
/// einrichten, RNDIS starten (INIT → Paketfilter → MAC), Empfang armieren, Netzkarte anmelden.
pub(super) fn attach(
    hc: &mut Hc,
    slot: u32,
    ctx: (u64, u64, u32),
    data: &Desc,
    ifs: &[Desc],
    buf: u64,
) -> core::result::Result<Option<String>, String> {
    let Some(ctrl) = ifs
        .iter()
        .find(|d| d.class == 0x02 && d.sub == 0x02 && d.proto == 0xFF)
    else {
        return Ok(None);
    };
    let ctrl_iface = ctrl.iface as u16;
    let Some(&(ina, _, inmp, _)) = data.eps.iter().find(|e| e.0 & 0x80 != 0 && e.1 & 3 == 2) else {
        return Ok(None);
    };
    let Some(&(outa, _, outmp, _)) = data.eps.iter().find(|e| e.0 & 0x80 == 0 && e.1 & 3 == 2)
    else {
        return Ok(None);
    };
    let in_dci = (ina as u32 & 0xf) * 2 + 1;
    let out_dci = (outa as u32 & 0xf) * 2;
    super::config_ep(
        hc,
        slot,
        ctx.0,
        ctx.1,
        ctx.2,
        &[(in_dci, 6, inmp as u32, 0), (out_dci, 2, outmp as u32, 0)],
    )
    .map_err(|_| "RNDIS: Bulk-Endpunkte nicht eingerichtet")?;

    rndis_init(hc, slot, ctrl_iface, buf)?;
    set_packet_filter(hc, slot, ctrl_iface, buf);
    let mac = query_mac(hc, slot, ctrl_iface, buf);

    // Empfangsfläche + Sendepuffer, Empfang armieren
    let in_ep = InEp::new(hc.dma, in_dci).ok_or("kein Speicher")?;
    let tx = dma_alloc(hc.dma, 1).ok_or("kein Speicher")?;
    let mut nl = NET.lock();
    let name = format!("usb{}", nl.len());
    crate::kprintln!(
        "[usb-net] {name}: RNDIS (slot {slot}) MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
        mac[0],
        mac[1],
        mac[2],
        mac[3],
        mac[4],
        mac[5]
    );
    nl.push(Box::new(RndisHandle {
        name: name.clone(),
        hc_index: hc.index,
        slot,
        in_dci,
        out_dci,
        mac,
        tx,
    }));
    drop(nl);
    {
        let mut list = NICS.lock();
        let mut nic = Nic {
            hc_index: hc.index,
            slot,
            name: name.clone(),
            in_ep,
            tx,
            rx: VecDeque::new(),
        };
        nic.in_ep.arm_all(hc, slot);
        list.push(nic);
    }
    Ok(Some(name))
}

/// Das Gerät in `slot` wurde abgezogen: die Netzkarte aus `NET` nehmen (ein Platzhalter hält den
/// Listenplatz), DMA-Seiten freigeben. Der xHCI-Ring und der Slot werden danach von `hotplug`
/// abgeräumt; ein erneutes Anstecken bindet eine neue Karte.
pub(super) fn remove(hc_index: usize, slot: u32) {
    let names: Vec<String> = NICS
        .lock()
        .iter()
        .filter(|n| n.hc_index == hc_index && n.slot == slot)
        .map(|n| n.name.clone())
        .collect();
    // erst aus der Netzliste nehmen (unter deren Sperre), dann die DMA-Seiten freigeben – so kann
    // kein laufender `send`/`recv` mehr auf die Seiten greifen, wenn sie freigegeben werden.
    for name in &names {
        let _ = crate::driver::remove_net(name);
        crate::kprintln!("[usb-net] {name}: entfernt");
    }
    let mut list = NICS.lock();
    for n in list
        .iter()
        .filter(|n| n.hc_index == hc_index && n.slot == slot)
    {
        n.in_ep.free();
        free_dma_page(n.tx);
    }
    list.retain(|n| !(n.hc_index == hc_index && n.slot == slot));
}

/// Ob die Schnittstelle die Daten-Schnittstelle einer USB-Netzfunktion sein könnte (CDC-Daten 0x0A).
pub(super) fn is_data_iface(d: &Desc) -> bool {
    d.class == 0x0A
}
