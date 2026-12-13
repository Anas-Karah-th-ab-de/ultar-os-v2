//! Ultar-Kern – Treiber „gen-iwl“ (Treiber-Werkstatt), Stufe W1a: Intel-WLAN erkennen.
//! Geräte: Intel Wi-Fi 6E/7 (AX210 8086:2725, BE200 8086:272b, BE201/BE202 u. a.).
//! Unterlage: keine offene Norm – die Firmware-Schnittstelle ist nur aus dem offenen Linux-Treiber
//! `iwlwifi` als Beschreibung bekannt; hier eigener Code, die Hersteller-Firmware wird nur geladen.
//!
//! Stufe W1a (dieser Stand): Gerät einschalten (Speicher-Dekodierung), Kennungen lesen (CSR_HW_REV,
//! CSR_HW_RF_ID), die passende Firmware unter `/lib/firmware` finden und ihr TLV-Format auswerten
//! (Fassung, Abschnitte, IML, Fähigkeiten) – `/proc/ultar/wlan`. Es wird nichts in das Gerät geschrieben
//! außer dem PCI-Befehlsregister; kein DMA. Der Treiber bindet nicht (Fehlertext nennt die Stufe), damit
//! das Gerät ehrlich als „ohne Treiber“ geführt bleibt, bis W1b (Firmware laden, ALIVE) läuft.

use crate::driver::{Driver, Result};
use crate::pci::PciDev;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

pub struct Drv;
pub static DRV: Drv = Drv;

/// Intel-WLAN der Familien 22000/AX210/BZ, die dieser Treiber kennt: Kennung, Name, Firmware-Vorsilbe.
const KNOWN: &[(u16, &str, &str)] = &[
    (0x272b, "Wi-Fi 7 BE200", "iwlwifi-gl-"),
    (0x2725, "Wi-Fi 6E AX210", "iwlwifi-ty-a0-gf-a0-"),
    (0x2723, "Wi-Fi 6 AX200", "iwlwifi-cc-a0-"),
    (0x7af0, "Wi-Fi 6E AX211 (CNVi)", "iwlwifi-so-a0-gf-a0-"),
    (0x51f0, "Wi-Fi 6E AX211 (CNVi)", "iwlwifi-so-a0-gf-a0-"),
    (0x7e40, "Wi-Fi 7 BE201 (CNVi)", "iwlwifi-ma-b0-fm-c0-"),
    (0xa840, "Wi-Fi 7 BE201 (CNVi)", "iwlwifi-bz-b0-fm-c0-"),
];

// CSR-Register (Offsets ab BAR0)
const CSR_HW_IF_CONFIG: u64 = 0x000;
const CSR_GP_CNTRL: u64 = 0x024;
const CSR_HW_REV: u64 = 0x028;
const CSR_HW_RF_ID: u64 = 0x09c;

/// Was die Erkennung gefunden hat.
#[derive(Clone)]
struct Found {
    pci: String,
    name: &'static str,
    prefix: &'static str,
    hw_rev: u32,
    rf_id: u32,
    gp_cntrl: u32,
    if_config: u32,
    bar: u64,
    /// The card as the IOMMU knows it: its DMA buffers go into its domain.
    dma: crate::iommu::DmaDev,
    boot: Option<String>,
}

static FOUND: Mutex<Vec<Found>> = Mutex::new(Vec::new());

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "gen-iwl"
    }
    fn origin(&self) -> &'static str {
        "werkstatt"
    }
    fn matches(&self, d: &PciDev) -> bool {
        d.vendor == 0x8086 && d.class == 0x02 && KNOWN.iter().any(|k| k.0 == d.device)
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        let bar = d.bars[0].filter(|b| !b.io).ok_or("BAR0 fehlt")?;
        let (_, name, prefix) = *KNOWN.iter().find(|k| k.0 == d.device).ok_or("unbekannt")?;
        d.enable();
        let r = |o: u64| {
            // SAFETY: BAR0 is identity-mapped uncached by the PCI scan; the CSR window starts at 0 and
            // every offset read here (< 0x100) lies in it. Reads have no side effects on these registers.
            unsafe { core::ptr::read_volatile((bar.addr + o) as *const u32) }
        };
        let f = Found {
            pci: d.id(),
            name,
            prefix,
            hw_rev: r(CSR_HW_REV),
            rf_id: r(CSR_HW_RF_ID),
            gp_cntrl: r(CSR_GP_CNTRL),
            if_config: r(CSR_HW_IF_CONFIG),
            bar: bar.addr,
            dma: crate::iommu::DmaDev::of(d),
            boot: None,
        };
        crate::kprintln!(
            "[wlan] {} {name}: HW_REV {:#010x} RF_ID {:#010x} GP_CNTRL {:#010x}",
            d.id(),
            f.hw_rev,
            f.rf_id,
            f.gp_cntrl
        );
        FOUND.lock().push(f);
        // the firmware lies on a file system mounted later: `after_mount` starts the card
        Err(alloc::format!(
            "{}WLAN recognised, starts with its firmware after mounting (/proc/ultar/wlan)",
            crate::driver::DEFERRED
        ))
    }
}

