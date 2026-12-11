//! Framebuffer output (`fb0`): the display of the Ultar kernel (UEFI GOP /
//! Bochs) and Linux fbdev as a fallback.
//!
//! Frames are written with `pwrite` row by row, only the damaged rows and
//! columns. The Ultar kernel copies each write straight into the visible
//! framebuffer (`eingabe::fb_schreiben`), so there is no page flip and no
//! vertical blank event; the compositor paces frames with its own timer.

use crate::GfxError;
use std::fs::{File, OpenOptions};
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::Mutex;
use ultar_hal::{
    Display, DisplayEvent, DisplayId, DisplayInfo, DisplayMode, FrameView, HalError, HalResult,
    Level, PixelFormat, Rect, Rotation, Size,
};

/// The framebuffer device of the Ultar kernel and of most Linux systems.
pub const DEFAULT_PATH: &str = "/dev/fb0";
/// `FBIOGET_VSCREENINFO`.
const FBIOGET_VSCREENINFO: rustix::ioctl::Opcode = 0x4600;
/// `FBIOGET_FSCREENINFO`.
const FBIOGET_FSCREENINFO: rustix::ioctl::Opcode = 0x4602;
/// `FBIOPUT_VSCREENINFO`.
const FBIOPUT_VSCREENINFO: rustix::ioctl::Opcode = 0x4601;
/// `FBIOBLANK` (argument: the blank level as an integer).
const FBIOBLANK: rustix::ioctl::Opcode = 0x4611;
/// `FBIOPAN_DISPLAY`.
const FBIOPAN_DISPLAY: rustix::ioctl::Opcode = 0x4606;
/// `FB_BLANK_UNBLANK`.
pub const FB_BLANK_UNBLANK: usize = 0;
/// `FB_BLANK_POWERDOWN`.
pub const FB_BLANK_POWERDOWN: usize = 4;
/// Word of `fb_var_screeninfo` (`reserved[0]`) in which the Ultar kernel takes and reports the
/// refresh rate in mHz (Linux leaves it 0).
pub const REFRESH_WORD: usize = 36;
/// Refresh rate reported for a framebuffer without timing information.
const ASSUMED_REFRESH_HZ: u32 = 60;
/// Word of `fb_var_screeninfo.nonstd`.
const NONSTD_WORD: usize = 20;
/// Android's `HAL_PIXEL_FORMAT_BGRA_8888` (bytes B, G, R, A), as rk_fb reads it from `nonstd`.
const HAL_PIXEL_FORMAT_BGRA_8888: u32 = 5;
/// Word of `fb_var_screeninfo.activate`.
const ACTIVATE_WORD: usize = 21;
/// `FB_ACTIVATE_NOW | FB_ACTIVATE_FORCE`: apply now even if the values look unchanged, so the
/// driver runs its `set_par` (rk_fb sets the layer format and the line length only there).
const FB_ACTIVATE_NOW_FORCE: u32 = 128;

/// Geometry of a framebuffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FbGeometry {
    /// Visible width in pixels.
    pub width: u32,
    /// Visible height in pixels.
    pub height: u32,
    /// Bytes from one row to the next.
    pub line_bytes: u32,
    /// Red is in the lowest byte (RGBX) instead of the third (BGRX).
    pub swap_red_blue: bool,
    /// Visible area starts at this byte of the device (panning:
    /// `yoffset * line + xoffset * 4`).
    pub origin: u64,
}

