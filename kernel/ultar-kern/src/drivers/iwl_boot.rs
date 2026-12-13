//! Intel-WLAN Stufe W1b/W2: Firmware über die Kontext-Information (v2, Familien AX210/BZ) in die
//! Karte laden, auf ALIVE warten, PNVM laden und den Befehlskanal bis INIT_COMPLETE und NVM
//! führen. Unterlage: der offene Linux-Treiber `iwlwifi` als Beschreibung (Strukturen
//! `iwl_context_info_v2`, `iwl_prph_scratch`, Ablauf `iwl_trans_pcie_gen2_start_fw`); eigener Code.
//! Ohne Unterbrechungen: der Kern fragt `CSR_INT` und den RX-Status ab. Nur auf Wunsch
//! (`/data/ultar/entwickler/wlan-start`), weil die Karte danach bis zum Neustart „läuft“.

use super::iwl_trans::{dma, get16, put, put16, put32, put64, Hw, Rx, Trans, CMD_SLOTS, RX_SLOTS};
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
const CSR_MSIX_HW_CAUSE: u64 = super::iwl_trans::CSR_MSIX_HW_CAUSE;
const UREG_CHICK: u32 = 0xa0_5c00;
const UREG_CHICK_MSIX_ENABLE: u32 = 0x0200_0000;
const MONITOR_BYTES: usize = 1 << 20;
const MTR_MODE: u32 = 1 << 17;
const MTR_FORMAT_256B: u32 = 0xc_0000;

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
    super::iwl_fw::parse(fw)?
        .1
        .into_iter()
        .find(|t| t.typ == 52)
        .map(|t| t.data)
}

/// Karte bereit machen und einschalten (prepare_card_hw + apm_init der Familie BZ).
fn power_up(h: &Hw, log: &mut String) -> Result<(), String> {
    h.set(CSR_HW_IF_CONFIG, IF_PCI_OWN_SET);
    if !h.poll(CSR_HW_IF_CONFIG, IF_PCI_OWN_SET, 50) {
        return Err(format!(
            "not ready (hw_if_config {:#x})",
            h.r(CSR_HW_IF_CONFIG)
        ));
    }
    // Wie Linux beim Erkennen: die MAC übernimmt die AUX-Schnittstelle (Funkteil), dann
    // Neustart der ganzen Karte (BZ: GP_CNTRL Bit 31) und Besitz erneut holen.
    h.set(CSR_GP_CNTRL, GP_BZ_MAC_ACCESS_REQ);
    if h.poll(CSR_GP_CNTRL, GP_MAC_STATUS, 25) {
        let w = h.read_umac_prph(WFPM_CTRL_REG);
        h.write_umac_prph(WFPM_CTRL_REG, w | WFPM_AUX_IF_MAC_OWNER);
    }
    h.w(CSR_GP_CNTRL, h.r(CSR_GP_CNTRL) & !GP_BZ_MAC_ACCESS_REQ);
    h.set(CSR_GP_CNTRL, GP_SW_RESET);
    crate::arch::sleep_us(15_000);
    h.set(CSR_HW_IF_CONFIG, IF_PCI_OWN_SET);
    if !h.poll(CSR_HW_IF_CONFIG, IF_PCI_OWN_SET, 50) {
        return Err(format!(
            "not ready after reset (hw_if_config {:#x})",
            h.r(CSR_HW_IF_CONFIG)
        ));
    }
    h.set(CSR_MBOX_SET, 1 << 5); // OS_ALIVE
    h.w(CSR_INT, 0xffff_ffff);
    h.w(CSR_MSIX_HW_CAUSE, 0xffff_ffff); // alte Ursachen (auch ein Firmware-Fehler vor dem Wiederanlauf)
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
    let wfpm = h.read_umac_prph(WFPM_CTRL_REG);
    h.set(CSR_GIO_REG, GIO_L0S_DISABLED);
    h.w(CSR_INT_COALESCING, 0x40);
    // Wie Linux: MSI-X-Betrieb der Karte (Ursachen in 0x2800/0x2808; der Kern fragt weiter nur ab).
    h.write_umac_prph(UREG_CHICK, UREG_CHICK_MSIX_ENABLE);
    *log += &format!(
        "powered gp_cntrl={:#x} wfpm={wfpm:#x}->{:#x}\n",
        h.r(CSR_GP_CNTRL),
        h.read_umac_prph(WFPM_CTRL_REG)
    );
    Ok(())
}

