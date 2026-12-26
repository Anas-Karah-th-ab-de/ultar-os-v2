//! The GPU path of [`crate::fbdev::FbDev`]: frames go to the screen through the copy engine
//! ([`crate::xeblit`]) when the frame lies in shared memory, the screen has the frame's pixel
//! layout and the render node is an `xe` one; otherwise (or after the first failure) the device
//! keeps writing rows with the processor.
//!
//! Only with `ULTAR_GPU_BLIT=1`: no device has shown yet that such a copy reaches its screen
//! (OFFEN-PLAN 4.5a; `examples/xeblit.rs` copies one and reads it back). A copy that ends well and
//! lands elsewhere would leave the screen dark.

use crate::fbdev::FbGeometry;
use crate::xeblit::ScreenBlit;
use crate::GfxError;
use rustix::mm::{mmap, munmap, MapFlags, ProtFlags};
use std::ffi::c_void;
use std::fs::File;
use std::ptr::NonNull;
use ultar_hal::{FrameView, Rect, Size};

/// The mapped screen and the copy engine bound to it.
#[derive(Debug)]
struct Path {
    blit: ScreenBlit,
    map: NonNull<c_void>,
    len: usize,
}

impl Drop for Path {
    fn drop(&mut self) {
        // SAFETY: the mapping made in `GpuPath::start`, not used after this. `blit` is dropped
        // after this body runs; its binding keeps the pages in the kernel until then, and the
        // GPU is idle (every copy waits for its end).
        let _ = unsafe { munmap(self.map.as_ptr(), self.len) };
    }
}

/// State of the GPU path of one framebuffer device.
#[derive(Debug, Default)]
pub enum GpuPath {
    /// Not tried since the device opened or switched mode.
    #[default]
    Untried,
    /// In use.
    Ready(Box<PathBox>),
    /// Not possible here, or failed once: the processor copies.
    Off,
}

/// Boxed path (keeps the enum small).
#[derive(Debug)]
pub struct PathBox(Path);

// SAFETY: the mapping is owned by the path alone; moving it between threads is as safe as moving
// a `Vec<u8>`.
unsafe impl Send for PathBox {}

fn wanted() -> bool {
    std::env::var("ULTAR_GPU_BLIT").is_ok_and(|v| v == "1")
}

impl GpuPath {
    /// Forgets the path (before a mode switch: the kernel replaces the screen only while nobody
    /// maps it).
    pub fn reset(&mut self) {
        *self = GpuPath::Untried;
    }

    fn start(file: &File, g: &FbGeometry) -> Result<PathBox, GfxError> {
        let len = (g.origin + u64::from(g.line_bytes) * u64::from(g.height)) as usize;
        // SAFETY: a fresh shared mapping of the framebuffer (null hint), as long as the visible
        // area; it is only handed to the GPU, never read or written through here.
        let raw = unsafe {
            mmap(
                std::ptr::null_mut(),
                len,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                file,
                0,
            )
        }?;
        let map = NonNull::new(raw).ok_or(GfxError::Sys(12))?;
        // SAFETY: the mapping above is `len` bytes long and lives as long as the path.
        let screen = unsafe { std::slice::from_raw_parts(map.as_ptr().cast::<u8>(), len) };
        match ScreenBlit::new(screen) {
            Ok(blit) => Ok(PathBox(Path { blit, map, len })),
            Err(e) => {
                // SAFETY: the mapping above, unused.
                let _ = unsafe { munmap(map.as_ptr(), len) };
                Err(e)
            }
        }
    }

    /// Copies `damage` of `frame` with the GPU. `false`: not done – the caller copies.
    pub fn present(
        &mut self,
        file: &File,
        g: &FbGeometry,
        frame: &FrameView<'_>,
        damage: &[Rect],
    ) -> bool {
        if g.swap_red_blue || matches!(self, GpuPath::Off) {
            return false;
        }
        if matches!(self, GpuPath::Untried) {
            *self = match wanted().then(|| Self::start(file, g)) {
                Some(Ok(p)) => {
                    eprintln!("ultar-hal-gfx: frames go to the screen through the GPU copy engine");
                    GpuPath::Ready(Box::new(p))
                }
                Some(Err(e)) => {
                    eprintln!("ultar-hal-gfx: GPU copy not available ({e}); the processor copies");
                    GpuPath::Off
                }
                None => GpuPath::Off,
            };
        }
        let GpuPath::Ready(p) = self else {
            return false;
        };
        let screen = Size::new(
            g.width.min(frame.size().width),
            g.height.min(frame.size().height),
        );
        let whole = [Rect::from_size(screen)];
        let rects: Vec<Rect> = if damage.is_empty() {
            &whole[..]
        } else {
            damage
        }
        .iter()
        .filter_map(|r| r.clipped_to(screen))
        .collect();
        match p.0.blit.copy(
            frame.data(),
            frame.stride(),
            (g.origin, g.line_bytes),
            &rects,
        ) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("ultar-hal-gfx: GPU copy failed ({e}); the processor copies from now on");
                *self = GpuPath::Off;
                false
            }
        }
    }
}
