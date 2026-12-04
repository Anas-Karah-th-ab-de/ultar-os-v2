//! Copying frames to the screen with the GPU's copy engine (Intel Xe, `XY_FAST_COPY_BLT`) instead
//! of the processor. The compositor's frame lies in shared memory ([`crate::shm::SharedBuffer`]),
//! the screen is the mapped framebuffer; both are bound into the GPU's address space by address
//! (user pointers) once, then every frame is one batch of copy commands, one per damaged
//! rectangle. Anything that does not fit (other pixel layouts, unaligned memory, no `xe` render
//! node) is reported, and the caller copies with the processor as before.
//!
//! Commands: Mesa `src/intel/genxml/gen125.xml` and Linux `xe` `instructions/xe_gpu_commands.h`
//! (both MIT); lengths as for graphics 12.70–12.74 (Meteor Lake, Arrow Lake).

use crate::xe::{XeCopy, PAT_COHERENT, PAT_UNCACHED};
use crate::GfxError;
use ultar_hal::Rect;

/// `MI_BATCH_BUFFER_END`.
pub const MI_BATCH_BUFFER_END: u32 = 0x0a << 23;
/// Blitter client, `XY_FAST_COPY_BLT` and `XY_FAST_COLOR_BLT`.
const CLIENT_2D: u32 = 2 << 29;
const FAST_COPY: u32 = CLIENT_2D | 0x42 << 22;
const FAST_COLOR: u32 = CLIENT_2D | 0x44 << 22;
/// 32 bits per pixel in `XY_FAST_COPY_BLT` dword 1 and in `XY_FAST_COLOR_BLT` dword 0.
const COPY_DEPTH_32: u32 = 3 << 24;
const COLOR_DEPTH_32: u32 = 2 << 19;
/// `XY_FAST_COLOR_BLT` dword 6: the surface lies in system memory.
const COLOR_SYSTEM_MEMORY: u32 = 1 << 31;
const COPY_DWORDS: u32 = 10;
const COLOR_DWORDS: u32 = 11;
/// Largest coordinate and pitch the commands carry.
const MAX_COORD: u32 = 0x7fff;
const MAX_PITCH: u32 = 0xffff;
/// How long one frame may take on the GPU before the copy counts as failed.
const TIMEOUT_NS: i64 = 100_000_000;

/// A linear surface of 32-bit pixels in the GPU's address space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Surface {
    /// GPU address of pixel (0, 0).
    pub va: u64,
    /// Bytes from one row to the next.
    pub pitch: u32,
}

impl Surface {
    fn usable(&self) -> bool {
        self.va.is_multiple_of(64)
            && self.pitch.is_multiple_of(4)
            && self.pitch > 0
            && self.pitch <= MAX_PITCH
    }
}

fn corners(r: &Rect) -> Option<(u32, u32)> {
    let (x, y) = (u32::try_from(r.x).ok()?, u32::try_from(r.y).ok()?);
    let (x2, y2) = (x.checked_add(r.width)?, y.checked_add(r.height)?);
    (r.width > 0 && r.height > 0 && x2 <= MAX_COORD && y2 <= MAX_COORD)
        .then_some((y << 16 | x, y2 << 16 | x2))
}

/// `XY_FAST_COPY_BLT`: rectangle `r` from `src` to the same place in `dst`.
pub fn copy_command(dst: Surface, src: Surface, r: &Rect) -> Option<[u32; 10]> {
    let (top_left, bottom_right) = corners(r)?;
    if !dst.usable() || !src.usable() {
        return None;
    }
    Some([
        FAST_COPY | (COPY_DWORDS - 2),
        COPY_DEPTH_32 | dst.pitch,
        top_left,
        bottom_right,
        dst.va as u32,
        (dst.va >> 32) as u32,
        top_left,
        src.pitch,
        src.va as u32,
        (src.va >> 32) as u32,
    ])
}

/// `XY_FAST_COLOR_BLT`: rectangle `r` of `dst` filled with `color`.
pub fn fill_command(dst: Surface, r: &Rect, color: u32) -> Option<[u32; 11]> {
    let (top_left, bottom_right) = corners(r)?;
    if !dst.usable() {
        return None;
    }
    Some([
        FAST_COLOR | COLOR_DEPTH_32 | (COLOR_DWORDS - 2),
        dst.pitch - 1,
        top_left,
        bottom_right,
        dst.va as u32,
        (dst.va >> 32) as u32,
        COLOR_SYSTEM_MEMORY,
        color,
        0,
        0,
        0,
    ])
}

/// A range of this process' memory bound into the GPU's address space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bound {
    /// Page-aligned start and length in this process.
    start: usize,
    len: usize,
    /// GPU address of `start`.
    va: u64,
}

impl Bound {
    /// GPU address of the byte at `addr`, if the binding covers `[addr, addr + len)`.
    fn va_of(&self, addr: usize, len: usize) -> Option<u64> {
        (addr >= self.start && addr + len <= self.start + self.len)
            .then(|| self.va + (addr - self.start) as u64)
    }
}

/// The page-aligned range around `[addr, addr + len)`.
fn pages_around(addr: usize, len: usize) -> (usize, usize) {
    let start = addr & !4095;
    let end = (addr + len + 4095) & !4095;
    (start, end - start)
}

/// First GPU address for frames (the batch buffer lies below).
const FIRST_VA: u64 = 1 << 32;

/// The copy engine with the screen bound.
#[derive(Debug)]
pub struct ScreenBlit {
    xe: XeCopy,
    screen: Bound,
    /// The frame bound last (re-bound when the compositor hands another one).
    frame: Option<Bound>,
    next_va: u64,
}

