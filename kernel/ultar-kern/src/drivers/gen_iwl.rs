//! Ultar-Kern – Treiber „gen-iwl“ (Treiber-Werkstatt), Stufe W1a: Intel-WLAN erkennen.
//! Geräte: Intel Wi-Fi 6E/7 (AX210 8086:2725, BE200 8086:272b, BE201/BE202 u. a.).
//! Unterlage: keine offene Norm – die Firmware-Schnittstelle ist nur aus dem offenen Linux-Treiber
//! `iwlwifi` als Beschreibung bekannt; hier eigener Code, die Hersteller-Firmware wird nur geladen.
//!
//! Beim Start des Kerns erkennt der Treiber die Karte nur (Kennungen, `/proc/ultar/wlan`): ihre Firmware liegt auf einem
//! Dateisystem, das später eingehängt wird; [`after_mount`] startet sie dann. Eine Karte, die danach dazukommt oder neu
//! gebunden wird, startet gleich. Abmelden zur Laufzeit ([`Drv::remove`], OFFEN-PLAN 3.20): `wlan0` geht, eine
//! Verbindung endet als getrennt, die Karte wird stillgelegt (`ultar_iwl_pcie::halt`), ihr Speicher geht zurück.

use crate::driver::{Driver, Result};
use crate::pci::PciDev;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;

pub struct Drv;
pub static DRV: Drv = Drv;

// Intel-WLAN der Familien 22000/AX210/BZ, die dieser Treiber kennt: Kennung, Name, Firmware-Vorsilbe.
use ultar_iwl_pcie::cards::{AUTO_START, KNOWN};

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
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    fn remove(&self, d: &PciDev) -> Result<()> {
        let _run = RUN.lock();
        FOUND.lock().retain(|f| f.pci != d.id());
        let bar = d.bars[0].filter(|b| !b.io).ok_or("BAR0 fehlt")?.addr;
        if LIVE.lock().take_if(|l| l.0 == bar).is_none() {
            return Ok(()); // only recognised, never started
        }
        ultar_iwl_pcie::lauf::retire();
        if !ultar_iwl_pcie::halt::halt(&ultar_iwl_pcie::trans::Hw::new()) {
            return Err("the card did not confirm that it stopped".into());
        }
        ultar_iwl_pcie::platform().dma_reset();
        Ok(())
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
        let _run = RUN.lock();
        let mut found = FOUND.lock();
        found.retain(|x| x.pci != f.pci);
        found.push(f);
        if !MOUNTED.load(Ordering::Relaxed) {
            // the firmware lies on a file system mounted later: `after_mount` starts the card
            return Err(alloc::format!("{}WLAN recognised, starts with its firmware after mounting (/proc/ultar/wlan)", crate::driver::DEFERRED));
        }
        let i = found.len() - 1;
        if start(&mut found[i]).is_some() { Ok(()) } else { Err("not started: /proc/ultar/wlan names the reason".into()) }
    }
}

/// Die Übersicht [`text`]; lesen darf sie nur root (`perm.rs`).
pub const PATH: &str = "/proc/ultar/wlan";

/// `/proc/ultar/wlan`: erkannte Geräte, ihre Kennungen und die Auswertung der Firmware-Datei.
pub fn text() -> String {
    let found = FOUND.lock().clone();
    if found.is_empty() {
        // the card may be driven by its process (`ultar-wlantreiber`): the kernel did not probe it
        let t = crate::drivers::wlan::text();
        return if t.is_empty() { String::from("none\n") } else { t };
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
        t += &format!("pnvm {}\n", if pnvm.is_empty() { String::from("none") } else { pnvm.join(" ") });
    }
    t += &crate::drivers::wlan::text();
    t
}

/// Karte, Firmware und PNVM der laufenden Karte – für den Wiederanlauf nach einem Firmware-Absturz.
type Live = (u64, crate::iommu::DmaDev, alloc::sync::Arc<Vec<u8>>, Option<alloc::sync::Arc<Vec<u8>>>);
static LIVE: Mutex<Option<Live>> = Mutex::new(None);

/// 40-MHz-Kanäle auch im 2,4-GHz-Band nutzen (Entwickler-Datei `/data/ultar/entwickler/wlan-40mhz`;
/// dort ungeprüft – im 5-GHz-Band gelten sie ohne die Datei).
pub static WIDE: AtomicBool = AtomicBool::new(false);

/// Die Dateisysteme sind eingehängt: eine Karte startet gleich, wenn sie gebunden wird.
static MOUNTED: AtomicBool = AtomicBool::new(false);
/// Einer startet die Karte oder nimmt sie weg, nie zwei zugleich (Wiederanlauf aus der Netzabfrage).
static RUN: Mutex<()> = Mutex::new(());

