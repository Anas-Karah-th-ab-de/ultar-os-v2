//! Intel-WLAN Stufe W1b: Firmware über die Kontext-Information (v2, Familien AX210/BZ) in die Karte laden
//! und auf ALIVE warten. Unterlage: der offene Linux-Treiber `iwlwifi` als Beschreibung (Strukturen
//! `iwl_context_info_v2`, `iwl_prph_scratch`, Ablauf `iwl_trans_pcie_gen2_start_fw`); eigener Code.
//! Ohne Unterbrechungen: der Kern fragt `CSR_INT` und den RX-Status ab. Nur auf Wunsch
//! (`/data/ultar/entwickler/wlan-start`), weil die Karte danach bis zum Neustart „läuft“.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const CSR_HW_IF_CONFIG: u64 = 0x000; // auch CSR_CTXT_INFO_BOOT_CTRL
const CSR_INT: u64 = 0x008;
const CSR_INT_MASK: u64 = 0x00c;
const CSR_GP_CNTRL: u64 = 0x024;
const CSR_HW_REV: u64 = 0x028;
const CSR_FUNC_SCRATCH: u64 = 0x02c;
const CSR_UCODE_DRV_GP1_CLR: u64 = 0x05c;
const CSR_MBOX_SET: u64 = 0x088;
const CSR_MAC_SHADOW_REG_CTRL: u64 = 0x0a8;
const CSR_GIO_CHICKEN_BITS: u64 = 0x100;
const CSR_CTXT_INFO_ADDR: u64 = 0x118;
const CSR_IML_DATA_ADDR: u64 = 0x120;
const CSR_IML_SIZE_ADDR: u64 = 0x128;
const CSR_IML_RESP_ADDR: u64 = 0x12c;
const CSR_DBG_HPET_MEM: u64 = 0x240;
const HBUS_TARG_WRPTR: u64 = 0x460;

const IF_PCI_OWN_SET: u32 = 0x0040_0000;
const IF_HAP_WAKE: u32 = 0x0008_0000;
const AUTO_FUNC_BOOT_ENA: u32 = 1 << 1;
const GP_MAC_INIT: u32 = 1 << 6;
const GP_ROM_START: u32 = 1 << 7;
const GP_MAC_STATUS: u32 = 1 << 20;
const GP_BZ_MAC_ACCESS_REQ: u32 = 1 << 21;
const GP_HW_RF_KILL_SW: u32 = 1 << 27;
const INT_ALIVE: u32 = 1 << 0;
const INT_FH_RX: u32 = 1 << 31;

const RB_SIZE_4K: u32 = 1 << 16;
const MTR_MODE: u32 = 1 << 17;
const MTR_FORMAT_256B: u32 = 0xc_0000;

/// Empfangsring: Plätze (Zweierpotenz) und davon mit 4-KiB-Puffern belegt.
const RX_SLOTS: usize = 512;
const RX_BUFS: usize = 128;
/// Befehlsring (MTR): Plätze à 256 Byte.
const CMD_SLOTS: usize = 32;

struct Hw {
    bar: u64,
}

impl Hw {
    fn r(&self, o: u64) -> u32 {
        // SAFETY: BAR0 is identity-mapped uncached by the PCI scan; every offset used lies in the
        // CSR/HBUS window (< 0x1000) of the 16-KiB BAR.
        unsafe { core::ptr::read_volatile((self.bar + o) as *const u32) }
    }
    fn w(&self, o: u64, v: u32) {
        // SAFETY: as in `r`; writes go to documented CSR/HBUS registers only.
        unsafe { core::ptr::write_volatile((self.bar + o) as *mut u32, v) }
    }
    fn w64(&self, o: u64, v: u64) {
        self.w(o, v as u32);
        self.w(o + 4, (v >> 32) as u32);
    }
    fn set(&self, o: u64, bits: u32) {
        self.w(o, self.r(o) | bits);
    }
    fn poll(&self, o: u64, bits: u32, ms: u64) -> bool {
        let end = crate::arch::uptime_ms() + ms;
        while crate::arch::uptime_ms() < end {
            if self.r(o) & bits == bits {
                return true;
            }
            crate::arch::pause();
        }
        self.r(o) & bits == bits
    }
}

