//! Intel-WLAN: Transport zwischen Kern und Karte (Familie BZ, Kontext-Information v2) – Register,
//! DMA-Speicher, der Empfangsring mit Wiederverwendung der Puffer, der Befehlsring und die
//! Sende-Warteschlangen für Rahmen. Unterlage: der offene Linux-Treiber `iwlwifi` als Beschreibung
//! (`iwl_pcie_rx_handle`, `iwl_txq_gen2_tx`, `iwl_txq_dyn_alloc`); eigener Code. Ohne
//! Unterbrechungen: der Kern fragt den RX-Status ab.

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub(super) const CSR_INT: u64 = 0x008;
const HBUS_TARG_WRPTR: u64 = 0x460;
/// MSI-X-Ursachen der Hardware (ALIVE Bit 0, SW_ERR Bit 25).
pub(super) const CSR_MSIX_HW_CAUSE: u64 = 0x2808;

/// Empfangsring: Plätze (Zweierpotenz) und davon mit 4-KiB-Puffern belegt.
pub(super) const RX_SLOTS: usize = 512;
const RX_BUFS: usize = 256;
/// Befehlsring (MTR): Plätze à 256 Byte. 128 wie Linux (`min_txq_size`): mit 32 stürzte die Firmware
/// beim ersten Umlauf des Schreibzeigers ab (sie rechnet mit mindestens 128 Plätzen).
pub(super) const CMD_SLOTS: usize = 128;
/// Die Schreibzeiger der Sendeseite laufen wie bei Linux (BZ: `max_tfd_queue_size`) bis 65536 um,
/// nicht an der Ringgröße; der Platz im Ring ist der Zeiger modulo Ringgröße.
const PTR_WRAP: usize = 65536;
/// Plätze einer Sende-Warteschlange für Rahmen.
const TX_SLOTS: usize = 256;
/// Einträge der Bytezähler-Tabelle einer Sende-Warteschlange (BZ: bis 4096, wir nutzen `TX_SLOTS`).
const BC_ENTRIES: usize = 4096;
/// Erster Teil eines Rahmens (`IWL_FIRST_TB_SIZE`): Kopf des Sendebefehls.
const FIRST_TB: usize = 20;

pub(super) struct Hw {
    pub(super) bar: u64,
    /// The card for the IOMMU: every buffer of [`dma`] goes into its domain only.
    pub(super) dma: crate::iommu::DmaDev,
}

impl Hw {
    pub(super) fn r(&self, o: u64) -> u32 {
        // SAFETY: BAR0 is identity-mapped uncached by the PCI scan; every offset used lies in the
        // CSR/HBUS window or the MSI-X cause registers of the 16-KiB BAR.
        unsafe { core::ptr::read_volatile((self.bar + o) as *const u32) }
    }
    pub(super) fn w(&self, o: u64, v: u32) {
        // SAFETY: as in `r`; writes go to documented CSR/HBUS registers only.
        unsafe { core::ptr::write_volatile((self.bar + o) as *mut u32, v) }
    }
    pub(super) fn w64(&self, o: u64, v: u64) {
        self.w(o, v as u32);
        self.w(o + 4, (v >> 32) as u32);
    }
    pub(super) fn set(&self, o: u64, bits: u32) {
        self.w(o, self.r(o) | bits);
    }
    pub(super) fn poll(&self, o: u64, bits: u32, ms: u64) -> bool {
        let end = crate::arch::uptime_ms() + ms;
        while crate::arch::uptime_ms() < end {
            if self.r(o) & bits == bits {
                return true;
            }
            crate::arch::pause();
        }
        self.r(o) & bits == bits
    }
    /// Unterbrechungsursachen: alter Weg (CSR_INT) und MSI-X-Hardwareursachen zusammen.
    pub(super) fn ints(&self) -> u32 {
        self.r(CSR_INT) | self.r(CSR_MSIX_HW_CAUSE)
    }
    /// Die Firmware meldet einen Fehler (BZ: MSI-X-Ursache Bit 5; bleibt bis zum Löschen stehen).
    pub(super) fn fw_failed(&self) -> bool {
        self.r(CSR_MSIX_HW_CAUSE) & (1 << 5) != 0
    }
    /// Peripherie-Register lesen (UMAC-Bereich bei BZ ab 0x300000), bei gehaltenem MAC-Zugang.
    pub(super) fn read_umac_prph(&self, addr: u32) -> u32 {
        self.w(0x448, ((addr + 0x30_0000) & 0x00ff_ffff) | (3 << 24));
        self.r(0x450)
    }
    /// Peripherie-Register schreiben (UMAC-Bereich bei BZ ab 0x300000), bei gehaltenem MAC-Zugang.
    pub(super) fn write_umac_prph(&self, addr: u32, v: u32) {
        self.w(0x444, ((addr + 0x30_0000) & 0x00ff_ffff) | (3 << 24));
        self.w(0x44c, v);
    }
    /// Wörter ab `addr` aus dem Gerätespeicher (HBUS_TARG_MEM, bei gehaltenem MAC-Zugang).
    pub(super) fn sram(&self, addr: u32, n: usize) -> Vec<u32> {
        self.w(0x40c, addr);
        (0..n).map(|_| self.r(0x41c)).collect()
    }
}

