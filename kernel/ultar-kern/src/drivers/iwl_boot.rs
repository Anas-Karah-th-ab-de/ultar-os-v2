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
const CSR_GIO_REG: u64 = 0x03c;
const GIO_L0S_DISABLED: u32 = 0x2;
const WFPM_CTRL_REG: u32 = 0xa0_3030;
const WFPM_AUX_IF_MAC_OWNER: u32 = 0x8000_0000;
const GP_SW_RESET: u32 = 1 << 31;
const CSR_INT_COALESCING: u64 = 0x004;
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
const EDBG_DEST_DRAM: u32 = 1 << 8;
const EARLY_DEBUG_EN: u32 = 1 << 4;
/// MSI-X-Ursachen der Hardware (ALIVE Bit 0, SW_ERR Bit 25) – wie Linux mit MSI-X betrieben.
const CSR_MSIX_HW_CAUSE: u64 = 0x2808;
const UREG_CHICK: u32 = 0xa0_5c00;
const UREG_CHICK_MSIX_ENABLE: u32 = 0x0200_0000;
const MONITOR_BYTES: usize = 1 << 20;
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
    // Wie Linux beim Erkennen: die MAC übernimmt die AUX-Schnittstelle (Funkteil), dann
    // Neustart der ganzen Karte (BZ: GP_CNTRL Bit 31) und Besitz erneut holen.
    h.set(CSR_GP_CNTRL, GP_BZ_MAC_ACCESS_REQ);
    if h.poll(CSR_GP_CNTRL, GP_MAC_STATUS, 25) {
        let w = read_umac_prph(h, WFPM_CTRL_REG);
        write_umac_prph(h, WFPM_CTRL_REG, w | WFPM_AUX_IF_MAC_OWNER);
    }
    h.w(CSR_GP_CNTRL, h.r(CSR_GP_CNTRL) & !GP_BZ_MAC_ACCESS_REQ);
    h.set(CSR_GP_CNTRL, GP_SW_RESET);
    crate::arch::sleep_us(15_000);
    h.set(CSR_HW_IF_CONFIG, IF_PCI_OWN_SET);
    if !h.poll(CSR_HW_IF_CONFIG, IF_PCI_OWN_SET, 50) {
        return Err(format!("not ready after reset (hw_if_config {:#x})", h.r(CSR_HW_IF_CONFIG)));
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
    // Wie Linux beim Erkennen der Karte: die MAC wird Herrin der AUX-Schnittstelle (Zugang zum
    // Funkteil). Ohne das stürzte die Firmware bei PHY_CONFIGURATION ab (UMAC 0x20100de0).
    let wfpm = read_umac_prph(h, WFPM_CTRL_REG);
    h.set(CSR_GIO_REG, GIO_L0S_DISABLED);
    h.w(CSR_INT_COALESCING, 0x40);
    // Wie Linux: MSI-X-Betrieb der Karte (Ursachen in 0x2800/0x2808; der Kern fragt weiter nur ab).
    write_umac_prph(h, UREG_CHICK, UREG_CHICK_MSIX_ENABLE);
    *log += &format!("powered gp_cntrl={:#x} wfpm={wfpm:#x}->{:#x}\n", h.r(CSR_GP_CNTRL), read_umac_prph(h, WFPM_CTRL_REG));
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
fn context(h: &Hw, fw: &[u8], rx: &Rx, log: &mut String) -> Result<(u64, u64), String> {
    let iml = iml(fw).ok_or("ucode without IML")?;
    let scratch = dma(PS_SIZE)?;
    put16(scratch, 0, h.r(CSR_HW_REV) as u16); // version.mac_id
    put16(scratch, 4, (PS_SIZE / 4) as u16); // version.size (DW)
    // Wie Linux ohne eigene Debug-Vorgabe: ein DRAM-Puffer für den Firmware-Monitor (hwm_cfg ab 32).
    let mon = dma(MONITOR_BYTES)?;
    put64(scratch, 32, mon);
    put32(scratch, 40, MONITOR_BYTES as u32);
    put32(scratch, 8, RB_SIZE_4K | MTR_MODE | MTR_FORMAT_256B | EDBG_DEST_DRAM | EARLY_DEBUG_EN);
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
    Ok((cmdq, scratch))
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
fn wait_alive(h: &Hw, rx: &Rx, log: &mut String) -> Result<(u16, [u32; 3], [u32; 2]), String> {
    let t0 = crate::arch::uptime_ms();
    let end = t0 + 2000;
    while ints(h) & INT_ALIVE == 0 && crate::arch::uptime_ms() < end {
        crate::arch::pause();
    }
    if ints(h) & INT_ALIVE == 0 {
        return Err(format!(
            "no ALIVE: int={:#x} gp_cntrl={:#x} iml_resp={:#x} scratch={:#x}",
            ints(h),
            h.r(CSR_GP_CNTRL),
            h.r(CSR_IML_RESP_ADDR),
            h.r(CSR_FUNC_SCRATCH)
        ));
    }
    *log += &format!("ALIVE interrupt after {} ms\n", crate::arch::uptime_ms() - t0);
    h.w(CSR_INT, INT_ALIVE);
    h.w(CSR_MSIX_HW_CAUSE, INT_ALIVE);
    restock(h, rx);
    let end = crate::arch::uptime_ms() + 1000;
    while get16(rx.stts, 0) == 0 && crate::arch::uptime_ms() < end {
        crate::arch::pause();
    }
    let closed = get16(rx.stts, 0);
    if closed == 0 {
        return Err(format!("no rx packet after ALIVE (int={:#x})", ints(h)));
    }
    let id = get16(rx.used, 0) as usize;
    let buf = *rx.bufs.get(id.wrapping_sub(1)).ok_or("bad rbid")?;
    let w = |o: usize| u32::from_le_bytes([0, 1, 2, 3].map(|k| byte(buf, o + k)));
    let len = w(0) & 0x3fff;
    let (cmd, group) = (byte(buf, 4), byte(buf, 5));
    let status = u16::from_le_bytes([byte(buf, 8), byte(buf, 9)]);
    *log += &format!("rx closed={closed} rbid={id} len={len} cmd={cmd:#x} group={group:#x} status={status:#06x}{}\n", if status == 0xcafe { " (ALIVE ok)" } else { "" });
    // UCODE_ALIVE_NTFY v8: Status, Flags, 2×LMAC (48 B), UMAC (16 B), dann die SKU (3×u32)
    let sku = [0, 1, 2].map(|i| w(8 + 116 + i * 4));
    *log += &format!("sku {:#x} {:#x} {:#x}\n", sku[0], sku[1], sku[2]);
    // Fehlertabellen im Gerätespeicher: LMAC0 error_event_table_ptr, UMAC error_info_addr
    let errs = [w(8 + 20), w(8 + 108)];
    Ok((1, sku, errs))
}

/// Befehlsring (W2): Schreibzeiger und gelesene Empfangsplätze.
struct Cmd {
    q: u64,
    write: usize,
    read: u16,
    errs: [u32; 2],
}

/// Wörter ab `addr` aus dem Gerätespeicher (HBUS_TARG_MEM, bei gehaltenem MAC-Zugang).
fn sram(h: &Hw, addr: u32, n: usize) -> Vec<u32> {
    h.w(0x40c, addr);
    (0..n).map(|_| h.r(0x41c)).collect()
}

/// Nach einem Firmware-Fehler (CSR_INT.SW_ERR): Kennung und Daten aus beiden Fehlertabellen.
fn fw_error(h: &Hw, c: &Cmd) -> String {
    if ints(h) & (1 << 25) == 0 {
        return String::new();
    }
    let l = sram(h, c.errs[0], 10);
    let u = sram(h, c.errs[1], 15);
    format!(
        " fw-error lmac id={:#x} data={:#x}/{:#x}/{:#x} umac id={:#x} data={:#x}/{:#x}/{:#x} cmd={:#x}",
        l[1], l[7], l[8], l[9], u[1], u[6], u[7], u[8], u[13]
    )
}

/// Einen Befehl (Gruppe, Kennung, Nutzlast) in den Befehlsring legen und auf die Antwort mit derselben
/// Folgenummer warten; jede andere Meldung unterwegs wird mitgeschrieben.
fn send(h: &Hw, rx: &Rx, c: &mut Cmd, group: u8, id: u8, payload: &[u8], log: &mut String) -> Result<Vec<u8>, String> {
    // Mit breitem Kopf tragen Befehle ohne Gruppe die Gruppe 1 (LONG_GROUP); Gruppe 0 lässt die Firmware abstürzen.
    let group = if group == 0 { 1 } else { group };
    let idx = c.write % CMD_SLOTS;
    let seq = idx as u16; // Warteschlange 0
    let mut body = Vec::with_capacity(8 + payload.len());
    body.extend_from_slice(&[id, group]);
    body.extend_from_slice(&seq.to_le_bytes());
    body.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    body.extend_from_slice(&[0, 0]); // reserved, version
    body.extend_from_slice(payload);
    let buf = dma(body.len())?;
    put(buf, 0, &body);
    let tfd = c.q + (idx * 256) as u64;
    put(tfd, 0, &[0u8; 256]);
    let first = body.len();
    let mut n = 0u16;
    for (off, len) in [(0usize, first), (first, body.len() - first)] {
        if len > 0 {
            put16(tfd, 2 + n as usize * 10, len as u16);
            put64(tfd, 4 + n as usize * 10, buf + off as u64);
            n += 1;
        }
    }
    put16(tfd, 0, n);
    c.write += 1;
    h.w(HBUS_TARG_WRPTR, (c.write % CMD_SLOTS) as u32);
    rx_wait(h, rx, c, 1000, |cmd, grp, s| cmd == id && (grp == group || grp == 0) && s & 0xff == seq, log)
        .ok_or_else(|| format!("no answer to {group:#x}/{id:#x} (int={:#x}){}", ints(h), fw_error(h, c)))
}

/// Liest Empfangsmeldungen, bis eine `want` erfüllt (ihre Nutzlast) oder `ms` vergangen sind.
fn rx_wait(h: &Hw, rx: &Rx, c: &mut Cmd, ms: u64, want: impl Fn(u8, u8, u16) -> bool, log: &mut String) -> Option<Vec<u8>> {
    let end = crate::arch::uptime_ms() + ms;
    while crate::arch::uptime_ms() < end {
        let closed = get16(rx.stts, 0) % RX_SLOTS as u16;
        while c.read != closed {
            let rb = get16(rx.used, c.read as usize * 4) as usize;
            c.read = (c.read + 1) % RX_SLOTS as u16;
            let Some(&b) = rx.bufs.get(rb.wrapping_sub(1)) else { continue };
            let len = (u32::from_le_bytes([0, 1, 2, 3].map(|k| byte(b, k))) & 0x3fff) as usize;
            let (cmd, grp) = (byte(b, 4), byte(b, 5));
            let s = u16::from_le_bytes([byte(b, 6), byte(b, 7)]);
            *log += &format!("rx cmd={cmd:#x} group={grp:#x} seq={s:#x} len={len}\n");
            if want(cmd, grp, s) {
                return Some((8..len.min(4096)).map(|k| byte(b, k)).collect());
            }
        }
        crate::arch::pause();
    }
    let _ = h;
    None
}

/// Unterbrechungsursachen: alter Weg (CSR_INT) und MSI-X-Hardwareursachen zusammen.
fn ints(h: &Hw) -> u32 {
    h.r(CSR_INT) | h.r(CSR_MSIX_HW_CAUSE)
}

/// Peripherie-Register lesen (UMAC-Bereich bei BZ ab 0x300000), bei gehaltenem MAC-Zugang.
fn read_umac_prph(h: &Hw, addr: u32) -> u32 {
    h.w(0x448, ((addr + 0x30_0000) & 0x00ff_ffff) | (3 << 24));
    h.r(0x450)
}

/// Peripherie-Register schreiben (UMAC-Bereich bei BZ ab 0x300000), bei gehaltenem MAC-Zugang.
fn write_umac_prph(h: &Hw, addr: u32, v: u32) {
    h.w(0x444, ((addr + 0x30_0000) & 0x00ff_ffff) | (3 << 24));
    h.w(0x44c, v);
}

/// Die zur Karte passenden PNVM-Nutzlasten (SKU aus ALIVE, MAC-/RF-Typ) aus der `.pnvm`-Datei.
fn pnvm_chunks<'a>(p: &'a [u8], sku: [u32; 3], mac: u32, rf: u32) -> Vec<&'a [u8]> {
    let le = |o: usize| p.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let (mut o, mut mine, mut hw_ok, mut out) = (0usize, false, false, Vec::new());
    while let (Some(t), Some(l)) = (le(o), le(o + 4)) {
        let (d, l) = (o + 8, l as usize);
        match t {
            64 if mine => break,
            64 => mine = (0..3).all(|i| le(d + i * 4) == Some(sku[i])),
            58 if mine => hw_ok |= le(d).map(|x| (x & 0xffff, x >> 16)) == Some((mac, rf)),
            19 if mine && l > 4 && le(d) != Some(0xdddd_eeee) => {
                if let Some(x) = p.get(d + 4..d + l) {
                    out.push(x);
                }
            }
            _ => {}
        }
        o = d + ((l + 3) & !3);
    }
    if hw_ok { out } else { Vec::new() }
}

