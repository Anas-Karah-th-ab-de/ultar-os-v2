//! # ultar-iwl-pcie – Intel Wi-Fi on PCIe, wherever its driver runs
//!
//! **Area:** drivers, kernel part. The hardware half of the Intel Wi-Fi driver (BZ family, BE200
//! `8086:272b`): the transport (registers, receive and command rings, transmit queues), the
//! firmware start over the context information, the station's operation (scan, authentication,
//! association, keys, block acknowledgement, 802.11n/ac) – formerly `kernel/ultar-kern/src/drivers/
//! iwl_*.rs`. The pure logic (command payloads, 802.11 frames, received packets) stays in
//! `ultar-iwl`.
//!
//! The code runs in two places (ADR `adr-treiber-benutzermodus`, OFFEN-PLAN 7.24 b): in Ring 0 as
//! the kernel driver `gen-iwl`, and as the driver process `ultar-wlantreiber` behind the kernel's
//! device handle. Everything it needs from its host – registers, DMA memory in the card's own IOMMU
//! domain, time, the log and the restart after a firmware crash – comes through one [`Platform`],
//! set once with [`set_platform`]. DMA buffers are named by their device address; the platform
//! reads and writes them (the kernel maps them one to one, the process inside its DMA area, where
//! an address outside it is refused). So this crate needs no `unsafe`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod ba;
pub mod boot;
pub mod cards;
pub mod dev;
pub mod fw;
pub mod halt;
pub mod host;
pub mod ht;
pub mod keys;
pub mod lauf;
pub mod link;
pub mod sa_query;
pub mod scan;
pub mod trans;
#[cfg(test)]
mod sim;
pub mod wire;
pub mod wish;

/// What the driver needs from where it runs.
pub trait Platform: Sync {
    /// Monotonic milliseconds.
    fn now_ms(&self) -> u64;
    /// A short pause inside a busy wait.
    fn pause(&self);
    /// Waits `us` microseconds.
    fn sleep_us(&self, us: u64);
    /// One line for the log (without the `[wlan]` prefix).
    fn log(&self, line: &str);
    /// 32-bit register of BAR 0 at byte offset `off`.
    fn read32(&self, off: u64) -> u32;
    /// Writes a 32-bit register of BAR 0.
    fn write32(&self, off: u64, v: u32);
    /// `pages` zeroed, contiguous 4-KiB pages the card reaches by DMA; their device address.
    fn dma(&self, pages: usize) -> Option<u64>;
    /// Everything [`dma`](Platform::dma) gave goes back: the card was reset and knows none of it any more. Before
    /// 24.12.2026 the kernel driver kept it, and every restart after a firmware crash took some MiB more.
    fn dma_reset(&self);
    /// Copies `bytes` into DMA memory at device address `addr`.
    fn dma_write(&self, addr: u64, bytes: &[u8]);
    /// Copies DMA memory at device address `addr` into `out` (volatile: the card writes it).
    fn dma_read(&self, addr: u64, out: &mut [u8]);
    /// The firmware crashed: start it again (the host decides when and how often).
    fn restart(&self);
    /// 40-MHz channels in the 2.4-GHz band too (developer switch).
    fn wide(&self) -> bool;
}

static PLATFORM: spin::Once<&'static dyn Platform> = spin::Once::new();

/// Sets the platform; only the first call counts (one card per kernel or per process).
pub fn set_platform(p: &'static dyn Platform) {
    PLATFORM.call_once(|| p);
}

/// The platform set with [`set_platform`]; before that one that does nothing (registers read
/// all ones, no DMA memory) – the driver then fails its first wait instead of touching anything.
pub fn platform() -> &'static dyn Platform {
    PLATFORM.get().copied().unwrap_or(&NONE)
}

struct NoPlatform;
static NONE: NoPlatform = NoPlatform;
static TICKS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

impl Platform for NoPlatform {
    fn now_ms(&self) -> u64 {
        // every look a second later: a busy wait ends instead of spinning forever
        TICKS.fetch_add(1000, core::sync::atomic::Ordering::Relaxed)
    }
    fn pause(&self) {}
    fn sleep_us(&self, _: u64) {}
    fn log(&self, _: &str) {}
    fn read32(&self, _: u64) -> u32 {
        u32::MAX
    }
    fn write32(&self, _: u64, _: u32) {}
    fn dma(&self, _: usize) -> Option<u64> {
        None
    }
    fn dma_reset(&self) {}
    fn dma_write(&self, _: u64, _: &[u8]) {}
    fn dma_read(&self, _: u64, out: &mut [u8]) {
        out.fill(0);
    }
    fn restart(&self) {}
    fn wide(&self) -> bool {
        false
    }
}