/// Zusammenhängende, genullte Kern-Seiten für DMA (identisch abgebildet: Adresse = Gerätadresse),
/// eingetragen in die IOMMU-Domäne der Karte `h` – nur sie erreicht sie (`iommu::dma_alloc`). Sie
/// bleiben bis zum nächsten Start (wie bisher; ein Wiederanlauf teilt neu zu).
pub(super) fn dma(h: &Hw, bytes: usize) -> Result<u64, String> {
    crate::iommu::dma_alloc(h.dma, bytes.div_ceil(4096).max(1))
        .ok_or_else(|| String::from("no memory"))
}

pub(super) fn put(base: u64, off: usize, bytes: &[u8]) {
    // SAFETY: `base` is a buffer from `dma` large enough for every offset written by this driver.
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), (base + off as u64) as *mut u8, bytes.len())
    }
}
pub(super) fn put16(base: u64, off: usize, v: u16) {
    put(base, off, &v.to_le_bytes());
}
pub(super) fn put32(base: u64, off: usize, v: u32) {
    put(base, off, &v.to_le_bytes());
}
pub(super) fn put64(base: u64, off: usize, v: u64) {
    put(base, off, &v.to_le_bytes());
}
pub(super) fn get16(base: u64, off: usize) -> u16 {
    // SAFETY: as in `put`; the device writes these buffers, read volatile.
    unsafe { core::ptr::read_volatile((base + off as u64) as *const u16) }
}
fn get32(base: u64, off: usize) -> u32 {
    // SAFETY: as in `get16`.
    unsafe { core::ptr::read_volatile((base + off as u64) as *const u32) }
}
/// `n` Bytes ab `base + off` kopieren (der Empfangspuffer ist eine Seite, `off + n` ≤ 4096).
fn copy_out(base: u64, off: usize, n: usize) -> Vec<u8> {
    let mut v = alloc::vec![0u8; n];
    // SAFETY: `base` is a 4-KiB receive buffer from `dma`; the caller keeps `off + n` within it and
    // the device has finished writing it (the slot is closed).
    unsafe { core::ptr::copy_nonoverlapping((base + off as u64) as *const u8, v.as_mut_ptr(), n) };
    v
}

/// Empfang: freie Puffer (16 B je Eintrag), fertige (4 B, BZ), Status (2 B) und die Puffer selbst.
pub(super) struct Rx {
    pub(super) bd: u64,
    pub(super) used: u64,
    pub(super) stts: u64,
    bufs: Vec<u64>,
    /// Nächster gelesener Platz im Ring der fertigen Puffer.
    read: u16,
    /// Nächster Platz im Ring der freien Puffer.
    write: usize,
}

impl Rx {
    pub(super) fn alloc(h: &Hw) -> Result<Rx, String> {
        Ok(Rx {
            bd: dma(h, RX_SLOTS * 16)?,
            used: dma(h, RX_SLOTS * 4)?,
            stts: dma(h, 64)?,
            bufs: (0..RX_BUFS)
                .map(|_| dma(h, 4096))
                .collect::<Result<_, _>>()?,
            read: 0,
            write: 0,
        })
    }