impl FbGeometry {
    /// Reads the geometry from the two `FBIOGET` answers (`var` = 40 words of
    /// `fb_var_screeninfo`, `line_length` from `fb_fix_screeninfo`).
    pub fn from_screeninfo(var: &[u32; 40], line_length: u32) -> Result<FbGeometry, GfxError> {
        let (width, height, bits) = (var[0], var[1], var[6]);
        if bits != 32 {
            return Err(GfxError::UnsupportedFormat);
        }
        if width == 0 || height == 0 || u64::from(line_length) < u64::from(width) * 4 {
            return Err(GfxError::InvalidArgument);
        }
        // var[8] = red offset, var[14] = blue offset.
        let swap_red_blue = match (var[8], var[14]) {
            (16, 0) => false,
            (0, 16) => true,
            _ => return Err(GfxError::UnsupportedFormat),
        };
        Ok(FbGeometry {
            width,
            height,
            line_bytes: line_length,
            swap_red_blue,
            origin: u64::from(var[5]) * u64::from(line_length) + u64::from(var[4]) * 4,
        })
    }
}

/// A framebuffer display (always one output, id 0). On the Ultar kernel it also lists the
/// monitor's modes and switches between them (`FBIOPUT_VSCREENINFO`, see [`crate::fbinfo`]).
#[derive(Debug)]
pub struct FbDev {
    file: File,
    /// Screen number (`fbN`), for the kernel's report.
    index: u8,
    state: Mutex<FbState>,
    scratch: Mutex<Vec<u8>>,
    /// Frames through the GPU's copy engine where possible.
    gpu: Mutex<crate::fbgpu::GpuPath>,
}

/// What changes with a mode switch.
#[derive(Clone, Copy, Debug)]
struct FbState {
    geometry: FbGeometry,
    /// Refresh rate in mHz (0: not known).
    refresh_mhz: u32,
}