/// PNVM laden: Nutzlasten in DMA (zerteilt, wenn die Firmware das kann), Adresse in den Peripherie-
/// Bereich, Türklingel, auf PNVM_INIT_COMPLETE warten.
fn pnvm(h: &Hw, rx: &Rx, c: &mut Cmd, scratch: u64, file: &[u8], sku: [u32; 3], fragmented: bool, log: &mut String) -> Result<(), String> {
    let rev = h.r(CSR_HW_REV);
    let rf = super::gen_iwl::rf_id(h.bar);
    let chunks = pnvm_chunks(file, sku, (rev >> 4) & 0xfff, (rf >> 12) & 0xfff);
    if chunks.is_empty() {
        return Err(String::from("no PNVM section for this SKU/HW"));
    }
    let total: usize = chunks.iter().map(|x| x.len()).sum();
    let base = if fragmented {
        let desc = dma(64 * 8)?;
        for (i, ch) in chunks.iter().enumerate().take(64) {
            let a = dma(ch.len())?;
            put(a, 0, ch);
            put64(desc, i * 8, a);
        }
        desc
    } else {
        let a = dma(total)?;
        let mut off = 0;
        for ch in &chunks {
            put(a, off, ch);
            off += ch.len();
        }
        a
    };
    put64(scratch, 16, base);
    put32(scratch, 24, total as u32);
    *log += &format!("pnvm {} chunks {total} bytes fragmented={fragmented}\n", chunks.len());
    write_umac_prph(h, 0xa0_5c04, 1 << 20); // UREG_DOORBELL_TO_ISR6: PNVM
    rx_wait(h, rx, c, 2000, |cmd, grp, _| cmd == 0xfe && grp == 0xc, log).ok_or_else(|| format!("no PNVM_INIT_COMPLETE (int={:#x})", ints(h)))?;
    *log += "PNVM_INIT_COMPLETE\n";
    Ok(())
}

