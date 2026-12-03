//! Bring-up and shut-down of the NPU (stages N1/N2): power, firmware, job queue. The NPU is
//! started on first use and powered down again when it is idle ([`idle_tick`]) or on request;
//! while it is off it holds no memory.

use super::hw::{KMem, Mmio};
use super::{guard, DEVICE};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use ultar_intel_npu::bootparams::Silicon;
use ultar_intel_npu::device::Device;
use ultar_intel_npu::ident::Model;
use ultar_intel_npu::pll::Ratios;
use ultar_intel_npu::{power, regs, Hw};

/// Where the firmware may lie: the boot medium first, then an installed system.
const FIRMWARE: [&str; 3] = [
    "/boot/efi/firmware/vpu_37xx_v1.bin",
    "/firmware/vpu_37xx_v1.bin",
    "/lib/firmware/intel/vpu/vpu_37xx_v1.bin",
];
/// Power down after this long without a job (helper idle).
const IDLE_OFF_NS: u64 = 30_000_000_000;

/// One NPU: registers, facts, and the running firmware (if started).
pub struct Npu {
    /// Registers.
    pub mmio: Mmio,
    /// Model.
    pub model: Model,
    /// Frequency fuses.
    pub ratios: Ratios,
    /// Facts for the boot parameters.
    pub silicon: Silicon,
    /// The running firmware.
    pub dev: Option<Device>,
    /// The firmware file while the NPU runs.
    fw: Option<Arc<Vec<u8>>>,
    /// Last use (uptime ns).
    pub last_use: u64,
    /// Bring-ups and their outcome since start, for reports.
    pub starts: u32,
    /// The last error of a bring-up.
    pub last_error: Option<String>,
}

impl Npu {
    /// A bound, powered-down NPU.
    pub fn new(mmio: Mmio, model: Model, ratios: Ratios, silicon: Silicon) -> Npu {
        Npu {
            mmio,
            model,
            ratios,
            silicon,
            dev: None,
            fw: None,
            last_use: 0,
            starts: 0,
            last_error: None,
        }
    }
}

/// The firmware file: path and content.
pub fn firmware() -> Option<(&'static str, Arc<Vec<u8>>)> {
    FIRMWARE
        .iter()
        .find_map(|p| crate::fs::read_all(p).map(|f| (*p, f)))
}

/// Telemetry window of the power unit (passed to the firmware).
pub fn telemetry(hw: &mut impl Hw) -> (u32, u32, u32) {
    (
        hw.read(regs::TELEMETRY_OFFSET),
        hw.read(regs::TELEMETRY_SIZE),
        hw.read(regs::TELEMETRY_ENABLE),
    )
}

fn system_time_us() -> u64 {
    crate::arch::uptime_ns() / 1000
}

/// Powers the NPU up and boots its firmware (no-op when it runs). Returns the boot time in microseconds.
fn start(npu: &mut Npu) -> Result<u64, String> {
    if npu.dev.is_some() {
        return Ok(0);
    }
    let (path, file) = firmware().ok_or("no NPU firmware (vpu_37xx_v1.bin) on the boot medium or under /lib/firmware/intel/vpu")?;
    let t0 = crate::arch::uptime_ns();
    let mut dev = Device::prepare(&mut KMem, npu.model, npu.silicon, &file).map_err(|e| format!("{path}: {e}"))?;
    if let Err(e) = power::up(&mut npu.mmio, &npu.ratios) {
        dev.release(&mut KMem);
        return Err(format!("power-up: {e}"));
    }
    if let Err(e) = dev.boot(&mut npu.mmio, &mut KMem, &file, system_time_us()) {
        let d = dev.diagnose(&mut npu.mmio, &mut KMem);
        crate::kprintln!("[intel-npu] MMU: {}", d.mmu_state);
        dev.stop(&mut npu.mmio);
        let _ = power::down(&mut npu.mmio, &npu.ratios);
        dev.release(&mut KMem);
        return Err(format!(
            "firmware boot: {e}; MMU events {:?}, GERROR {:#x}, ICB {:#x}, log: {}",
            d.mmu_events, d.mmu_gerror, d.icb_status, d.log.trim()
        ));
    }
    npu.dev = Some(dev);
    npu.fw = Some(file);
    RUNNING.store(true, core::sync::atomic::Ordering::Relaxed);
    Ok((crate::arch::uptime_ns() - t0) / 1000)
}

/// Makes sure the NPU runs, inside the guard. `Err` when the driver may not or could not.
pub fn ensure_running() -> Result<u64, String> {
    let mut g = DEVICE.lock();
    let npu = g.as_mut().ok_or("no Intel NPU bound")?;
    npu.last_use = crate::arch::uptime_ns();
    if npu.dev.is_some() {
        return Ok(0);
    }
    npu.starts += 1;
    let r = guard::around(|| start(npu));
    if let Err(e) = &r {
        crate::kprintln!("[intel-npu] start failed: {e}");
        npu.last_error = Some(e.clone());
    }
    r
}

/// Stops the firmware and powers the NPU down; gives its memory back.
pub fn stop(npu: &mut Npu) -> Result<(), String> {
    let Some(mut dev) = npu.dev.take() else {
        return Ok(());
    };
    dev.stop(&mut npu.mmio);
    let r = power::down(&mut npu.mmio, &npu.ratios).map_err(|e| format!("power-down: {e}"));
    dev.release(&mut KMem);
    npu.fw = None;
    RUNNING.store(false, core::sync::atomic::Ordering::Relaxed);
    r
}

/// Set while the firmware runs (lets [`idle_tick`] return without touching the lock).
static RUNNING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Powers the NPU down when it has been idle long enough (call periodically).
pub fn idle_tick() {
    if !RUNNING.load(core::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let Some(mut g) = DEVICE.try_lock() else {
        return;
    };
    let Some(npu) = g.as_mut() else {
        return;
    };
    if npu.dev.is_some() && crate::arch::uptime_ns().saturating_sub(npu.last_use) > IDLE_OFF_NS {
        if let Err(e) = stop(npu) {
            crate::kprintln!("[intel-npu] idle power-down: {e}");
        }
    }
}

/// Runs `f` with the running NPU (started when needed).
pub fn with_running<T>(f: impl FnOnce(&mut Device, &mut Mmio) -> T) -> Result<T, String> {
    ensure_running()?;
    let mut g = DEVICE.lock();
    let npu = g.as_mut().ok_or("no Intel NPU bound")?;
    npu.last_use = crate::arch::uptime_ns();
    let dev = npu.dev.as_mut().ok_or("the NPU stopped")?;
    Ok(f(dev, &mut npu.mmio))
}