/// The screen number of a device path (`/dev/fb1` = 1; 0 when there is none).
fn index_of(path: &Path) -> u8 {
    path.to_str()
        .and_then(|p| p.strip_prefix("/dev/fb"))
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// `line_length` from `fb_fix_screeninfo`: it follows `smem_start` (an unsigned long) and five
/// 32/16-bit fields: offset 48 on 64-bit targets, 44 on 32-bit ones.
pub fn line_length(fix: &[u8; 80]) -> u32 {
    let at = if cfg!(target_pointer_width = "64") {
        48
    } else {
        44
    };
    u32::from_ne_bytes([fix[at], fix[at + 1], fix[at + 2], fix[at + 3]])
}

/// The variable screen information (`FBIOGET_VSCREENINFO`, 40 words).
pub fn get_var(file: &File) -> Result<[u32; 40], GfxError> {
    let mut var = [0u32; 40];
    // SAFETY: FBIOGET_VSCREENINFO writes a `struct fb_var_screeninfo`
    // (160 bytes = 40 u32) into the pointer of the `Updater`.
    unsafe {
        rustix::ioctl::ioctl(
            file,
            rustix::ioctl::Updater::<FBIOGET_VSCREENINFO, [u32; 40]>::new(&mut var),
        )
    }?;
    Ok(var)
}

/// The fixed screen information (`FBIOGET_FSCREENINFO`, 80 bytes on 64-bit targets);
/// [`line_length`] reads the bytes per line from it.
pub fn get_fix(file: &File) -> Result<[u8; 80], GfxError> {
    let mut fix = [0u8; 80];
    // SAFETY: FBIOGET_FSCREENINFO writes a `struct fb_fix_screeninfo`
    // (80 bytes on 64-bit targets) into the pointer of the `Updater`.
    unsafe {
        rustix::ioctl::ioctl(
            file,
            rustix::ioctl::Updater::<FBIOGET_FSCREENINFO, [u8; 80]>::new(&mut fix),
        )
    }?;
    Ok(fix)
}

/// `FBIOBLANK` with `level` (`FB_BLANK_UNBLANK`, `FB_BLANK_POWERDOWN`, …).
pub fn blank(file: &File, level: usize) -> Result<(), GfxError> {
    // SAFETY: FBIOBLANK takes the blank level as an integer argument, no memory.
    unsafe {
        rustix::ioctl::ioctl(
            file,
            rustix::ioctl::IntegerSetter::<FBIOBLANK>::new_usize(level),
        )
    }?;
    Ok(())
}

/// `FBIOPAN_DISPLAY` to the offsets in `var` (a `fb_var_screeninfo` as [`get_var`] returns it);
/// drivers that only show a frame on request (Exynos DECON) show the framebuffer again.
pub fn pan(file: &File, var: &mut [u32; 40]) -> Result<(), GfxError> {
    // SAFETY: FBIOPAN_DISPLAY reads a `struct fb_var_screeninfo` (160 bytes = 40 u32) from the
    // pointer of the `Updater` and may write it back; it holds no pointers.
    unsafe {
        rustix::ioctl::ioctl(
            file,
            rustix::ioctl::Updater::<FBIOPAN_DISPLAY, [u32; 40]>::new(var),
        )
    }?;
    Ok(())
}

/// Geometry and refresh rate as the kernel reports them now.
fn read_state(file: &File) -> Result<FbState, GfxError> {
    let var = get_var(file)?;
    let fix = get_fix(file)?;
    Ok(FbState {
        geometry: FbGeometry::from_screeninfo(&var, usable_line_length(&var, line_length(&fix)))?,
        refresh_mhz: var[REFRESH_WORD],
    })
}

/// `FBIOPUT_VSCREENINFO` with `var` (written back with what the driver set).
pub fn put_var(file: &File, var: &mut [u32; 40]) -> Result<(), GfxError> {
    // SAFETY: FBIOPUT_VSCREENINFO reads a `struct fb_var_screeninfo` (160 bytes = 40 u32) from
    // the pointer of the `Updater` and writes the mode set back into it; it holds no pointers.
    unsafe {
        rustix::ioctl::ioctl(
            file,
            rustix::ioctl::Updater::<FBIOPUT_VSCREENINFO, [u32; 40]>::new(var),
        )
    }?;
    Ok(())
}

/// The bytes per line to draw with. Rockchip rk_fb on Linux 3.10 keeps the 16-bit line length
/// (1280 px -> 2560 bytes) in `fb_fix_screeninfo` after switching to 32 bits per pixel; the
/// layer itself then uses the virtual width times 4, which is taken instead.
pub fn usable_line_length(var: &[u32; 40], line_length: u32) -> u32 {
    let (width, virtual_width, bits) = (var[0], var[2], var[6]);
    if bits == 32 && u64::from(line_length) < u64::from(width) * 4 {
        virtual_width.max(width).saturating_mul(4)
    } else {
        line_length
    }
}

/// Whether the screen must first be asked for 32-bit BGRX: another depth, no usable colour
/// layout, or a line length too short for 32 bits (the driver has not set the layer up yet).
pub fn needs_setup(var: &[u32; 40], line_length: u32) -> bool {
    u64::from(line_length) < u64::from(var[0]) * 4
        || FbGeometry::from_screeninfo(var, line_length).is_err()
}

/// The `fb_var_screeninfo` `var` asking for 32 bits per pixel in BGRX order (red from bit 16,
/// green from 8, blue from 0, the top byte unused as alpha), size and offsets unchanged.
pub fn var_xrgb8888(mut var: [u32; 40]) -> [u32; 40] {
    var[6] = 32; // bits_per_pixel
    var[7] = 0; // grayscale
    for (at, offset) in [(8, 16), (11, 8), (14, 0), (17, 24)] {
        var[at] = offset; // red, green, blue, transp: offset, length 8, msb_right 0
        var[at + 1] = 8;
        var[at + 2] = 0;
    }
    // rk_fb takes the layer format from the low byte of `nonstd` (Android HAL pixel format; the
    // higher bits are the layer position) and leaves a YUV format from the boot logo otherwise:
    // the screen came out green. 5 = HAL_PIXEL_FORMAT_BGRA_8888, the byte order drawn here.
    var[NONSTD_WORD] = HAL_PIXEL_FORMAT_BGRA_8888;
    var[ACTIVATE_WORD] = FB_ACTIVATE_NOW_FORCE;
    var
}

/// The `fb_var_screeninfo` asking for `mode`, from the current one `var`.
pub fn var_for(mut var: [u32; 40], mode: DisplayMode) -> [u32; 40] {
    var[0] = mode.size.width;
    var[1] = mode.size.height;
    var[2] = mode.size.width;
    var[3] = mode.size.height;
    var[4] = 0;
    var[5] = 0;
    var[REFRESH_WORD] = mode.refresh_millihertz;
    var
}

/// Whether `mode` is the one running (`now`, refresh `now_mhz`; 0 = not known).
fn is_running(mode: DisplayMode, now: Size, now_mhz: u32) -> bool {
    mode.size == now && (now_mhz == 0 || mode.refresh_millihertz.abs_diff(now_mhz) < 50)
}

impl FbDev {
    /// Opens a framebuffer device; `None` means [`DEFAULT_PATH`].
    pub fn open(path: Option<&Path>) -> Result<FbDev, GfxError> {
        let path = path.unwrap_or(Path::new(DEFAULT_PATH));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => GfxError::NoDevice,
                _ => GfxError::from(e),
            })?;
        // A driver that starts with 16 or 24 bits per pixel, reports no colour layout, or 32 bits
        // with the 16-bit line length (Rockchip rk_fb on Linux 3.10 before Android's
        // hwcomposer set it up; the screen still shows the boot logo): ask once for 32 bits in
        // BGRX order and take what it answers.
        let var = get_var(&file)?;
        if needs_setup(&var, line_length(&get_fix(&file)?)) {
            put_var(&file, &mut var_xrgb8888(var))?;
        }
        let state = read_state(&file)?;
        Ok(FbDev {
            file,
            index: index_of(path),
            state: Mutex::new(state),
            scratch: Mutex::new(Vec::new()),
            gpu: Mutex::new(Default::default()),
        })
    }

    /// The geometry in use.
    pub fn geometry(&self) -> FbGeometry {
        self.state().geometry
    }

    fn state(&self) -> FbState {
        match self.state.lock() {
            Ok(s) => *s,
            Err(poisoned) => *poisoned.into_inner(),
        }
    }

    fn mode(&self) -> DisplayMode {
        let st = self.state();
        let mhz = match st.refresh_mhz {
            0 => ASSUMED_REFRESH_HZ * 1000,
            r => r,
        };
        DisplayMode {
            size: Size::new(st.geometry.width, st.geometry.height),
            refresh_millihertz: mhz,
        }
    }

    fn check(&self, id: DisplayId) -> HalResult<()> {
        if id.0 == 0 {
            Ok(())
        } else {
            Err(HalError::NotFound)
        }
    }

    /// Asks the kernel for `mode` and takes the geometry it answers with.
    fn switch(&self, mode: DisplayMode) -> HalResult<()> {
        // the kernel replaces the screen only while nobody maps it
        if let Ok(mut g) = self.gpu.lock() {
            g.reset();
        }
        let mut var = var_for(get_var(&self.file)?, mode);
        // SAFETY: FBIOPUT_VSCREENINFO reads a `struct fb_var_screeninfo` (160 bytes) from
        // the pointer of the `Updater` and writes the mode set back into it.
        unsafe {
            rustix::ioctl::ioctl(
                &self.file,
                rustix::ioctl::Updater::<FBIOPUT_VSCREENINFO, [u32; 40]>::new(&mut var),
            )
        }
        .map_err(|_| HalError::NotSupported)?;
        let st = read_state(&self.file)?;
        if let Ok(mut s) = self.state.lock() {
            *s = st;
        }
        if st.geometry.width == mode.size.width && st.geometry.height == mode.size.height {
            Ok(())
        } else {
            Err(HalError::NotSupported)
        }
    }
}