/// Firmware-Abschnitte in DMA-Speicher und ihre Adressen in die DRAM-Karte (ab `map`).
fn load_sections(
    h: &Hw,
    fw: &[u8],
    scratch: u64,
    map: usize,
    log: &mut String,
) -> Result<(), String> {
    let s = sections(fw)?;
    *log += &format!(
        "sections lmac={} umac={} paging={}\n",
        s[0].len(),
        s[1].len(),
        s[2].len()
    );
    // DRAM-Karte: umac_img[64], lmac_img[64], virtual_img[64]
    for (part, slot) in [(1usize, 0usize), (0, 64), (2, 128)] {
        if s[part].len() > 64 {
            return Err(String::from("too many sections"));
        }
        for (i, d) in s[part].iter().enumerate() {
            let a = dma(h, d.len())?;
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
    let scratch = dma(h, PS_SIZE)?;
    put16(scratch, 0, h.r(CSR_HW_REV) as u16); // version.mac_id
    put16(scratch, 4, (PS_SIZE / 4) as u16); // version.size (DW)
                                             // Wie Linux ohne eigene Debug-Vorgabe: ein DRAM-Puffer für den Firmware-Monitor (hwm_cfg ab 32).
    let mon = dma(h, MONITOR_BYTES)?;
    put64(scratch, 32, mon);
    put32(scratch, 40, MONITOR_BYTES as u32);
    put32(
        scratch,
        8,
        RB_SIZE_4K | MTR_MODE | MTR_FORMAT_256B | EDBG_DEST_DRAM | EARLY_DEBUG_EN,
    );
    put64(scratch, 48, rx.bd); // rbd_cfg.free_rbd_addr
    load_sections(h, fw, scratch, PS_MAP, log)?;
    let info = dma(h, 4096)?; // prph_info; zweite Hälfte: Schein-Zeiger für TR/CR
    let cmdq = dma(h, CMD_SLOTS * 256)?;
    let ctxt = dma(h, 104)?;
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
    let iml_dma = dma(h, iml.len())?;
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

/// Wartet auf ALIVE, gibt die Empfangspuffer frei und liest die ALIVE-Meldung: SKU, Fehlertabellen.
fn wait_alive(t: &mut Trans, log: &mut String) -> Result<[u32; 3], String> {
    let t0 = crate::arch::uptime_ms();
    let end = t0 + 2000;
    while t.h.ints() & INT_ALIVE == 0 && crate::arch::uptime_ms() < end {
        crate::arch::pause();
    }
    if t.h.ints() & INT_ALIVE == 0 {
        return Err(format!(
            "no ALIVE: int={:#x} gp_cntrl={:#x} iml_resp={:#x} scratch={:#x}",
            t.h.ints(),
            t.h.r(CSR_GP_CNTRL),
            t.h.r(CSR_IML_RESP_ADDR),
            t.h.r(CSR_FUNC_SCRATCH)
        ));
    }
    *log += &format!(
        "ALIVE interrupt after {} ms\n",
        crate::arch::uptime_ms() - t0
    );
    t.h.w(CSR_INT, INT_ALIVE);
    t.h.w(CSR_MSIX_HW_CAUSE, INT_ALIVE);
    t.rx.restock(&t.h);
    let p = t.wait(1000, |p| p.cmd == 0x1).ok_or_else(|| {
        format!(
            "no ALIVE packet (int={:#x} stts={})",
            t.h.ints(),
            get16(t.rx.stts, 0)
        )
    })?;
    let w = |o: usize| {
        p.get(o..o + 4)
            .map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
    };
    let status = (w(0) & 0xffff) as u16;
    *log += &format!(
        "alive status={status:#06x}{}\n",
        if status == 0xcafe { " (ok)" } else { "" }
    );
    // UCODE_ALIVE_NTFY v8: Status, Flags, 2×LMAC (48 B), UMAC (16 B), dann die SKU (3×u32)
    let sku = [0, 1, 2].map(|i| w(116 + i * 4));
    *log += &format!("sku {:#x} {:#x} {:#x}\n", sku[0], sku[1], sku[2]);
    // Fehlertabellen im Gerätespeicher: LMAC0 error_event_table_ptr, UMAC error_info_addr
    t.cmd.errs = [w(20), w(108)];
    Ok(sku)
}

/// Die zur Karte passenden PNVM-Nutzlasten (SKU aus ALIVE, MAC-/RF-Typ) aus der `.pnvm`-Datei.
fn pnvm_chunks<'a>(p: &'a [u8], sku: [u32; 3], mac: u32, rf: u32) -> Vec<&'a [u8]> {
    let le = |o: usize| {
        p.get(o..o + 4)
            .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
    };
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
    if hw_ok {
        out
    } else {
        Vec::new()
    }
}

/// PNVM laden: Nutzlasten in DMA (zerteilt, wenn die Firmware das kann), Adresse in den Peripherie-
/// Bereich, Türklingel, auf PNVM_INIT_COMPLETE warten.
fn pnvm(
    t: &mut Trans,
    scratch: u64,
    file: &[u8],
    sku: [u32; 3],
    fragmented: bool,
    log: &mut String,
) -> Result<(), String> {
    let rev = t.h.r(CSR_HW_REV);
    let rf = super::gen_iwl::rf_id(t.h.bar);
    let chunks = pnvm_chunks(file, sku, (rev >> 4) & 0xfff, (rf >> 12) & 0xfff);
    if chunks.is_empty() {
        return Err(String::from("no PNVM section for this SKU/HW"));
    }
    let total: usize = chunks.iter().map(|x| x.len()).sum();
    let base = if fragmented {
        let desc = dma(&t.h, 64 * 8)?;
        for (i, ch) in chunks.iter().enumerate().take(64) {
            let a = dma(&t.h, ch.len())?;
            put(a, 0, ch);
            put64(desc, i * 8, a);
        }
        desc
    } else {
        let a = dma(&t.h, total)?;
        let mut off = 0;
        for ch in &chunks {
            put(a, off, ch);
            off += ch.len();
        }
        a
    };
    put64(scratch, 16, base);
    put32(scratch, 24, total as u32);
    *log += &format!(
        "pnvm {} chunks {total} bytes fragmented={fragmented}\n",
        chunks.len()
    );
    t.h.write_umac_prph(0xa0_5c04, 1 << 20); // UREG_DOORBELL_TO_ISR6: PNVM
    t.wait(2000, |p| p.cmd == 0xfe && p.group == 0xc)
        .ok_or_else(|| format!("no PNVM_INIT_COMPLETE (int={:#x})", t.h.ints()))?;
    *log += "PNVM_INIT_COMPLETE\n";
    Ok(())
}

/// W2: der Befehlskanal wie der MLD-Weg (Firmware ab Kern 99): INIT_EXTENDED_CFG (PHY), PHY-Konfiguration,
/// INIT_COMPLETE, dann NVM_GET_INFO. NVM_ACCESS_COMPLETE (alter MVM-Weg) lässt diese Firmware abstürzen.
fn commands(t: &mut Trans, fw: &[u8], log: &mut String) -> Result<(), String> {
    let a = t.send((0x2, 0x03), &4u32.to_le_bytes())?;
    *log += &format!("INIT_EXTENDED_CFG answered ({} bytes)\n", a.len());
    let (phy, flow, event) = super::iwl_fw::phy_defaults(fw);
    let mut p = Vec::with_capacity(28);
    for v in [phy, flow, event, 0, 0, 0, 0] {
        p.extend_from_slice(&v.to_le_bytes());
    }
    *log += &format!("PHY_CONFIGURATION phy_cfg={phy:#x} calib={flow:#x}/{event:#x}\n");
    t.send((0x1, 0x6a), &p)?;
    if t.wait(5000, |p| p.cmd == 0x4 && p.group <= 1).is_none() {
        return Err(format!(
            "no INIT_COMPLETE (int={:#x} stts={}){}",
            t.h.ints(),
            get16(t.rx.stts, 0),
            t.fw_error()
        ));
    }
    *log += "INIT_COMPLETE\n";
    // NVM_GET_INFO trägt ein leeres u32 (wie Linux); ohne Nutzlast stürzt die Firmware ab (UMAC 0x201002fd).
    let n = t.send((0xc, 0x02), &[0u8; 4])?;
    let le32 = |o: usize| {
        n.get(o..o + 4)
            .map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
    };
    *log += &format!(
        "NVM_GET_INFO flags={:#x} nvm_version={:#x} hw_addrs={} tx_chains={:#x} rx_chains={:#x}\n",
        le32(0),
        le32(4) & 0xffff,
        n.get(7).copied().unwrap_or(0),
        le32(12),
        le32(16)
    );
    *log += &format!("mac {}\n", fmt_mac(&mac(&t.h)));
    Ok(())
}

/// MAC-Adresse aus den CSR (BZ: ab 0x30; zuerst die vom Hersteller gesetzte, sonst die aus dem OTP).
pub(super) fn mac(h: &Hw) -> [u8; 6] {
    let flip = |a: u32, b: u32| {
        let (x, y) = (a.to_le_bytes(), b.to_le_bytes());
        [x[3], x[2], x[1], x[0], y[1], y[0]]
    };
    let m = flip(h.r(0x38), h.r(0x3c));
    if m == [0; 6] || m[0] & 1 != 0 || m == [0xff; 6] {
        return flip(h.r(0x30), h.r(0x34));
    }
    m
}

pub(super) fn fmt_mac(m: &[u8; 6]) -> String {
    m.iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Stufe W1b/W2 für die Karte an `bar` mit der Firmware `fw`: Bericht für `/proc/ultar/wlan` und –
/// wenn alles lief – die Karte im Betrieb.
pub fn start(
    bar: u64,
    dma: crate::iommu::DmaDev,
    fw: &[u8],
    pnvm_file: Option<&[u8]>,
) -> (String, Option<Trans>) {
    let h = Hw { bar, dma };
    let mut log = String::new();
    let r = power_up(&h, &mut log)
        .and_then(|_| Rx::alloc(&h))
        .and_then(|rx| {
            let (q, scratch) = context(&h, fw, &rx, &mut log)?;
            let mut t = Trans::new(Hw { bar, dma }, rx, q)?;
            let sku = wait_alive(&mut t, &mut log)?;
            // BZ: das in der Firmware eingebettete PNVM hat Vorrang (passt zur Firmware-Version).
            let embedded = super::iwl_fw::embedded_pnvm(fw);
            if let Some(p) = embedded.or(pnvm_file) {
                log += if embedded.is_some() {
                    "pnvm embedded\n"
                } else {
                    "pnvm file\n"
                };
                pnvm(
                    &mut t,
                    scratch,
                    p,
                    sku,
                    super::iwl_fw::has_capa(fw, 32),
                    &mut log,
                )?;
            }
            commands(&mut t, fw, &mut log)?;
            // die Fassung des Energiebefehls, den die Verbindung nach der Assoziation sendet
            let power = super::iwl_fw::cmd_version(fw, ultar_iwl::power::MAC_POWER_OPCODE);
            super::iwl_fw::MAC_POWER_VERSION
                .store(power.unwrap_or(0), core::sync::atomic::Ordering::Relaxed);
            log += &format!(
                "MAC_PM_POWER_TABLE version {}\n",
                power.map_or(alloc::string::String::from("unnamed"), |v| format!("{v}"))
            );
            Ok(t)
        });
    match r {
        Ok(t) => (log, Some(t)),
        Err(e) => {
            log += &format!("error {e}\n");
            (log, None)
        }
    }
}