/// Nach dem Einhängen der Dateisysteme: Firmware laden, Grundeinstellungen, `wlan0`.
pub fn after_mount() {
    MOUNTED.store(true, Ordering::Relaxed);
    let _run = RUN.lock();
    let mut found = FOUND.lock();
    let running: Vec<(String, usize)> = found.iter_mut().filter_map(|f| start(f).map(|n| (f.pci.clone(), n))).collect();
    drop(found);
    // The probe only recognised the card; now that it runs, the device table says so, with its network interface:
    // `/sys/bus/pci/devices/<d>/driver` -> gen-iwl.
    for b in crate::driver::DEVICES.lock().iter_mut() {
        if let Some((_, net)) = running.iter().find(|r| r.0 == b.dev.id()) {
            b.driver = Some("gen-iwl");
            (b.error, b.tried) = (None, None);
            b.slots.net = alloc::vec![*net];
        }
    }
}

/// Startet die Karte `f`; der Platz ihrer Netzschnittstelle, wenn sie läuft. Geprüfte Karten starten von selbst (außer
/// mit `/data/ultar/entwickler/wlan-aus`), andere nur mit `/data/ultar/entwickler/wlan-start`.
fn start(f: &mut Found) -> Option<usize> {
    // the two switches that do more than the tested path count only with developer access on
    let developer = crate::fs::developer();
    let forced = developer && crate::fs::stat("/data/ultar/entwickler/wlan-start").is_some();
    WIDE.store(developer && crate::fs::stat("/data/ultar/entwickler/wlan-40mhz").is_some(), Ordering::Relaxed);
    if crate::fs::stat("/data/ultar/entwickler/wlan-aus").is_some() || !(forced || AUTO_START.contains(&f.name)) {
        return None;
    }
    let (path, data) = firmware(f.prefix)?;
    if crate::drivers::iwl_dev::present() {
        f.boot = Some(String::from("not started: another card runs\n"));
        return None;
    }
    crate::kprintln!("[wlan] {}: start with {path}", f.pci);
    let pnvm = list_firmware(f.prefix, ".pnvm").first().and_then(|n| crate::fs::read_all(&format!("/lib/firmware/{n}")));
    let r = bring_up(f.bar, f.dma, &data, pnvm.as_deref().map(|p| p.as_slice()));
    let mac = crate::drivers::iwl_dev::mac();
    f.boot = Some(r + if mac.is_some() { "wlan0 ready\n" } else { "" });
    let net = crate::drivers::iwl_net::WlanNet::new(mac?);
    let mut nets = crate::driver::NET.lock();
    nets.push(alloc::boxed::Box::new(net));
    crate::kprintln!("[wlan] {}: wlan0 bereit", f.pci);
    *LIVE.lock() = Some((f.bar, f.dma, data, pnvm));
    Some(nets.len() - 1)
}

/// Firmware starten und die Grundeinstellungen setzen.
fn bring_up(bar: u64, dma: crate::iommu::DmaDev, fw: &[u8], pnvm: Option<&[u8]>) -> String {
    super::iwl_os::install(bar, dma);
    let (mut r, live) = crate::drivers::iwl_boot::start(fw, pnvm);
    for l in r.lines() {
        crate::kprintln!("[wlan] {l}");
    }
    if let Some(t) = live {
        let up = crate::drivers::iwl_dev::install(t).and_then(|_| ultar_iwl_pcie::wish::wish(super::wlan::wished()));
        if let Err(e) = up {
            crate::kprintln!("[wlan] Grundeinstellungen fehlgeschlagen: {e}");
            r += &format!("configure error {e}\n");
            // nothing of a half-configured card keeps running, and its memory comes back
            if ultar_iwl_pcie::halt::halt(&ultar_iwl_pcie::trans::Hw::new()) {
                ultar_iwl_pcie::platform().dma_reset();
            }
        }
    }
    r
}

/// Wiederanlauf der Karte im Betrieb nach einem Firmware-Absturz (aus der Netzabfrage).
pub fn restart() {
    let Some(_run) = RUN.try_lock() else { return };
    let Some((bar, dma, fw, pnvm)) = LIVE.lock().clone() else { return };
    crate::kprintln!("[wlan] Firmware-Wiederanlauf");
    bring_up(bar, dma, &fw, pnvm.as_deref().map(|p| p.as_slice()));
}

/// Namen unter `/lib/firmware`, die mit `prefix` beginnen und auf `suffix` enden.
fn list_firmware(prefix: &str, suffix: &str) -> Vec<String> {
    let Some(crate::fs::Node::Dir(v)) = crate::fs::open("/lib/firmware") else {
        return Vec::new();
    };
    let mut n: Vec<String> = v.into_iter().map(|e| e.name).filter(|n| n.starts_with(prefix) && n.ends_with(suffix)).collect();
    n.sort();
    n
}

/// Die neueste passende `.ucode` (`ultar_iwl_pcie::cards::newest`) und ihr Inhalt.
fn firmware(prefix: &str) -> Option<(String, alloc::sync::Arc<Vec<u8>>)> {
    let names = list_firmware(prefix, ".ucode");
    let best = ultar_iwl_pcie::cards::newest(names.iter().map(String::as_str), prefix)?;
    let path = format!("/lib/firmware/{best}");
    crate::fs::read_all(&path).map(|d| (path, d))
}
