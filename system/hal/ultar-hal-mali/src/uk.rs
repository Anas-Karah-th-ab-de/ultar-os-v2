//! The vendor kernel driver's interface: Mali Utgard r7p0, UK API 900, as built into the
//! Rockchip kernels (`drivers/gpu/arm/mali400/mali/include/linux/mali/mali_utgard_uk_types.h`
//! and `mali_utgard_ioctl.h` of rockchip-linux/kernel develop-4.4). Layouts and request numbers
//! were taken from those headers with the ARMv7 compiler (tools: docs/integration/mali-utgard.md);
//! the size checks at the bottom hold the Rust side to them.

#![allow(non_camel_case_types)]

/// `_MALI_API_VERSION`: 900, sent twice in one word (`_MAKE_VERSION_ID`).
pub const API_VERSION: u32 = 900;
pub const fn make_version_id(v: u32) -> u32 {
    (v << 16) | v
}

// Request numbers (32-bit ARM; every structure carries the same size on 64-bit, they use u64
// for pointers).
pub const IOC_GET_API_VERSION_V2: u32 = 0xc010_8203;
pub const IOC_WAIT_FOR_NOTIFICATION: u32 = 0xc068_8202;
pub const IOC_POST_NOTIFICATION: u32 = 0xc010_8204;
pub const IOC_MEM_ALLOC: u32 = 0xc028_8300;
pub const IOC_MEM_FREE: u32 = 0xc010_8301;
pub const IOC_MEM_BIND: u32 = 0xc028_8302;
pub const IOC_MEM_UNBIND: u32 = 0xc010_8303;
pub const IOC_PP_START_JOB: u32 = 0xc198_8400;
pub const IOC_PP_NUMBER_OF_CORES_GET: u32 = 0x8010_8401;
pub const IOC_GP2_START_JOB: u32 = 0xc068_8500;
pub const IOC_GP2_SUSPEND_RESPONSE: u32 = 0x4018_8503;

// Notification types.
pub const NOTIFICATION_CORE_SHUTDOWN_IN_PROGRESS: u32 = 0x20;
pub const NOTIFICATION_APPLICATION_QUIT: u32 = 0x40;
pub const NOTIFICATION_PP_FINISHED: u32 = 0x2_0010;
pub const NOTIFICATION_GP_FINISHED: u32 = 0x3_0010;
pub const NOTIFICATION_GP_STALLED: u32 = 0x3_0020;

pub const JOB_STATUS_END_SUCCESS: u32 = 1 << 16;
pub const GP_JOB_ABORT: u32 = 0;
/// `_MALIGP_JOB_RESUME_WITH_NEW_HEAP`: `arguments` = new heap start and end.
pub const GP_JOB_RESUME_WITH_NEW_HEAP: u32 = 1;

pub const MEMORY_BIND_BACKEND_DMA_BUF: u32 = 1 << 9;

/// Timelines of the vendor fence (`MALI_UK_TIMELINE_*`).
pub const TIMELINE_GP: usize = 0;
pub const TIMELINE_PP: usize = 1;
pub const TIMELINE_MAX: usize = 3;
/// `MALI_TIMELINE_NO_POINT`.
pub const NO_POINT: u32 = 0;