impl ScreenBlit {
    /// Opens the render node and binds the screen memory `screen` (a mapped framebuffer).
    pub fn new(screen: &[u8]) -> Result<ScreenBlit, GfxError> {
        let xe = XeCopy::open(None)?;
        let (start, len) = pages_around(screen.as_ptr() as usize, screen.len());
        xe.bind_user(start, len, FIRST_VA, PAT_UNCACHED)?;
        let screen = Bound {
            start,
            len,
            va: FIRST_VA,
        };
        let next_va = FIRST_VA + len.next_multiple_of(1 << 21) as u64;
        Ok(ScreenBlit {
            xe,
            screen,
            frame: None,
            next_va,
        })
    }

    /// Binds `frame` if it is not the frame bound already.
    fn frame_va(&mut self, frame: &[u8]) -> Result<u64, GfxError> {
        let addr = frame.as_ptr() as usize;
        if let Some(va) = self.frame.and_then(|b| b.va_of(addr, frame.len())) {
            return Ok(va);
        }
        if let Some(old) = self.frame.take() {
            self.xe.unbind(old.va, old.len)?;
        }
        let (start, len) = pages_around(addr, frame.len());
        let va = self.next_va;
        self.xe.bind_user(start, len, va, PAT_COHERENT)?;
        self.next_va += len.next_multiple_of(1 << 21) as u64;
        let b = Bound { start, len, va };
        self.frame = Some(b);
        b.va_of(addr, frame.len()).ok_or(GfxError::InvalidArgument)
    }

    /// Copies the rectangles `rects` of `frame` (rows `frame_pitch` bytes apart) to the same
    /// places of the screen, which starts at byte `screen_origin` of the bound screen memory with
    /// rows `screen_pitch` bytes apart. Returns when the GPU is done.
    pub fn copy(
        &mut self,
        frame: &[u8],
        frame_pitch: u32,
        (screen_origin, screen_pitch): (u64, u32),
        rects: &[Rect],
    ) -> Result<(), GfxError> {
        let src = Surface {
            va: self.frame_va(frame)?,
            pitch: frame_pitch,
        };
        let dst = Surface {
            va: self.screen.va + screen_origin,
            pitch: screen_pitch,
        };
        if screen_origin >= self.screen.len as u64 {
            return Err(GfxError::InvalidArgument);
        }
        let mut words = Vec::with_capacity(rects.len() * COPY_DWORDS as usize);
        for r in rects {
            let c = copy_command(dst, src, r).ok_or(GfxError::InvalidArgument)?;
            words.extend_from_slice(&c);
        }
        if words.is_empty() {
            return Ok(());
        }
        self.xe.run(&words, TIMEOUT_NS)
    }

    /// Fills the rectangles `rects` of the screen with `color` (for tests and plain backgrounds).
    pub fn fill(
        &mut self,
        (origin, pitch): (u64, u32),
        rects: &[Rect],
        color: u32,
    ) -> Result<(), GfxError> {
        let dst = Surface {
            va: self.screen.va + origin,
            pitch,
        };
        let mut words = Vec::new();
        for r in rects {
            words.extend_from_slice(&fill_command(dst, r, color).ok_or(GfxError::InvalidArgument)?);
        }
        self.xe.run(&words, TIMEOUT_NS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DST: Surface = Surface {
        va: 0x1_0000_0000,
        pitch: 7680,
    };
    const SRC: Surface = Surface {
        va: 0x1_0080_0000,
        pitch: 7680,
    };

    #[test]
    fn a_copy_names_both_surfaces_and_the_rectangle() {
        let c = copy_command(DST, SRC, &Rect::new(10, 20, 30, 40)).unwrap();
        assert_eq!(c[0], 0x5080_0008);
        assert_eq!(c[1], 0x0300_1e00);
        assert_eq!((c[2], c[3]), (20 << 16 | 10, 60 << 16 | 40));
        assert_eq!((c[4], c[5]), (0, 1));
        assert_eq!((c[6], c[7]), (20 << 16 | 10, 7680));
        assert_eq!((c[8], c[9]), (0x0080_0000, 1));
    }

    #[test]
    fn a_fill_carries_color_and_memory_kind() {
        let c = fill_command(DST, &Rect::new(0, 0, 1920, 1080), 0x00ff_8000).unwrap();
        assert_eq!(c[0], 0x5110_0009);
        assert_eq!(c[1], 7679);
        assert_eq!(c[3], 1080 << 16 | 1920);
        assert_eq!((c[6], c[7]), (1 << 31, 0x00ff_8000));
    }

    #[test]
    fn what_the_engine_cannot_take_is_refused() {
        let r = Rect::new(0, 0, 8, 8);
        assert!(copy_command(DST, SRC, &Rect::new(0, 0, 0, 8)).is_none());
        assert!(copy_command(DST, SRC, &Rect::new(0x7ff0, 0, 0x20, 1)).is_none());
        assert!(copy_command(
            Surface {
                va: 0x1_0000_0020,
                ..DST
            },
            SRC,
            &r
        )
        .is_none());
        assert!(copy_command(DST, Surface { pitch: 7682, ..SRC }, &r).is_none());
        assert!(fill_command(
            Surface {
                pitch: 0x1_0000,
                ..DST
            },
            &r,
            0
        )
        .is_none());
    }

    #[test]
    fn bindings_cover_whole_pages() {
        assert_eq!(pages_around(0x1234, 0x10), (0x1000, 0x1000));
        assert_eq!(pages_around(0x1ff0, 0x20), (0x1000, 0x2000));
        let b = Bound {
            start: 0x1000,
            len: 0x2000,
            va: 1 << 32,
        };
        assert_eq!(b.va_of(0x1800, 0x800), Some((1 << 32) + 0x800));
        assert_eq!(b.va_of(0x2800, 0x1000), None);
    }
}