    /// Alle Puffer in den Ring der freien (nach ALIVE: die Firmware hat den Empfang eingerichtet).
    pub(super) fn restock(&mut self, h: &Hw) {
        for rbid in 1..=self.bufs.len() {
            self.give(rbid as u16);
        }
        self.kick(h);
    }

    fn give(&mut self, rbid: u16) {
        let Some(&addr) = self.bufs.get(rbid as usize - 1) else {
            return;
        };
        let slot = self.write % RX_SLOTS;
        put64(self.bd, slot * 16 + 8, addr);
        put16(self.bd, slot * 16, rbid);
        self.write += 1;
    }

    fn kick(&self, h: &Hw) {
        // Schreibzeiger in Achterschritten (wie Linux `write_actual`), Warteschlange 0 = 512 << 16
        let wr = ((self.write % RX_SLOTS) & !7) as u32;
        h.w(HBUS_TARG_WRPTR, wr | (512 << 16));
    }

    /// Fertige Pakete abholen (je Puffer eins), Puffer gleich wieder freigeben.
    pub(super) fn take(&mut self, h: &Hw, out: &mut VecDeque<Vec<u8>>) -> usize {
        let closed = (get16(self.stts, 0) & 0xfff) % RX_SLOTS as u16;
        let mut n = 0;
        while self.read != closed {
            let rbid = get16(self.used, self.read as usize * 4);
            self.read = (self.read + 1) % RX_SLOTS as u16;
            let Some(&b) = self.bufs.get((rbid as usize).wrapping_sub(1)) else {
                continue;
            };
            let len = (get32(b, 0) & 0x3fff) as usize;
            out.push_back(copy_out(b, 0, (4 + len).min(4096)));
            self.give(rbid);
            n += 1;
        }
        if n > 0 {
            self.kick(h);
        }
        n
    }
}

/// Eine Sende-Warteschlange der Firmware für Rahmen: TFD-Ring, Bytezähler, je Platz ein Puffer.
/// Belegt sind die Plätze von `read` bis `write`; frei werden sie, wenn die Firmware meldet, bis
/// zu welchem Index sie fertig ist – im Sendeergebnis (`TX_RSP`, ein Rahmen) und in der
/// Block-Ack-Meldung (`BA_NOTIF`) für Rahmen, die sie gebündelt (A-MPDU) gesendet hat. Diese
/// bekommen kein Sendeergebnis: wer nur `TX_RSP` zählt, sieht die Warteschlange volllaufen.
pub(super) struct TxQ {
    /// Nummer der Warteschlange in der Firmware.
    pub(super) id: u16,
    tfd: u64,
    bc: u64,
    bufs: Vec<u64>,
    write: usize,
    /// Erster Platz, den die Firmware noch nicht zurückgegeben hat.
    read: usize,
    /// Zurückgegebene Rahmen: nach einem Sendeergebnis, nach einer Block-Ack-Meldung.
    pub(super) done_single: u64,
    pub(super) done_ba: u64,
    /// Meldungen mit einem Index außerhalb der belegten Plätze (verworfen, wie Linux).
    pub(super) bad_index: u32,
}

impl TxQ {
    /// Speicher für eine Warteschlange; die Firmware erfährt die Adressen über `SCD_QUEUE_CONFIG_CMD`.
    pub(super) fn alloc(h: &Hw) -> Result<TxQ, String> {
        Ok(TxQ {
            id: 0,
            tfd: dma(h, TX_SLOTS * 256)?,
            bc: dma(h, BC_ENTRIES * 2)?,
            bufs: (0..TX_SLOTS)
                .map(|_| dma(h, 4096))
                .collect::<Result<_, _>>()?,
            write: 0,
            read: 0,
            done_single: 0,
            done_ba: 0,
            bad_index: 0,
        })
    }

    /// Nach dem Anlegen in der Firmware: Nummer und Schreibzeiger übernehmen; nichts ist belegt.
    pub(super) fn reset(&mut self, id: u16, write: usize) {
        self.id = id;
        self.write = write;
        self.read = write;
    }

    /// Gesendet, aber von der Firmware noch nicht zurückgegeben.
    pub(super) fn inflight(&self) -> usize {
        self.write.wrapping_sub(self.read)
    }