pub const GP_FRAME_REGS: usize = 6;
pub const PP_FRAME_REGS: usize = 0x58 / 4 + 1; // 23
pub const PP_WB_REGS: usize = 0x2c / 4 + 1; // 12
pub const PP_MAX_SUB_JOBS: usize = 8;
pub const DLBU_REGS: usize = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GetApiVersionV2 {
    pub ctx: u64,
    pub version: u32,
    pub compatible: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Fence {
    pub points: [u32; TIMELINE_MAX],
    pub sync_fd: i32,
}

impl Fence {
    pub const NONE: Fence = Fence {
        points: [NO_POINT; TIMELINE_MAX],
        sync_fd: -1,
    };
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AllocMem {
    pub ctx: u64,
    pub gpu_vaddr: u32,
    pub vsize: u32,
    pub psize: u32,
    pub flags: u32,
    pub backend_handle: u64,
    pub secure_shared_fd: i32,
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FreeMem {
    pub ctx: u64,
    pub gpu_vaddr: u32,
    pub free_pages_nr: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BindMem {
    pub ctx: u64,
    pub vaddr: u32,
    pub size: u32,
    pub flags: u32,
    pub padding: u32,
    /// The backend's three words: for dma-buf `mem_fd`, `rights`, `flags`.
    pub mem_union: [u32; 3],
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct UnbindMem {
    pub ctx: u64,
    pub flags: u32,
    pub vaddr: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GpStartJob {
    pub ctx: u64,
    pub user_job_ptr: u64,
    pub priority: u32,
    pub frame_registers: [u32; GP_FRAME_REGS],
    pub perf_counter_flag: u32,
    pub perf_counter_src0: u32,
    pub perf_counter_src1: u32,
    pub frame_builder_id: u32,
    pub flush_id: u32,
    pub fence: Fence,
    pub timeline_point_ptr: u64,
    pub varying_memsize: u32,
    pub deferred_mem_num: u32,
    pub deferred_mem_list: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PpStartJob {
    pub ctx: u64,
    pub user_job_ptr: u64,
    pub priority: u32,
    pub frame_registers: [u32; PP_FRAME_REGS],
    pub frame_registers_addr_frame: [u32; PP_MAX_SUB_JOBS - 1],
    pub frame_registers_addr_stack: [u32; PP_MAX_SUB_JOBS - 1],
    pub wb0_registers: [u32; PP_WB_REGS],
    pub wb1_registers: [u32; PP_WB_REGS],
    pub wb2_registers: [u32; PP_WB_REGS],
    pub dlbu_registers: [u32; DLBU_REGS],
    pub num_cores: u32,
    pub perf_counter_flag: u32,
    pub perf_counter_src0: u32,
    pub perf_counter_src1: u32,
    pub frame_builder_id: u32,
    pub flush_id: u32,
    pub flags: u32,
    pub tilesx: u32,
    pub tilesy: u32,
    pub heatmap_mem: u32,
    pub num_memory_cookies: u32,
    pub _pad: u32,
    pub memory_cookies: u64,
    pub fence: Fence,
    pub timeline_point_ptr: u64,
}

impl Default for PpStartJob {
    fn default() -> Self {
        // SAFETY: plain integers and arrays of them; all-zero is a valid value.
        unsafe { core::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GpSuspendResponse {
    pub ctx: u64,
    pub cookie: u32,
    pub code: u32,
    pub arguments: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PpCoresGet {
    pub ctx: u64,
    pub number_of_total_cores: u32,
    pub number_of_enabled_cores: u32,
}

/// `_mali_uk_wait_for_notification_s`: the type, then the job's event. The data words are read
/// through the accessors below.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WaitForNotification {
    pub ctx: u64,
    pub kind: u32,
    pub _pad: u32,
    pub data: [u64; 11],
}

impl WaitForNotification {
    /// `user_job_ptr` – the first word of every job event (gp/pp finished, gp suspended).
    pub fn user_job(&self) -> u64 {
        self.data[0]
    }
    /// `status` of a finished job (second member, a 32-bit enum after the u64).
    pub fn status(&self) -> u32 {
        self.data[1] as u32
    }
    /// `cookie` of a suspended (stalled) GP job.
    pub fn cookie(&self) -> u32 {
        self.data[1] as u32
    }
}

/// `_mali_uk_post_notification_s`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PostNotification {
    pub ctx: u64,
    pub kind: u32,
    pub _pad: u32,
}

const _: () = {
    use core::mem::{offset_of, size_of};
    assert!(size_of::<GetApiVersionV2>() == 16);
    assert!(size_of::<AllocMem>() == 40);
    assert!(offset_of!(AllocMem, gpu_vaddr) == 8);
    assert!(offset_of!(AllocMem, flags) == 20);
    assert!(offset_of!(AllocMem, backend_handle) == 24);
    assert!(offset_of!(AllocMem, secure_shared_fd) == 32);
    assert!(size_of::<FreeMem>() == 16);
    assert!(size_of::<BindMem>() == 40);
    assert!(offset_of!(BindMem, mem_union) == 24);
    assert!(size_of::<UnbindMem>() == 16);
    assert!(size_of::<Fence>() == 16);
    assert!(size_of::<GpStartJob>() == 104);
    assert!(offset_of!(GpStartJob, frame_registers) == 20);
    assert!(offset_of!(GpStartJob, fence) == 64);
    assert!(offset_of!(GpStartJob, timeline_point_ptr) == 80);
    assert!(offset_of!(GpStartJob, deferred_mem_list) == 96);
    assert!(size_of::<PpStartJob>() == 408);
    assert!(offset_of!(PpStartJob, frame_registers) == 20);
    assert!(offset_of!(PpStartJob, frame_registers_addr_frame) == 112);
    assert!(offset_of!(PpStartJob, wb0_registers) == 168);
    assert!(offset_of!(PpStartJob, dlbu_registers) == 312);
    assert!(offset_of!(PpStartJob, num_cores) == 328);
    assert!(offset_of!(PpStartJob, memory_cookies) == 376);
    assert!(offset_of!(PpStartJob, fence) == 384);
    assert!(offset_of!(PpStartJob, timeline_point_ptr) == 400);
    assert!(size_of::<WaitForNotification>() == 104);
    assert!(offset_of!(WaitForNotification, data) == 16);
    assert!(size_of::<GpSuspendResponse>() == 24);
    assert!(size_of::<PpCoresGet>() == 16);
    assert!(size_of::<PostNotification>() == 16);
    // The request numbers carry the sizes (bits 16..29).
    assert!((IOC_MEM_ALLOC >> 16) & 0x3fff == 40);
    assert!((IOC_GP2_START_JOB >> 16) & 0x3fff == 104);
    assert!((IOC_PP_START_JOB >> 16) & 0x3fff == 408);
    assert!((IOC_WAIT_FOR_NOTIFICATION >> 16) & 0x3fff == 104);
};

pub const IOC_PP_CORE_VERSION_GET: u32 = 0x8010_8402;
pub const IOC_GP2_CORE_VERSION_GET: u32 = 0x8010_8502;

/// `_mali_uk_get_pp_core_version_s` and `_mali_uk_get_gp_core_version_s` (both 16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CoreVersionGet {
    pub ctx: u64,
    pub version: u32,
    pub padding: u32,
}

/// `MALI_IOC_MEM_DMA_BUF_GET_SIZE`: the size of a dma-buf (the 3.10 kernel cannot `lseek` one).
pub const IOC_MEM_DMA_BUF_GET_SIZE: u32 = 0x8010_8309;

/// `_mali_uk_dma_buf_get_size_s`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DmaBufGetSize {
    pub ctx: u64,
    pub mem_fd: u32,
    pub size: u32,
}

const _: () = assert!(core::mem::size_of::<DmaBufGetSize>() == 16);