/// `/proc/ultar/wlan`: erkannte Geräte, ihre Kennungen und die Auswertung der Firmware-Datei.
pub fn text() -> String {
    let found = FOUND.lock().clone();
    if found.is_empty() {
        return String::from("none\n");
    }
    let mut t = String::new();
    for f in &found {
        t += &format!(
            "device {} {}\nhw_rev {:#010x} type={:#05x} step={}\nrf_id {:#010x} type={:#05x}\ngp_cntrl {:#010x}\nif_config {:#010x}\n",
            f.pci,
            f.name,
            f.hw_rev,
            (f.hw_rev >> 4) & 0xfff,
            f.hw_rev & 0xf,
            f.rf_id,
            (f.rf_id >> 12) & 0xfff,
            f.gp_cntrl,
            f.if_config
        );
        match firmware(f.prefix) {
            None => t += &format!("firmware none {}*.ucode\n", f.prefix),
            Some((path, data)) => {
                t += &format!("firmware {path} bytes={}\n", data.len());
                t += &crate::drivers::iwl_fw::describe(&data);
            }
        }
        if let Some(b) = &f.boot {
            t += b;
        }
        let pnvm = list_firmware(f.prefix, ".pnvm");
        t += &format!(
            "pnvm {}\n",
            if pnvm.is_empty() {
                String::from("none")
            } else {
                pnvm.join(" ")
            }
        );
    }
    t += &crate::drivers::iwl_dev::text();
    t
}

/// Karte, Firmware und PNVM der laufenden Karte – für den Wiederanlauf nach einem Firmware-Absturz.
type Live = (
    u64,
    crate::iommu::DmaDev,
    alloc::sync::Arc<Vec<u8>>,
    Option<alloc::sync::Arc<Vec<u8>>>,
);
static LIVE: Mutex<Option<Live>> = Mutex::new(None);

/// Karten, die ohne Entwickler-Datei starten (am Gerät geprüft).
const AUTO_START: &[&str] = &["Wi-Fi 7 BE200"];

/// 40-MHz-Kanäle auch im 2,4-GHz-Band nutzen (Entwickler-Datei `/data/ultar/entwickler/wlan-40mhz`;
/// dort ungeprüft – im 5-GHz-Band gelten sie ohne die Datei).
pub static WIDE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Nach dem Einhängen der Dateisysteme: Firmware laden, Grundeinstellungen, `wlan0`. Geprüfte Karten
/// starten von selbst (außer mit `/data/ultar/entwickler/wlan-aus`), andere nur mit
/// `/data/ultar/entwickler/wlan-start`.
pub fn after_mount() {
    // the two switches that do more than the tested path count only with developer access on
    let developer = crate::fs::developer();
    let forced = developer && crate::fs::stat("/data/ultar/entwickler/wlan-start").is_some();
    WIDE.store(
        developer && crate::fs::stat("/data/ultar/entwickler/wlan-40mhz").is_some(),
        core::sync::atomic::Ordering::Relaxed,
    );
    let off = crate::fs::stat("/data/ultar/entwickler/wlan-aus").is_some();
    let mut found = FOUND.lock();
    let mut running = Vec::new();
    for f in found.iter_mut() {
        if off || !(forced || AUTO_START.contains(&f.name)) {
            continue;
        }
        let Some((path, data)) = firmware(f.prefix) else {
            continue;
        };
        crate::kprintln!("[wlan] {}: start with {path}", f.pci);
        let pnvm = list_firmware(f.prefix, ".pnvm")
            .first()
            .and_then(|n| crate::fs::read_all(&format!("/lib/firmware/{n}")));
        let first = !crate::drivers::iwl_dev::present();
        let mut r = bring_up(
            f.bar,
            f.dma,
            &data,
            pnvm.as_deref().map(|p| p.as_slice()),
            first,
        );
        if first && crate::drivers::iwl_dev::present() {
            let mac = crate::drivers::iwl_dev::mac().unwrap_or_default();
            crate::driver::NET.lock().push(alloc::boxed::Box::new(
                crate::drivers::iwl_net::WlanNet::new(mac),
            ));
            crate::kprintln!("[wlan] {}: wlan0 bereit", f.pci);
            r += "wlan0 ready\n";
            *LIVE.lock() = Some((f.bar, f.dma, data, pnvm));
            running.push(f.pci.clone());
        }
        f.boot = Some(r);
    }
    drop(found);
    // The probe only recognises the card (the firmware is on a file system mounted later); now
    // that it runs, the device table says so: `/sys/bus/pci/devices/<d>/driver` -> gen-iwl.
    for b in crate::driver::DEVICES
        .lock()
        .iter_mut()
        .filter(|b| running.contains(&b.dev.id()))
    {
        b.driver = Some("gen-iwl");
        b.error = None;
        b.tried = None;
    }
}

