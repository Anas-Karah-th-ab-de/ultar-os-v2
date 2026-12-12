//! The Lima DRM interface (`include/uapi/drm/lima_drm.h` and the generic DRM requests that
//! Mesa's lima driver and libdrm send), as the emulation answers it.

pub const DRM_COMMAND_BASE: u32 = 0x40;

// Generic DRM requests (32-bit ARM numbers; the structures with pointers differ in size on
// 64-bit, see `version_request`).
pub const IOCTL_GEM_CLOSE: u32 = 0x4008_6409;
pub const IOCTL_GET_CAP: u32 = 0xc010_640c;
pub const IOCTL_PRIME_HANDLE_TO_FD: u32 = 0xc00c_642d;
pub const IOCTL_PRIME_FD_TO_HANDLE: u32 = 0xc00c_642e;
pub const IOCTL_SYNCOBJ_CREATE: u32 = 0xc008_64bf;
pub const IOCTL_SYNCOBJ_DESTROY: u32 = 0xc008_64c0;
pub const IOCTL_SYNCOBJ_HANDLE_TO_FD: u32 = 0xc010_64c1;
pub const IOCTL_SYNCOBJ_FD_TO_HANDLE: u32 = 0xc010_64c2;
pub const IOCTL_SYNCOBJ_WAIT: u32 = 0xc028_64c3;
pub const IOCTL_SYNCOBJ_RESET: u32 = 0xc010_64c4;
pub const IOCTL_SYNCOBJ_SIGNAL: u32 = 0xc010_64c5;

pub const IOCTL_LIMA_GET_PARAM: u32 = 0xc010_6440;
pub const IOCTL_LIMA_GEM_CREATE: u32 = 0xc010_6441;
pub const IOCTL_LIMA_GEM_INFO: u32 = 0xc010_6442;
pub const IOCTL_LIMA_GEM_SUBMIT: u32 = 0x4030_6443;
pub const IOCTL_LIMA_GEM_WAIT: u32 = 0x4010_6444;
pub const IOCTL_LIMA_CTX_CREATE: u32 = 0x8008_6445;
pub const IOCTL_LIMA_CTX_FREE: u32 = 0x4008_6446;

/// `DRM_IOCTL_VERSION` = `_IOWR('d', 0x00, struct drm_version)`; the size depends on the
/// pointer width (36 bytes on 32-bit, 64 on 64-bit).
pub const fn version_request() -> u32 {
    let size = core::mem::size_of::<DrmVersion>() as u32;
    0xc000_6400 | (size << 16)
}

/// The request's type and number without its size, for matching.
pub const fn nr(req: u32) -> u32 {
    req & 0xffff
}

pub const PARAM_GPU_ID: u32 = 0;
pub const PARAM_NUM_PP: u32 = 1;
pub const PARAM_GP_VERSION: u32 = 2;
pub const PARAM_PP_VERSION: u32 = 3;
pub const GPU_ID_MALI400: u64 = 1;

pub const BO_FLAG_HEAP: u32 = 1;
pub const SUBMIT_BO_READ: u32 = 1;
pub const SUBMIT_BO_WRITE: u32 = 2;
pub const PIPE_GP: u32 = 0;
pub const PIPE_PP: u32 = 1;
pub const GEM_WAIT_READ: u32 = 1;
pub const GEM_WAIT_WRITE: u32 = 2;

pub const GP_FRAME_REGS: usize = 6;
pub const PP_FRAME_REGS: usize = 23;
pub const PP_WB_REGS: usize = 12;

pub const SYNCOBJ_CREATE_SIGNALED: u32 = 1;
pub const SYNCOBJ_WAIT_FLAGS_WAIT_ALL: u32 = 1;
pub const SYNCOBJ_FD_TO_HANDLE_FLAGS_IMPORT_SYNC_FILE: u32 = 1;
pub const SYNCOBJ_HANDLE_TO_FD_FLAGS_EXPORT_SYNC_FILE: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GetParam {
    pub param: u32,
    pub pad: u32,
    pub value: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GemCreate {
    pub size: u32,
    pub flags: u32,
    pub handle: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GemInfo {
    pub handle: u32,
    pub va: u32,
    pub offset: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SubmitBo {
    pub handle: u32,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GpFrame {
    pub frame: [u32; GP_FRAME_REGS],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct M400PpFrame {
    pub frame: [u32; PP_FRAME_REGS],
    pub num_pp: u32,
    pub wb: [u32; 3 * PP_WB_REGS],
    pub plbu_array_address: [u32; 4],
    pub fragment_stack_address: [u32; 4],
}

impl Default for M400PpFrame {
    fn default() -> Self {
        Self {
            frame: [0; PP_FRAME_REGS],
            num_pp: 0,
            wb: [0; 3 * PP_WB_REGS],
            plbu_array_address: [0; 4],
            fragment_stack_address: [0; 4],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GemSubmit {
    pub ctx: u32,
    pub pipe: u32,
    pub nr_bos: u32,
    pub frame_size: u32,
    pub bos: u64,
    pub frame: u64,
    pub flags: u32,
    pub out_sync: u32,
    pub in_sync: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GemWait {
    pub handle: u32,
    pub op: u32,
    pub timeout_ns: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CtxCreate {
    pub id: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CtxFree {
    pub id: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GemClose {
    pub handle: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PrimeHandle {
    pub handle: u32,
    pub flags: u32,
    pub fd: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SyncobjCreate {
    pub handle: u32,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SyncobjDestroy {
    pub handle: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SyncobjHandle {
    pub handle: u32,
    pub flags: u32,
    pub fd: i32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SyncobjWait {
    pub handles: u64,
    pub timeout_nsec: i64,
    pub count_handles: u32,
    pub flags: u32,
    pub first_signaled: u32,
    pub pad: u32,
    pub deadline_nsec: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SyncobjArray {
    pub handles: u64,
    pub count_handles: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GetCap {
    pub capability: u64,
    pub value: u64,
}

/// `struct drm_version`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DrmVersion {
    pub version_major: i32,
    pub version_minor: i32,
    pub version_patchlevel: i32,
    pub name_len: usize,
    pub name: *mut u8,
    pub date_len: usize,
    pub date: *mut u8,
    pub desc_len: usize,
    pub desc: *mut u8,
}

const _: () = {
    use core::mem::size_of;
    assert!(size_of::<GetParam>() == 16);
    assert!(size_of::<GemCreate>() == 16);
    assert!(size_of::<GemInfo>() == 16);
    assert!(size_of::<GemSubmit>() == 48);
    assert!(size_of::<GemWait>() == 16);
    assert!(size_of::<GpFrame>() == 24);
    assert!(size_of::<M400PpFrame>() == 272);
    assert!(size_of::<SyncobjWait>() == 40);
    assert!(size_of::<SyncobjHandle>() == 16);
    assert!(size_of::<SyncobjArray>() == 16);
    assert!(size_of::<PrimeHandle>() == 12);
    assert!((IOCTL_LIMA_GEM_SUBMIT >> 16) & 0x3fff == 48);
    assert!((IOCTL_SYNCOBJ_WAIT >> 16) & 0x3fff == 40);
    #[cfg(target_pointer_width = "32")]
    assert!(version_request() == 0xc024_6400);
};