/// W2: der Befehlskanal wie der MLD-Weg (Firmware ab Kern 99): INIT_EXTENDED_CFG (PHY), PHY-Konfiguration,
/// INIT_COMPLETE, dann NVM_GET_INFO. NVM_ACCESS_COMPLETE (alter MVM-Weg) lässt diese Firmware abstürzen.
fn commands(h: &Hw, rx: &Rx, c: &mut Cmd, fw: &[u8], log: &mut String) -> Result<(), String> {
    let a = send(h, rx, c, 0x2, 0x03, &4u32.to_le_bytes(), log)?;
    *log += &format!("INIT_EXTENDED_CFG answered ({} bytes)\n", a.len());
    let (phy, flow, event) = super::iwl_fw::phy_defaults(fw);
    let mut p = Vec::with_capacity(28);
    for v in [phy, flow, event, 0, 0, 0, 0] {
        p.extend_from_slice(&v.to_le_bytes());
    }
    *log += &format!("PHY_CONFIGURATION phy_cfg={phy:#x} calib={flow:#x}/{event:#x}\n");
    send(h, rx, c, 0x0, 0x6a, &p, log)?;
    if rx_wait(h, rx, c, 5000, |cmd, grp, _| cmd == 0x4 && grp <= 1, log).is_none() {
        return Err(format!("no INIT_COMPLETE (int={:#x} stts={}){}", ints(h), get16(rx.stts, 0), fw_error(h, c)));
    }
    *log += "INIT_COMPLETE\n";
    // NVM_GET_INFO trägt ein leeres u32 (wie Linux); ohne Nutzlast stürzt die Firmware ab (UMAC 0x201002fd).
    let n = send(h, rx, c, 0xc, 0x02, &[0u8; 4], log)?;
    let le32 = |o: usize| n.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    *log += &format!(
        "NVM_GET_INFO flags={:#x} nvm_version={:#x} hw_addrs={} tx_chains={:#x} rx_chains={:#x}\n",
        le32(0),
        le32(4) & 0xffff,
        n.get(7).copied().unwrap_or(0),
        le32(12),
        le32(16)
    );
    *log += &format!("mac {}\n", mac(h));
    Ok(())
}