/// Copies the damaged rows of `frame` into a framebuffer laid out as
/// `geometry` through `write_at(offset, bytes)`. Shared by the device and
/// the tests.
pub fn write_damage(
    geometry: &FbGeometry,
    frame: &FrameView<'_>,
    damage: &[Rect],
    scratch: &mut Vec<u8>,
    mut write_at: impl FnMut(u64, &[u8]) -> std::io::Result<()>,
) -> Result<(), GfxError> {
    let screen = Size::new(
        geometry.width.min(frame.size().width),
        geometry.height.min(frame.size().height),
    );
    let whole = [Rect::from_size(screen)];
    let rects = if damage.is_empty() {
        &whole[..]
    } else {
        damage
    };
    for rect in rects {
        let Some(area) = rect.clipped_to(screen) else {
            continue;
        };
        let (x, width) = (area.x as usize, area.width as usize);
        for row in area.y as usize..area.y as usize + area.height as usize {
            let start = row * frame.stride() as usize + x * 4;
            let source = frame
                .data()
                .get(start..start + width * 4)
                .ok_or(GfxError::InvalidArgument)?;
            let bytes = if geometry.swap_red_blue {
                scratch.clear();
                scratch.extend_from_slice(source);
                for px in scratch.chunks_exact_mut(4) {
                    px.swap(0, 2);
                }
                &scratch[..]
            } else {
                source
            };
            let offset =
                geometry.origin + row as u64 * u64::from(geometry.line_bytes) + x as u64 * 4;
            write_at(offset, bytes)?;
        }
    }
    Ok(())
}

