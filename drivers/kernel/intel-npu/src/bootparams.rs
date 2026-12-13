//! The boot parameter page (4 KiB) the firmware reads when it starts: where the shared memory,
//! the IPC areas and the log buffers are, the clock ratios and silicon facts, the scheduling
//! mode. Offsets of `struct vpu_boot_params` (`vpu_boot_api.h`, 4-byte packing, boot interface
//! 3.x) as the Linux `ivpu` driver describes it; the values it sets for NPU 3720 cold boots.

use crate::ident::Range;
use crate::layout::Buffer;
use crate::mem::Block;
use crate::pll::Ratios;

/// Size of the page.
pub const SIZE: usize = 4096;
/// Magic of the page.
const MAGIC: u32 = 0x10000;
/// Clock of the firmware's profiling timer (the default).
const PERF_CLK_HZ: u32 = 38_400_000;
/// Interrupt numbers the firmware redirects its watchdogs to.
const WATCHDOG_MSS: u32 = 32;
const WATCHDOG_NCE: u32 = 33;
/// Trace level "error" (0 default ... 5 fatal).
const TRACE_ERROR: u32 = 4;
/// Traces go into the verbose buffer.
const TRACE_TO_VERBOSE: u32 = 0x2;

/// How the firmware schedules jobs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sched {
    /// The driver owns job queues and rings doorbells (simplest; supported on NPU 3720).
    Os = 0,
    /// The firmware schedules command queues itself.
    Hw = 1,
}

/// Facts about the silicon.
#[derive(Clone, Copy, Debug)]
pub struct Silicon {
    /// PCI bus number.
    pub bus: u32,
    /// PCI revision.
    pub revision: u32,
    /// PCI device id.
    pub device_id: u16,
    /// Disabled tiles (boot parameter `feature_exclusion`, [`crate::ident::Model::disabled_tiles`]).
    pub tile_fuse: u32,
    /// SKU value (`0x3630` for two tiles).
    pub sku: u32,
    /// Frequency fuses.
    pub ratios: Ratios,
    /// Telemetry window: offset, size, enabled (buttress values).
    pub telemetry: (u32, u32, u32),
}

/// Memory the firmware is told about.
#[derive(Clone, Copy, Debug)]
pub struct Areas {
    /// The shared (uncached) region.
    pub global: Range,
    /// The user range (aliased I/O on NPU 3720).
    pub user: Range,
    /// Where the IPC messages of the firmware go: headers in the first half, payloads in the second.
    pub ipc_rx: Buffer,
    /// Critical log.
    pub log_crit: Buffer,
    /// Verbose log.
    pub log_verbose: Buffer,
    /// Start of the SHAVE range (for the L2 cache setting).
    pub shave_start: u64,
    /// Image of the SHAVE processors (0: none).
    pub shave_nn: u64,
}

/// Builds the page for a cold boot.
pub fn cold(si: &Silicon, a: &Areas, sched: Sched, system_time_us: u64) -> Block<SIZE> {
    let mut b = Block::<SIZE>::new();
    b.u32(0x000, MAGIC);
    b.u32(0x004, si.bus);
    b.u32(0x054, PERF_CLK_HZ);
    memory(&mut b, a);
    b.u32(0x200, WATCHDOG_MSS);
    b.u32(0x204, WATCHDOG_NCE);
    b.u32(0x304, si.revision);
    b.u64(0x308, si.device_id as u64);
    b.u64(0x310, si.tile_fuse as u64);
    b.u64(0x318, si.sku as u64);
    b.u32(0x320, si.ratios.min);
    b.u32(0x324, si.ratios.max);
    b.u32(0x38c, si.ratios.pn);
    b.u32(0x328, TRACE_ERROR);
    b.u32(0x32c, 0); // cold boot
    b.u64(0x330, si.telemetry.0 as u64);
    b.u64(0x338, si.telemetry.1 as u64);
    b.u32(0x340, si.telemetry.2);
    logs(&mut b, a);
    b.u32(0x39c, 1); // delayed D0i3 entry
    b.u64(0x3b0, system_time_us);
    b.u32(0x470, sched as u32);
    if sched == Sched::Hw {
        b.u32(0x474, 1000); // focus present timer, ms
    }
    b
}

fn memory(b: &mut Block<SIZE>, a: &Areas) {
    let half = a.ipc_rx.size() / 2;
    b.u64(0x100, a.ipc_rx.va);
    b.u32(0x108, half as u32);
    b.u64(0x10c, a.global.start);
    b.u32(0x114, (a.global.end - a.global.start) as u32);
    b.u64(0x118, a.ipc_rx.va + half);
    b.u32(0x120, half as u32);
    b.u64(0x124, a.user.start);
    b.u32(0x12c, (a.user.end - a.user.start) as u32);
    b.u32(0x130, 1); // autoconfig of the L2 page table cache
                     // L2 cache for the inference engines: on, configured for the SHAVE range
    b.u8(0x136, 1);
    b.u8(0x137, (a.shave_start >> 31) as u8);
    b.u64(0x144, a.shave_nn);
}

fn logs(b: &mut Block<SIZE>, a: &Areas) {
    b.u64(0x344, a.log_crit.va);
    b.u32(0x34c, a.log_crit.size() as u32);
    b.u64(0x350, a.log_verbose.va);
    b.u32(0x358, a.log_verbose.size() as u32);
    b.u32(0x364, TRACE_TO_VERBOSE);
    b.u64(0x368, u64::MAX); // all hardware components
    b.u64(0x370, 1); // string format
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mem::get_u64;

    #[test]
    fn page_has_the_fields_where_the_firmware_reads_them() {
        let buf = |va, pages| Buffer { va, phys: 0, pages };
        let si = Silicon {
            bus: 0,
            revision: 5,
            device_id: 0x7d1d,
            tile_fuse: 0,
            sku: 0x3630,
            ratios: Ratios {
                min: 10,
                max: 48,
                pn: 21,
            },
            telemetry: (0x100, 0x200, 1),
        };
        let a = Areas {
            global: Range {
                start: 0x9000_0000,
                end: 0xa000_0000,
            },
            user: Range {
                start: 0xa000_0000,
                end: 0xa000_0000 + (511 << 20),
            },
            ipc_rx: buf(0x9000_4000, 4),
            log_crit: buf(0x9001_0000, 128),
            log_verbose: buf(0x9010_0000, 256),
            shave_start: 0x1_8000_0000,
            shave_nn: 0x1_8000_0000,
        };
        let b = cold(&si, &a, Sched::Os, 7).0;
        assert_eq!(&b[0..4], &MAGIC.to_le_bytes());
        assert_eq!(get_u64(&b, 0x100), 0x9000_4000);
        assert_eq!(get_u64(&b, 0x118), 0x9000_6000);
        assert_eq!(get_u64(&b, 0x10c), 0x9000_0000);
        assert_eq!(b[0x136..0x138], [1, 3]);
        assert_eq!(get_u64(&b, 0x318), 0x3630);
        assert_eq!(get_u64(&b, 0x350), 0x9010_0000);
        assert_eq!(get_u64(&b, 0x3b0), 7);
        assert_eq!(b[0x470], 0);
    }
}