    /// No slot is free until the firmware reports frames as sent (`BA_NOTIF`, taken in `pump`).
    pub(super) fn full(&self) -> bool {
        self.inflight() + 2 >= TX_SLOTS
    }

    /// Ein Sendeergebnis ohne Index (zu kurz): der älteste belegte Platz wird frei.
    pub(super) fn reclaim_one(&mut self) -> usize {
        let next = (self.read.wrapping_add(1) % PTR_WRAP) as u16;
        self.reclaim(next, false)
    }

    /// Die Firmware ist mit den Plätzen bis `index` (ausschließlich) fertig: sie werden frei.
    /// `ba`: aus einer Block-Ack-Meldung. Gibt die Zahl der frei gewordenen Plätze.
    pub(super) fn reclaim(&mut self, index: u16, ba: bool) -> usize {
        match ultar_iwl::ba::reclaimed(self.read, self.inflight(), index, TX_SLOTS) {
            Some(n) => {
                self.read = self.read.wrapping_add(n);
                if ba {
                    self.done_ba += n as u64;
                } else {
                    self.done_single += n as u64;
                }
                n
            }
            None => {
                self.bad_index = self.bad_index.saturating_add(1);
                0
            }
        }
    }

    pub(super) fn slots(&self) -> u32 {
        TX_SLOTS as u32
    }
    pub(super) fn tfd_addr(&self) -> u64 {
        self.tfd
    }
    pub(super) fn bc_addr(&self) -> u64 {
        self.bc
    }

    /// Einen Sendebefehl (`TX_CMD` mit Rahmen, `cmd` ohne Kopf) einreihen. `frame_len` ist die
    /// Rahmenlänge, die der Bytezähler trägt.
    pub(super) fn push(&mut self, h: &Hw, cmd: &[u8], frame_len: u16) -> Result<(), String> {
        if self.full() {
            return Err(String::from("tx queue full"));
        }
        if cmd.len() + 4 > 4096 {
            return Err(String::from("frame too long"));
        }
        let idx = self.write % TX_SLOTS;
        let buf = self.bufs[idx];
        // kurzer Befehlskopf: TX_CMD, Gruppe 0, Folge = Warteschlange << 8 | Platz
        let seq = (self.id << 8) | idx as u16;
        put(buf, 0, &[0x1c, 0]);
        put16(buf, 2, seq);
        put(buf, 4, cmd);
        let total = 4 + cmd.len();
        let tfd = self.tfd + (idx * 256) as u64;
        put(tfd, 0, &[0u8; 32]);
        put16(tfd, 0, 2);
        put16(tfd, 2, FIRST_TB as u16);
        put64(tfd, 4, buf);
        put16(tfd, 12, (total - FIRST_TB) as u16);
        put64(tfd, 14, buf + FIRST_TB as u64);
        // Bytezähler (ab AX210 in Bytes), ein 64-Byte-Abschnitt des TFD genügt
        put16(self.bc, idx * 2, frame_len & 0x3fff);
        self.write = self.write.wrapping_add(1);
        h.w(
            HBUS_TARG_WRPTR,
            (self.write % PTR_WRAP) as u32 | ((self.id as u32) << 16),
        );
        Ok(())
    }
}

/// Der Befehlsring und die laufende Folgenummer.
pub(super) struct Cmd {
    q: u64,
    /// Je Platz ein Puffer für Kopf und Nutzlast (größter Befehl: die Suche, knapp 2 KiB).
    bufs: Vec<u64>,
    write: usize,
    /// Fehlertabellen im Gerätespeicher: LMAC0, UMAC (aus ALIVE).
    pub(super) errs: [u32; 2],
}

/// Die Karte im Betrieb: Register, Empfang, Befehle; eingetroffene Pakete, die keine erwartete
/// Antwort waren, warten in `pending` auf den Verteiler.
pub struct Trans {
    pub(super) h: Hw,
    pub(super) rx: Rx,
    pub(super) cmd: Cmd,
    pub(super) pending: VecDeque<Vec<u8>>,
}