impl Display for FbDev {
    fn displays(&self) -> HalResult<Vec<DisplayInfo>> {
        Ok(vec![DisplayInfo {
            id: DisplayId(0),
            connector: "fb0".into(),
            internal: true,
            physical_mm: Size::new(0, 0),
            preferred_mode: self.mode(),
        }])
    }

    fn modes(&self, id: DisplayId) -> HalResult<Vec<DisplayMode>> {
        self.check(id)?;
        let listed = crate::fbinfo::read(self.index).modes;
        let now = self.mode();
        Ok(if listed.is_empty() { vec![now] } else { listed })
    }

    fn current_mode(&self, id: DisplayId) -> HalResult<DisplayMode> {
        self.check(id)?;
        Ok(self.mode())
    }

    fn set_mode(&self, id: DisplayId, mode: DisplayMode) -> HalResult<()> {
        self.check(id)?;
        let st = self.state();
        let now = Size::new(st.geometry.width, st.geometry.height);
        if is_running(mode, now, st.refresh_mhz) {
            return Ok(());
        }
        self.switch(mode)
    }

    fn set_power(&self, id: DisplayId, on: bool) -> HalResult<()> {
        self.check(id)?;
        let level = if on {
            FB_BLANK_UNBLANK
        } else {
            FB_BLANK_POWERDOWN
        };
        blank(&self.file, level).map_err(|_| HalError::NotSupported)
    }

    fn present(&self, id: DisplayId, frame: &FrameView<'_>, damage: &[Rect]) -> HalResult<()> {
        self.check(id)?;
        if !matches!(
            frame.format(),
            PixelFormat::Xrgb8888 | PixelFormat::Argb8888
        ) {
            return Err(HalError::NotSupported);
        }
        let geometry = self.state().geometry;
        let mut gpu = self.gpu.lock().map_err(|_| HalError::Busy)?;
        if gpu.present(&self.file, &geometry, frame, damage) {
            return Ok(());
        }
        drop(gpu);
        let mut scratch = self.scratch.lock().map_err(|_| HalError::Busy)?;
        write_damage(&geometry, frame, damage, &mut scratch, |offset, bytes| {
            self.file.write_all_at(bytes, offset)
        })?;
        Ok(())
    }

    fn brightness(&self, _id: DisplayId) -> HalResult<Level> {
        Err(HalError::NotSupported)
    }

    fn set_brightness(&self, _id: DisplayId, _level: Level) -> HalResult<()> {
        Err(HalError::NotSupported)
    }

    fn rotation(&self, id: DisplayId) -> HalResult<Rotation> {
        self.check(id)?;
        Ok(Rotation::default())
    }

