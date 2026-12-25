//! Intel NPU driver of the Ultar kernel ("AI Boost", NPU 3720 of Meteor Lake / Arrow Lake, e.g.
//! 8086:7d1d in the Beelink GTi15 Ultra).
//!
//! Stages N0–N2: identification and power (N0), the NPU's MMU, firmware start and IPC (N1), jobs
//! through a job queue with a doorbell (N2). The logic lives in `drivers/kernel/intel-npu` (pure,
//! tested on the host); this module adds MMIO, kernel memory, the start guard and reports.
//! Plan and state: `docs/archiv/integration/intel-npu.md`.
//!
//! Default: on, guarded (`guard`). The probe only binds and reads; the NPU is powered and its
//! firmware started on first use ([`run::ensure_running`]) and powered down when idle.

pub mod guard;
pub mod hw;
pub mod irq;
pub mod run;
mod test;

use crate::driver::{Driver, Result};
use crate::kprintln;
use crate::pci::PciDev;
use alloc::format;
use alloc::string::String;
use spin::Mutex;
use ultar_intel_npu::bootparams::Silicon;
use ultar_intel_npu::{ident, state};

pub use guard::{firmware_phase, take_boot_option};
pub use test::selftest;

/// The driver.
pub struct Drv;
/// The driver instance for `drivers::ALL`.
pub static DRV: Drv = Drv;

/// The bound device (one NPU per machine).
pub(crate) static DEVICE: Mutex<Option<run::Npu>> = Mutex::new(None);

/// Set once an NPU is bound (asked without the device lock, e.g. by directory listings).
static BOUND: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Whether an NPU is bound and driven.
pub fn bound() -> bool {
    BOUND.load(core::sync::atomic::Ordering::Relaxed)
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "intel-npu"
    }

    fn matches(&self, d: &PciDev) -> bool {
        d.vendor == ident::VENDOR && ident::known(d.device)
    }

    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }

    /// Programs hold job contexts: their buffers are mapped into the NPU.
    fn in_use(&self, _d: &PciDev) -> bool {
        DEVICE.lock().as_ref().and_then(|n| n.dev.as_ref()).is_some_and(|d| d.contexts() > 0)
    }

    /// Teardown: interrupt sources off, the firmware stopped, the IP reset, the clock off; its memory goes back
    /// ([`run::stop`]), then its message. Programs that still have the node open get "no device".
    fn remove(&self, d: &PciDev) -> Result<()> {
        let taken = DEVICE.lock().take();
        BOUND.store(false, core::sync::atomic::Ordering::Relaxed);
        let done = taken.map_or(Ok(()), |mut npu| run::stop(&mut npu));
        irq::release(d);
        done
    }

    fn probe(&self, d: &PciDev) -> Result<()> {
        let model = ident::lookup(d.device).map_err(|e| format!("{e}"))?;
        let mut mmio = hw::Mmio::of(d)?;
        if let Err(why) = guard::allowed(d.device) {
            // not driven: no PCI command write, no register write
            let seen = if d.r32(0x04) & 0x2 == 0 {
                String::from("memory decoding off")
            } else {
                state::read(&mut mmio).map_or_else(|e| format!("{e}"), |f| format!("{f}"))
            };
            return Err(format!(
                "{}: not driven, read only ({seen}); {} - \\ultar\\intel-npu: auto|on|off",
                model.name,
                why.text()
            ));
        }
        if DEVICE.lock().is_some() {
            return Err(String::from("an Intel NPU is bound already"));
        }
        d.enable();
        // every buffer of the NPU is DMA memory of this device (its IOMMU domain)
        hw::bind(d);
        let facts = state::read(&mut mmio).map_err(|e| format!("{e}"))?;
        let int = match irq::setup(d, &mmio) {
            Ok(v) => format!("MSI vector {v:#x}"),
            Err(e) => format!("no interrupt ({e}), completions are polled"),
        };
        kprintln!("[intel-npu] {}: {facts} ({}); {int}", model.name, guard::text());
        let silicon = Silicon {
            bus: d.bus as u32,
            revision: d.r32(0x08) & 0xff,
            device_id: d.device,
            // the disabled tiles, not the raw register: boot parameter `feature_exclusion` and
            // DRM_IVPU_PARAM_TILE_CONFIG (as Linux' `hw->tile_fuse`)
            tile_fuse: model.disabled_tiles(facts.tile_fuse),
            sku: model.sku,
            ratios: facts.ratios,
            telemetry: run::telemetry(&mut mmio),
        };
        *DEVICE.lock() = Some(run::Npu::new(mmio, model, facts.ratios, silicon));
        BOUND.store(true, core::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
}

/// One line for reports.
pub fn text() -> Option<String> {
    let mut g = DEVICE.lock();
    let npu = g.as_mut()?;
    let running = match &npu.dev {
        Some(d) if !d.powered() => format!("powered down, {} job context(s) kept", d.contexts()),
        Some(d) => format!("firmware running ({})", d.firmware_version().split('*').next().unwrap_or("")),
        None => String::from("powered down until used"),
    };
    let facts = state::read(&mut npu.mmio).map_or_else(|e| format!("{e}"), |f| format!("{f}"));
    let err = npu.last_error.as_deref().map(|e| format!("; last start failed: {e}")).unwrap_or_default();
    let peak = match run::peak_mhz() {
        0 => String::new(),
        p => format!("; highest clock {p} MHz"),
    };
    Some(format!("{}: {facts}{peak}; {running}; {} interrupt(s); mode {}{err}", npu.model.name, irq::count(), guard::text()))
}
