//! Bring-up and shut-down of the NPU (stages N1-N3): power, firmware, job queue. The NPU is
//! started on first use and powered down again when it is idle ([`idle_tick`]) or on request.
//! While programs hold job contexts (open files of `/dev/accel/accel0`), a power-down keeps the
//! prepared memory - their buffers stay mapped - and the next job boots the firmware again;
//! without contexts the NPU holds no memory while it is off.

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
/// Power down in spite of an unfinished job after this long without a request.
const BUSY_OFF_NS: u64 = 150_000_000_000;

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
    /// Counts the times the firmware stopped: a job submitted under an older number is lost.
    pub generation: u64,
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
            generation: 0,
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

fn boot_failure(npu: &mut Npu, dev: &mut Device, e: ultar_intel_npu::Error) -> String {
    let d = dev.diagnose(&mut npu.mmio, &mut KMem);
    crate::kprintln!("[intel-npu] MMU: {}", d.mmu_state);
    dev.stop(&mut npu.mmio);
    let _ = power::down(&mut npu.mmio, &npu.ratios);
    format!(
        "firmware boot: {e}; MMU events {:?}, GERROR {:#x}, ICB {:#x}, log: {}",
        d.mmu_events, d.mmu_gerror, d.icb_status, d.log.trim()
    )
}

/// Powers the NPU up and boots its firmware (no-op when it runs). Returns the boot time in microseconds.
fn start(npu: &mut Npu) -> Result<u64, String> {
    if npu.dev.as_ref().is_some_and(|d| d.powered()) {
        return Ok(0);
    }
    let t0 = crate::arch::uptime_ns();
    // prepared memory of a power-down with open contexts is used again
    let (mut dev, file) = match (npu.dev.take(), npu.fw.take()) {
        (Some(dev), Some(file)) => (dev, file),
        (old, _) => {
            if let Some(d) = old {
                d.release(&mut KMem);
            }
            let (path, file) = firmware().ok_or("no NPU firmware (vpu_37xx_v1.bin) on the boot medium or under /lib/firmware/intel/vpu")?;
            (Device::prepare(&mut KMem, npu.model, npu.silicon, &file).map_err(|e| format!("{path}: {e}"))?, file)
        }
    };
    let up = power::up(&mut npu.mmio, &npu.ratios).map_err(|e| format!("power-up: {e}"));
    let booted = up.and_then(|_| dev.boot(&mut npu.mmio, &mut KMem, &file, system_time_us()).map_err(|e| boot_failure(npu, &mut dev, e)));
    if let Err(e) = booted {
        // contexts of programs keep their memory; their next job tries again
        match dev.contexts() {
            0 => dev.release(&mut KMem),
            _ => (npu.dev, npu.fw) = (Some(dev), Some(file)),
        }
        return Err(e);
    }
    npu.dev = Some(dev);
    npu.fw = Some(file);
    super::irq::arm(&mut npu.mmio);
    RUNNING.store(true, core::sync::atomic::Ordering::Relaxed);
    Ok((crate::arch::uptime_ns() - t0) / 1000)
}

/// [`start`] inside the guard, with the bookkeeping for reports.
pub fn power_on(npu: &mut Npu) -> Result<u64, String> {
    npu.last_use = crate::arch::uptime_ns();
    if npu.dev.as_ref().is_some_and(|d| d.powered()) {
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

/// Makes sure the NPU runs, inside the guard. `Err` when the driver may not or could not.
pub fn ensure_running() -> Result<u64, String> {
    let mut g = DEVICE.lock();
    let npu = g.as_mut().ok_or("no Intel NPU bound")?;
    power_on(npu)
}

/// Stops the firmware and powers the NPU down. Its memory comes back unless programs still
/// hold job contexts (their buffers stay mapped for the next start).
pub fn stop(npu: &mut Npu) -> Result<(), String> {
    let Some(mut dev) = npu.dev.take() else {
        return Ok(());
    };
    let mut r = Ok(());
    if dev.powered() {
        super::irq::disarm(&mut npu.mmio);
        dev.stop(&mut npu.mmio);
        crate::kprintln!("[intel-npu] power-down; highest clock while running: {} MHz", peak_mhz());
        r = power::halt(&mut npu.mmio, &npu.ratios).map_err(|e| format!("power-down: {e}"));
        npu.generation += 1;
    }
    RUNNING.store(false, core::sync::atomic::Ordering::Relaxed);
    match dev.contexts() {
        0 => {
            dev.release(&mut KMem);
            npu.fw = None;
        }
        _ => npu.dev = Some(dev),
    }
    r
}

/// When [`idle_tick`] last looked for the completion of a job nobody waits for (uptime ns).
static BUSY_LOOK: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Set while the firmware runs (lets [`idle_tick`] return without touching the lock).
static RUNNING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Highest PLL ratio seen while the firmware ran (the power unit raises it under load).
static PEAK_RATIO: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// Notes the ratio in use (from the periodic tick and the interrupt).
pub fn note_clock(hw: &mut impl Hw) {
    let r = hw.read(regs::CURRENT_PLL) & regs::CURRENT_PLL_RATIO;
    PEAK_RATIO.fetch_max(r, core::sync::atomic::Ordering::Relaxed);
}

/// Highest clock seen while the firmware ran, in MHz (0: never ran).
pub fn peak_mhz() -> u32 {
    ultar_intel_npu::pll::ratio_to_mhz(PEAK_RATIO.load(core::sync::atomic::Ordering::Relaxed))
}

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
    note_clock(&mut npu.mmio);
    let idle = crate::arch::uptime_ns().saturating_sub(npu.last_use);
    if idle > IDLE_OFF_NS {
        // a job nobody waits for right now still runs: it keeps the NPU on (not for ever - a job
        // that never ends is given up after BUSY_OFF_NS)
        if let Some(dev) = npu.dev.as_mut() {
            if dev.outstanding() > 0 && idle < BUSY_OFF_NS {
                // look once a second whether it finished meanwhile
                let now = crate::arch::uptime_ns();
                if now.saturating_sub(BUSY_LOOK.swap(now, core::sync::atomic::Ordering::Relaxed)) < 1_000_000_000 {
                    return;
                }
                let _ = dev.poll(&mut npu.mmio, &mut KMem);
                super::irq::rearm(&mut npu.mmio);
                if dev.outstanding() > 0 {
                    return;
                }
            }
        }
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