/// Firmware starten und – für die Karte im Betrieb (`install`) – die Grundeinstellungen setzen.
fn bring_up(
    bar: u64,
    dma: crate::iommu::DmaDev,
    fw: &[u8],
    pnvm: Option<&[u8]>,
    install: bool,
) -> String {
    let (mut r, live) = crate::drivers::iwl_boot::start(bar, dma, fw, pnvm);
    for l in r.lines() {
        crate::kprintln!("[wlan] {l}");
    }
    if let Some(t) = live.filter(|_| install) {
        if let Err(e) = crate::drivers::iwl_dev::install(t) {
            crate::kprintln!("[wlan] Grundeinstellungen fehlgeschlagen: {e}");
            r += &format!("configure error {e}\n");
        }
    }
    r
}

/// Wiederanlauf der Karte im Betrieb nach einem Firmware-Absturz (aus der Netzabfrage).
pub fn restart() {
    let Some((bar, dma, fw, pnvm)) = LIVE.lock().clone() else {
        return;
    };
    crate::kprintln!("[wlan] Firmware-Wiederanlauf");
    bring_up(bar, dma, &fw, pnvm.as_deref().map(|p| p.as_slice()), true);
}

/// CSR_HW_RF_ID der Karte an `bar`.
pub fn rf_id(bar: u64) -> u32 {
    // SAFETY: BAR0 of a probed Intel WLAN card, identity-mapped uncached; 0x09c lies in its CSR window.
    unsafe { core::ptr::read_volatile((bar + CSR_HW_RF_ID) as *const u32) }
}

/// Namen unter `/lib/firmware`, die mit `prefix` beginnen und auf `suffix` enden.
fn list_firmware(prefix: &str, suffix: &str) -> Vec<String> {
    let Some(crate::fs::Node::Dir(v)) = crate::fs::open("/lib/firmware") else {
        return Vec::new();
    };
    let mut n: Vec<String> = v
        .into_iter()
        .map(|e| e.name)
        .filter(|n| n.starts_with(prefix) && n.ends_with(suffix))
        .collect();
    n.sort();
    n
}

/// Newest core release (`-cNNN.ucode`) the driver is built and checked against; a newer one is
/// not taken (`tools/vm/intel-firmware.sh` IWL_CORE_MAX, docs/integration/wlan.md).
const IWL_CORE_MAX: u32 = 107;

/// Die neueste passende `.ucode` (Kernversion `cNNN` bis [`IWL_CORE_MAX`] vor API-Nummer) und ihr Inhalt.
fn firmware(prefix: &str) -> Option<(String, alloc::sync::Arc<Vec<u8>>)> {
    let api = |n: &String| -> Option<u32> {
        let v = n
            .rsplit('-')
            .next()
            .unwrap_or("")
            .trim_end_matches(".ucode");
        match v.strip_prefix('c') {
            Some(core) => core
                .parse::<u32>()
                .ok()
                .filter(|c| *c <= IWL_CORE_MAX)
                .map(|c| c + 1000),
            None => v.parse().ok(),
        }
    };
    let best = list_firmware(prefix, ".ucode")
        .into_iter()
        .filter(|n| api(n).is_some())
        .max_by_key(|n| api(n))?;
    let path = format!("/lib/firmware/{best}");
    crate::fs::read_all(&path).map(|d| (path, d))
}