    fn set_rotation(&self, _id: DisplayId, _rotation: Rotation) -> HalResult<()> {
        Err(HalError::NotSupported)
    }

    fn poll_events(&self) -> HalResult<Vec<DisplayEvent>> {
        Ok(Vec::new())
    }

    fn identification(&self, id: DisplayId) -> HalResult<Option<Vec<u8>>> {
        self.check(id)?;
        Ok(crate::fbinfo::read(self.index).edid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(width: u32, height: u32, red: u32, blue: u32) -> [u32; 40] {
        let mut v = [0u32; 40];
        v[0] = width;
        v[1] = height;
        v[6] = 32;
        v[8] = red;
        v[14] = blue;
        v
    }

    #[test]
    fn a_16_bit_screen_is_asked_for_bgrx() {
        let mut v = var(1280, 720, 11, 0);
        v[6] = 16;
        v[4] = 3;
        let asked = var_xrgb8888(v);
        let g = FbGeometry::from_screeninfo(&asked, 1280 * 4).unwrap();
        assert_eq!((g.width, g.height, g.swap_red_blue), (1280, 720, false));
        assert_eq!((asked[17], asked[18], asked[4]), (24, 8, 3));
        assert_eq!(asked[ACTIVATE_WORD], FB_ACTIVATE_NOW_FORCE);
        assert_eq!(asked[NONSTD_WORD], HAL_PIXEL_FORMAT_BGRA_8888);
        // a driver that reports no layout at all is refused until it was asked
        assert!(FbGeometry::from_screeninfo(&var(1280, 720, 0, 0), 1280 * 4).is_err());
    }

    #[test]
    fn a_stale_16_bit_line_length_is_replaced() {
        // the RK3128 box: 32 bits per pixel, fix.line_length still 2560
        let v = var(1280, 720, 16, 0);
        assert_eq!(usable_line_length(&v, 2560), 5120);
        assert_eq!(usable_line_length(&v, 5120), 5120);
        assert_eq!(usable_line_length(&v, 5632), 5632);
        let mut v16 = v;
        v16[6] = 16;
        assert_eq!(usable_line_length(&v16, 2560), 2560);
        assert!(needs_setup(&v, 2560));
        assert!(needs_setup(&v16, 5120));
        assert!(!needs_setup(&v, 5120));
    }

    #[test]
    fn geometry_is_validated() {
        let g = FbGeometry::from_screeninfo(&var(4, 2, 16, 0), 32).unwrap();
        assert!(!g.swap_red_blue);
        assert_eq!(g.origin, 0);
        let mut panned = var(4, 2, 16, 0);
        panned[4] = 2;
        panned[5] = 3;
        assert_eq!(
            FbGeometry::from_screeninfo(&panned, 32).unwrap().origin,
            3 * 32 + 8
        );
        assert!(
            FbGeometry::from_screeninfo(&var(4, 2, 0, 16), 16)
                .unwrap()
                .swap_red_blue
        );
        let mut bits16 = var(4, 2, 16, 0);
        bits16[6] = 16;
        assert_eq!(
            FbGeometry::from_screeninfo(&bits16, 32),
            Err(GfxError::UnsupportedFormat)
        );
        assert_eq!(
            FbGeometry::from_screeninfo(&var(4, 2, 8, 0), 32),
            Err(GfxError::UnsupportedFormat)
        );
        assert_eq!(
            FbGeometry::from_screeninfo(&var(4, 2, 16, 0), 8),
            Err(GfxError::InvalidArgument)
        );
        assert_eq!(
            FbGeometry::from_screeninfo(&var(0, 2, 16, 0), 32),
            Err(GfxError::InvalidArgument)
        );
    }

    #[test]
    fn only_damaged_rows_are_written_with_channel_swap() {
        let geometry = FbGeometry {
            width: 4,
            height: 3,
            line_bytes: 20,
            swap_red_blue: true,
            origin: 0,
        };
        let pixels: Vec<u8> = (0..48).collect();
        let frame = FrameView::new(Size::new(4, 3), 16, PixelFormat::Xrgb8888, &pixels).unwrap();
        let mut screen = [0u8; 60];
        let mut scratch = Vec::new();
        write_damage(
            &geometry,
            &frame,
            &[Rect::new(1, 1, 2, 1), Rect::new(10, 10, 1, 1)],
            &mut scratch,
            |offset, bytes| {
                let o = offset as usize;
                screen[o..o + bytes.len()].copy_from_slice(bytes);
                Ok(())
            },
        )
        .unwrap();
        // Row 1, pixels 1 and 2: source bytes 20..28, red and blue swapped.
        assert_eq!(&screen[24..32], &[22, 21, 20, 23, 26, 25, 24, 27]);
        assert!(screen[..24].iter().all(|&b| b == 0));
        assert!(screen[32..].iter().all(|&b| b == 0));
        // Empty damage = everything.
        let mut writes = 0;
        write_damage(&geometry, &frame, &[], &mut scratch, |_, _| {
            writes += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(writes, 3);
    }

    #[test]
    fn a_switch_asks_for_size_and_refresh_from_the_origin() {
        let mut now = var(1920, 1080, 16, 0);
        now[4] = 8;
        now[5] = 2;
        now[REFRESH_WORD] = 60_000;
        let v = var_for(now, DisplayMode::new(1280, 1024, 75));
        assert_eq!(&v[..6], &[1280, 1024, 1280, 1024, 0, 0]);
        assert_eq!(v[6], 32, "pixel format kept");
        assert_eq!(v[8], 16);
        assert_eq!(v[REFRESH_WORD], 75_000);
    }

    #[test]
    fn the_running_mode_is_not_switched_again() {
        let fhd = Size::new(1920, 1080);
        assert!(is_running(DisplayMode::new(1920, 1080, 60), fhd, 60_000));
        assert!(is_running(DisplayMode::new(1920, 1080, 60), fhd, 0));
        assert!(!is_running(DisplayMode::new(1920, 1080, 75), fhd, 60_000));
        assert!(!is_running(DisplayMode::new(1280, 720, 60), fhd, 60_000));
    }

    #[test]
    fn the_screen_number_comes_from_the_path() {
        assert_eq!(index_of(Path::new("/dev/fb0")), 0);
        assert_eq!(index_of(Path::new("/dev/fb1")), 1);
        assert_eq!(index_of(Path::new("/tmp/fake")), 0);
    }

    #[test]
    fn missing_device_is_reported() {
        let missing = Path::new("/dev/ultar-no-such-fb");
        assert_eq!(FbDev::open(Some(missing)).err(), Some(GfxError::NoDevice));
    }

    #[test]
    fn the_screen_calls_fail_cleanly_on_a_regular_file() {
        let path = std::env::temp_dir().join(format!("hal-fbcalls-{}", std::process::id()));
        std::fs::write(&path, b"").unwrap();
        let file = File::open(&path).unwrap();
        let enotty = Some(GfxError::Sys(25));
        assert_eq!(get_var(&file).err(), enotty);
        assert_eq!(get_fix(&file).err(), enotty);
        assert_eq!(blank(&file, FB_BLANK_UNBLANK).err(), enotty);
        assert_eq!(pan(&file, &mut [0; 40]).err(), enotty);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_line_length_sits_behind_smem_start() {
        // 16 bytes id, `smem_start` (8 bytes on 64-bit targets, 4 on 32-bit ones), five u32,
        // three u16 and the padding to the next u32.
        #[cfg(target_pointer_width = "64")]
        let at = 48;
        #[cfg(target_pointer_width = "32")]
        let at = 44;
        let mut fix = [0u8; 80];
        fix[at..at + 4].copy_from_slice(&4320u32.to_ne_bytes());
        assert_eq!(line_length(&fix), 4320);
    }
}