/// Zusammenhängende, genullte Kern-Seiten für DMA (identisch abgebildet: Adresse = Gerätadresse).
fn dma(bytes: usize) -> Result<u64, String> {
    crate::mem::alloc_pages(bytes.div_ceil(4096).max(1)).ok_or_else(|| String::from("no memory"))
}

fn put(base: u64, off: usize, bytes: &[u8]) {
    // SAFETY: `base` is a buffer from `dma` large enough for every offset written by this module.
    unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), (base + off as u64) as *mut u8, bytes.len()) }
}
fn put16(base: u64, off: usize, v: u16) {
    put(base, off, &v.to_le_bytes());
}
fn put32(base: u64, off: usize, v: u32) {
    put(base, off, &v.to_le_bytes());
}
fn put64(base: u64, off: usize, v: u64) {
    put(base, off, &v.to_le_bytes());
}
fn get16(base: u64, off: usize) -> u16 {
    // SAFETY: as in `put`; the device writes these buffers, read volatile.
    unsafe { core::ptr::read_volatile((base + off as u64) as *const u16) }
}

/// Die Abschnitte der Laufzeit-Firmware: LMAC (vor dem CPU-Trenner), UMAC, ausgelagerte.
fn sections(fw: &[u8]) -> Result<[Vec<&[u8]>; 3], String> {
    let (_, tlvs) = super::iwl_fw::parse(fw).ok_or("ucode invalid")?;
    let mut out: [Vec<&[u8]>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut part = 0;
    for t in tlvs.iter().filter(|t| t.typ == 19 && t.data.len() >= 4) {
        let off = u32::from_le_bytes([t.data[0], t.data[1], t.data[2], t.data[3]]);
        if off == super::iwl_fw::SEP_CPU || off == super::iwl_fw::SEP_PAGING {
            part = (part + 1).min(2);
            continue;
        }
        out[part].push(&t.data[4..]);
    }
    Ok(out)
}

fn iml(fw: &[u8]) -> Option<&[u8]> {
    super::iwl_fw::parse(fw)?.1.into_iter().find(|t| t.typ == 52).map(|t| t.data)
}

/// Karte bereit machen und einschalten (prepare_card_hw + apm_init der Familie BZ).
fn power_up(h: &Hw, log: &mut String) -> Result<(), String> {
    h.set(CSR_HW_IF_CONFIG, IF_PCI_OWN_SET);
    if !h.poll(CSR_HW_IF_CONFIG, IF_PCI_OWN_SET, 50) {
        return Err(format!("not ready (hw_if_config {:#x})", h.r(CSR_HW_IF_CONFIG)));
    }
    h.set(CSR_MBOX_SET, 1 << 5); // OS_ALIVE
    h.w(CSR_INT, 0xffff_ffff);
    h.w(CSR_INT_MASK, 0);
    if h.r(CSR_GP_CNTRL) & GP_HW_RF_KILL_SW == 0 {
        *log += "rfkill on\n";
    }
    h.w(CSR_UCODE_DRV_GP1_CLR, 0x2); // SW_BIT_RFKILL
    h.w(CSR_UCODE_DRV_GP1_CLR, 0x4); // CMD_BLOCKED
    h.set(CSR_GIO_CHICKEN_BITS, 0x0080_0000); // L1A_NO_L0S_RX
    h.set(CSR_DBG_HPET_MEM, 0xffff_0000);
    h.set(CSR_HW_IF_CONFIG, IF_HAP_WAKE);
    h.set(CSR_GP_CNTRL, GP_BZ_MAC_ACCESS_REQ | GP_MAC_INIT);
    if !h.poll(CSR_GP_CNTRL, GP_MAC_STATUS, 25) {
        return Err(format!("mac not ready (gp_cntrl {:#x})", h.r(CSR_GP_CNTRL)));
    }
    *log += &format!("powered gp_cntrl={:#x}\n", h.r(CSR_GP_CNTRL));
    Ok(())
}

/// Empfang: freie Puffer (16 B je Eintrag), fertige (4 B, BZ), Status (2 B) und die Puffer selbst.
struct Rx {
    bd: u64,
    used: u64,
    stts: u64,
    bufs: Vec<u64>,
}

fn rx_alloc() -> Result<Rx, String> {
    let rx = Rx { bd: dma(RX_SLOTS * 16)?, used: dma(RX_SLOTS * 4)?, stts: dma(64)?, bufs: (0..RX_BUFS).map(|_| dma(4096)).collect::<Result<_, _>>()? };
    Ok(rx)
}

/// Firmware-Abschnitte in DMA-Speicher und ihre Adressen in die DRAM-Karte (ab `map`).
fn load_sections(fw: &[u8], scratch: u64, map: usize, log: &mut String) -> Result<(), String> {
    let s = sections(fw)?;
    *log += &format!("sections lmac={} umac={} paging={}\n", s[0].len(), s[1].len(), s[2].len());
    // DRAM-Karte: umac_img[64], lmac_img[64], virtual_img[64]
    for (part, slot) in [(1usize, 0usize), (0, 64), (2, 128)] {
        if s[part].len() > 64 {
            return Err(String::from("too many sections"));
        }
        for (i, d) in s[part].iter().enumerate() {
            let a = dma(d.len())?;
            put(a, 0, d);
            put64(scratch, map + (slot + i) * 8, a);
        }
    }
    Ok(())
}

// prph_scratch (PERIPH_SCRATCH_S): Kopf 84 B, dann fseq_override, step_analog, 8 frei, DRAM-Karte ab 124.
const PS_MAP: usize = 124;
const PS_SIZE: usize = PS_MAP + 3 * 64 * 8 + 8 * 8;
const PS_SIZE_NO_FSEQ: usize = PS_MAP + 3 * 64 * 8;

/// Kontext-Information, Peripherie-Bereich und IML anlegen; Adressen in die Karte schreiben.
fn context(h: &Hw, fw: &[u8], rx: &Rx, log: &mut String) -> Result<(), String> {
    let iml = iml(fw).ok_or("ucode without IML")?;
    let scratch = dma(PS_SIZE)?;
    put16(scratch, 0, h.r(CSR_HW_REV) as u16); // version.mac_id
    put16(scratch, 4, (PS_SIZE / 4) as u16); // version.size (DW)
    put32(scratch, 8, RB_SIZE_4K | MTR_MODE | MTR_FORMAT_256B);
    put64(scratch, 48, rx.bd); // rbd_cfg.free_rbd_addr
    load_sections(fw, scratch, PS_MAP, log)?;
    let info = dma(4096)?; // prph_info; zweite Hälfte: Schein-Zeiger für TR/CR
    let cmdq = dma(CMD_SLOTS * 256)?;
    let ctxt = dma(104)?;
    put64(ctxt, 8, info);
    put64(ctxt, 16, rx.stts); // cr_head_idx_arr
    put64(ctxt, 24, info + 2048); // tr_tail_idx_arr
    put64(ctxt, 32, info + 3072); // cr_tail_idx_arr
    put64(ctxt, 52, cmdq); // mtr_base
    put64(ctxt, 60, rx.used); // mcr_base
    put16(ctxt, 68, (CMD_SLOTS.trailing_zeros() - 3) as u16); // mtr_size
    put16(ctxt, 70, RX_SLOTS.trailing_zeros() as u16); // mcr_size
    put64(ctxt, 88, scratch);
    put32(ctxt, 96, PS_SIZE_NO_FSEQ as u32);
    let iml_dma = dma(iml.len())?;
    put(iml_dma, 0, iml);
    // Abschattung, Unterbrechungen nur ALIVE + RX, dann Selbstladen anstoßen
    h.set(CSR_MAC_SHADOW_REG_CTRL, 0x800f_ffff);
    h.w(CSR_INT_MASK, INT_ALIVE | INT_FH_RX);
    h.w64(CSR_CTXT_INFO_ADDR, ctxt);
    h.w64(CSR_IML_DATA_ADDR, iml_dma);
    h.w(CSR_IML_SIZE_ADDR, iml.len() as u32);
    h.set(CSR_HW_IF_CONFIG, AUTO_FUNC_BOOT_ENA);
    // BZ: CPU über ROM_START starten
    h.w(CSR_FUNC_SCRATCH, 0x0101_0101);
    h.set(CSR_GP_CNTRL, GP_ROM_START);
    *log += &format!("kicked ctxt={ctxt:#x} iml={} bytes\n", iml.len());
    Ok(())
}

/// Freie Puffer in den Ring (nach ALIVE: die Firmware hat den Empfang eingerichtet).
fn restock(h: &Hw, rx: &Rx) {
    for (i, b) in rx.bufs.iter().enumerate() {
        put64(rx.bd, i * 16 + 8, *b);
        put16(rx.bd, i * 16, (i + 1) as u16);
    }
    let wr = (rx.bufs.len() & !7) as u32;
    h.w(HBUS_TARG_WRPTR, wr | (512 << 16));
}

/// Wartet auf ALIVE und liest die erste Empfangsmeldung.
fn wait_alive(h: &Hw, rx: &Rx, log: &mut String) -> Result<(), String> {
    let t0 = crate::arch::uptime_ms();
    if !h.poll(CSR_INT, INT_ALIVE, 2000) {
        return Err(format!(
            "no ALIVE: int={:#x} gp_cntrl={:#x} iml_resp={:#x} scratch={:#x}",
            h.r(CSR_INT),
            h.r(CSR_GP_CNTRL),
            h.r(CSR_IML_RESP_ADDR),
            h.r(CSR_FUNC_SCRATCH)
        ));
    }
    *log += &format!("ALIVE interrupt after {} ms\n", crate::arch::uptime_ms() - t0);
    h.w(CSR_INT, INT_ALIVE);
    restock(h, rx);
    let end = crate::arch::uptime_ms() + 1000;
    while get16(rx.stts, 0) == 0 && crate::arch::uptime_ms() < end {
        crate::arch::pause();
    }
    let closed = get16(rx.stts, 0);
    if closed == 0 {
        return Err(format!("no rx packet after ALIVE (int={:#x})", h.r(CSR_INT)));
    }
    let id = get16(rx.used, 0) as usize;
    let buf = *rx.bufs.get(id.wrapping_sub(1)).ok_or("bad rbid")?;
    let w = |o: usize| u32::from_le_bytes([0, 1, 2, 3].map(|k| byte(buf, o + k)));
    let len = w(0) & 0x3fff;
    let (cmd, group) = (byte(buf, 4), byte(buf, 5));
    let status = u16::from_le_bytes([byte(buf, 8), byte(buf, 9)]);
    *log += &format!("rx closed={closed} rbid={id} len={len} cmd={cmd:#x} group={group:#x} status={status:#06x}{}\n", if status == 0xcafe { " (ALIVE ok)" } else { "" });
    Ok(())
}

fn byte(base: u64, off: usize) -> u8 {
    // SAFETY: `base` is a 4-KiB receive buffer from `dma`; `off` < 4096.
    unsafe { core::ptr::read_volatile((base + off as u64) as *const u8) }
}

/// Stufe W1b für die Karte an `bar` mit der Firmware `fw`: Bericht für `/proc/ultar/wlan`.
pub fn start(bar: u64, fw: &[u8]) -> String {
    let h = Hw { bar };
    let mut log = String::new();
    let r = power_up(&h, &mut log).and_then(|_| rx_alloc()).and_then(|rx| {
        context(&h, fw, &rx, &mut log)?;
        wait_alive(&h, &rx, &mut log)
    });
    if let Err(e) = r {
        log += &format!("error {e}\n");
    }
    log
}
