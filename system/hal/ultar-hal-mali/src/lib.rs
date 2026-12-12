//! Ultar's own user-space driver for the Mali-400 MP2 of the TV box (RK3128). The box's kernel
//! (Linux 3.10, vendor Mali Utgard r7p0) has no DRM and no lima, and ARM's libmali builds for
//! it are broken (docs/integration/tv-box-rk3128.md). This crate speaks the vendor kernel
//! interface directly and presents the Lima DRM interface on top, so Mesa's lima driver – the
//! OpenGL ES 2 implementation with its shader compilers – drives the chip:
//!
//! - [`uk`]: the vendor interface (UK API 900), layouts checked at compile time;
//! - [`lima`]: the Lima/DRM interface Mesa speaks;
//! - [`emu`]: buffers, jobs with their ordering, waits and sync objects (chip-independent);
//! - [`translate`]: Lima job frames into vendor jobs;
//! - [`device`]: the real `/dev/mali` session;
//! - [`drm`]: request decoding; `preload` (feature): the interposer that makes a render node.

pub mod device;
pub mod drm;
pub mod emu;
pub mod lima;
pub mod translate;
pub mod uk;
pub mod vaspace;

#[cfg(feature = "preload")]
mod preload;