/// MAC-Adresse aus den CSR (BZ: ab 0x30; zuerst die vom Hersteller gesetzte, sonst die aus dem OTP).
fn mac(h: &Hw) -> String {
    let flip = |a: u32, b: u32| {
        let (x, y) = (a.to_le_bytes(), b.to_le_bytes());
        [x[3], x[2], x[1], x[0], y[1], y[0]]
    };
    let mut m = flip(h.r(0x38), h.r(0x3c));
    if m == [0; 6] || m[0] & 1 != 0 || m == [0xff; 6] {
        m = flip(h.r(0x30), h.r(0x34));
    }
    m.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":")
}

fn byte(base: u64, off: usize) -> u8 {
    // SAFETY: `base` is a 4-KiB receive buffer from `dma`; `off` < 4096.
    unsafe { core::ptr::read_volatile((base + off as u64) as *const u8) }
}

/// Stufe W1b für die Karte an `bar` mit der Firmware `fw`: Bericht für `/proc/ultar/wlan`.
pub fn start(bar: u64, fw: &[u8], pnvm_file: Option<&[u8]>) -> String {
    let h = Hw { bar };
    let mut log = String::new();
    let r = power_up(&h, &mut log).and_then(|_| rx_alloc()).and_then(|rx| {
        let (q, scratch) = context(&h, fw, &rx, &mut log)?;
        let (read, sku, errs) = wait_alive(&h, &rx, &mut log)?;
        let mut c = Cmd { q, write: 0, read, errs };
        // BZ: das in der Firmware eingebettete PNVM hat Vorrang (passt zur Firmware-Version).
        let embedded = super::iwl_fw::embedded_pnvm(fw);
        if let Some(p) = embedded.or(pnvm_file) {
            log += if embedded.is_some() { "pnvm embedded\n" } else { "pnvm file\n" };
            pnvm(&h, &rx, &mut c, scratch, p, sku, super::iwl_fw::has_capa(fw, 32), &mut log)?;
        }
        commands(&h, &rx, &mut c, fw, &mut log)
    });
    if let Err(e) = r {
        log += &format!("error {e}\n");
    }
    log
}