impl Trans {
    pub(super) fn new(h: Hw, rx: Rx, cmdq: u64) -> Result<Trans, String> {
        let bufs = (0..CMD_SLOTS)
            .map(|_| dma(&h, 4096))
            .collect::<Result<_, _>>()?;
        Ok(Trans {
            h,
            rx,
            cmd: Cmd {
                q: cmdq,
                bufs,
                write: 0,
                errs: [0, 0],
            },
            pending: VecDeque::new(),
        })
    }

    /// Fertige Pakete in `pending` holen.
    pub(super) fn poll(&mut self) -> usize {
        self.rx.take(&self.h, &mut self.pending)
    }

    /// Nach einem Firmware-Fehler (CSR_INT.SW_ERR): Kennung und Daten aus beiden Fehlertabellen.
    pub(super) fn fw_error(&self) -> String {
        if !self.h.fw_failed() {
            return String::new();
        }
        let l = self.h.sram(self.cmd.errs[0], 10);
        let u = self.h.sram(self.cmd.errs[1], 15);
        format!(
            " fw-error lmac id={:#x} data={:#x}/{:#x}/{:#x} umac id={:#x} data={:#x}/{:#x}/{:#x} cmd={:#x}",
            l[1], l[7], l[8], l[9], u[1], u[6], u[7], u[8], u[13]
        )
    }

    /// Einen Befehl in den Befehlsring legen, ohne auf die Antwort zu warten; gibt die Folgenummer.
    pub(super) fn post(
        &mut self,
        (group, id): ultar_iwl::cmd::Id,
        payload: &[u8],
    ) -> Result<u16, String> {
        // Mit breitem Kopf tragen Befehle ohne Gruppe die Gruppe 1 (LONG_GROUP); Gruppe 0 lässt die Firmware abstürzen.
        let group = if group == 0 { 1 } else { group };
        let idx = self.cmd.write % CMD_SLOTS;
        let seq = idx as u16; // Warteschlange 0
        let mut body = Vec::with_capacity(8 + payload.len());
        body.extend_from_slice(&[id, group]);
        body.extend_from_slice(&seq.to_le_bytes());
        body.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        body.extend_from_slice(&[0, 0]); // reserved, version
        body.extend_from_slice(payload);
        if body.len() > 4096 {
            return Err(String::from("command too long"));
        }
        let buf = self.cmd.bufs[idx];
        put(buf, 0, &body);
        let tfd = self.cmd.q + (idx * 256) as u64;
        put(tfd, 0, &[0u8; 256]);
        put16(tfd, 2, body.len() as u16);
        put64(tfd, 4, buf);
        put16(tfd, 0, 1);
        self.cmd.write += 1;
        self.h
            .w(HBUS_TARG_WRPTR, (self.cmd.write % PTR_WRAP) as u32);
        Ok(seq)
    }

    /// Einen Befehl senden und auf die Antwort mit derselben Folgenummer warten (ihre Nutzlast).
    pub(super) fn send(
        &mut self,
        id: ultar_iwl::cmd::Id,
        payload: &[u8],
    ) -> Result<Vec<u8>, String> {
        let seq = self.post(id, payload)?;
        let want = id;
        self.wait(1000, |p| p.answers(seq) && p.cmd == want.1)
            .ok_or_else(|| {
                format!(
                    "no answer to {:#x}/{:#x} (int={:#x}){}",
                    id.0,
                    id.1,
                    self.h.ints(),
                    self.fw_error()
                )
            })
    }

    /// Wartet bis `ms` auf ein Paket, das `want` erfüllt (seine Nutzlast); andere bleiben in `pending`.
    pub(super) fn wait(
        &mut self,
        ms: u64,
        want: impl Fn(&ultar_iwl::rx::Packet<'_>) -> bool,
    ) -> Option<Vec<u8>> {
        let end = crate::arch::uptime_ms() + ms;
        let mut seen = 0usize;
        loop {
            self.poll();
            while seen < self.pending.len() {
                let hit = ultar_iwl::rx::packet(&self.pending[seen]).is_some_and(|p| want(&p));
                if hit {
                    let raw = self.pending.remove(seen)?;
                    return ultar_iwl::rx::packet(&raw).map(|p| p.payload.to_vec());
                }
                seen += 1;
            }
            if crate::arch::uptime_ms() >= end {
                return None;
            }
            crate::arch::pause();
        }
    }
}
