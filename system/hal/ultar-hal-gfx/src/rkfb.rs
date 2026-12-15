//! Rockchip `rk_fb` output (RK3128/RK312x and other RK SoCs with the Android Linux 3.10 kernel,
//! e.g. the MXQ Pro 4K 5G TV box, board ZQ01F).
//!
//! The kernel's `rk_fb` is a framebuffer, but it only programs the LCDC layer in its own
//! `set_par`, and takes the layer's pixel format from `fb_var_screeninfo.nonstd`, not from the
//! bit depth: the low byte is an Android HAL pixel format, bits 8-19 the x and bits 20-31 the y
//! position of the layer. Before Android's hwcomposer has run, fb0 keeps what the boot loader
//! left for its logo. Measured on the box (11.12.2026, Ultar booted from the recovery
//! partition): `bits_per_pixel` 32 but `line_length` 2560 for 1280 pixels and a YUV layer
//! format - a frame drawn in BGRX came out green.
//!
//! [`setup`] therefore asks once for the full screen in `HAL_PIXEL_FORMAT_BGRA_8888` at position
//! 0,0 with `FB_ACTIVATE_FORCE`, so `set_par` runs even when the values look unchanged; that
//! sets the layer format and stride (`fix.line_length`) and commits them (`cfg_done`). A pan
//! afterwards shows the first frame. Everything else (mapping, drawing, modes) is the plain
//! framebuffer path of [`crate::fbdev`].

use crate::fbdev::{get_fix, get_var, line_length, pan, put_var};
use crate::GfxError;
use std::fs::File;
use std::path::Path;

/// Word of `fb_var_screeninfo.nonstd`.
pub const NONSTD_WORD: usize = 20;
/// Word of `fb_var_screeninfo.activate`.
pub const ACTIVATE_WORD: usize = 21;
/// `FB_ACTIVATE_NOW | FB_ACTIVATE_FORCE`.
pub const FB_ACTIVATE_NOW_FORCE: u32 = 128;
/// Android's `HAL_PIXEL_FORMAT_BGRA_8888`: bytes B, G, R, A per pixel, the order drawn here
/// (`rk_fb_data_fmt` turns it into the LCDC's ARGB888).
pub const HAL_PIXEL_FORMAT_BGRA_8888: u32 = 5;

/// Files that only `rk_fb` puts next to its framebuffers in sysfs.
const MARKERS: [&str; 3] = ["disp_info", "lcdcid", "screen_info"];

/// Whether the framebuffer device `fb` (e.g. `/dev/fb0`) belongs to Rockchip's `rk_fb`.
pub fn is_rk_fb(fb: &Path) -> bool {
    let Some(name) = fb.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    is_rk_fb_in(Path::new("/sys/class/graphics"), name)
}

/// [`is_rk_fb`] with the sysfs class directory given (for tests): one of rk_fb's own files,
/// or the device's driver `rk-fb` / device `rockchip-fb` (names from the box's kernel log).
pub fn is_rk_fb_in(class: &Path, name: &str) -> bool {
    let dir = class.join(name);
    let link_named = |link: &str, want: &str| {
        std::fs::read_link(dir.join(link))
            .ok()
            .and_then(|t| t.file_name().map(|n| n == want))
            .unwrap_or(false)
    };
    MARKERS.iter().any(|m| dir.join(m).exists())
        || link_named("device/driver", "rk-fb")
        || link_named("device", "rockchip-fb")
}

/// The `fb_var_screeninfo` that makes `rk_fb` show the full screen in 32-bit BGRA, from the
/// current one `var`: depth and colour layout, HAL format in `nonstd`, layer at 0,0, no
/// panning, forced activation.
pub fn var_bgra(mut var: [u32; 40]) -> [u32; 40] {
    var[2] = var[2].max(var[0]); // xres_virtual
    var[3] = var[3].max(var[1]); // yres_virtual
    var[4] = 0; // xoffset
    var[5] = 0; // yoffset
    var[6] = 32; // bits_per_pixel
    var[7] = 0; // grayscale
    for (at, offset) in [(8, 16), (11, 8), (14, 0), (17, 24)] {
        var[at] = offset; // red, green, blue, transp: offset, length 8, msb_right 0
        var[at + 1] = 8;
        var[at + 2] = 0;
    }
    var[NONSTD_WORD] = HAL_PIXEL_FORMAT_BGRA_8888; // position 0,0 in the higher bits
    var[ACTIVATE_WORD] = FB_ACTIVATE_NOW_FORCE;
    var
}

/// Whether `rk_fb` took the layer: 32 bits, BGRA, a stride for 32 bits.
pub fn is_set_up(var: &[u32; 40], line_length: u32) -> bool {
    var[6] == 32
        && var[NONSTD_WORD] & 0xff == HAL_PIXEL_FORMAT_BGRA_8888
        && u64::from(line_length) >= u64::from(var[0]) * 4
}

/// Sets fb0's layer up for 32-bit BGRA and shows it (see the module documentation). Fails
/// with `UnsupportedFormat` when the driver does not take it.
pub fn setup(file: &File) -> Result<(), GfxError> {
    let mut var = var_bgra(get_var(file)?);
    put_var(file, &mut var)?;
    let mut now = get_var(file)?;
    if !is_set_up(&now, line_length(&get_fix(file)?)) {
        return Err(GfxError::UnsupportedFormat);
    }
    pan(file, &mut now)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values the box's fb0 had before Ultar set it up.
    fn boot_logo_var() -> [u32; 40] {
        let mut v = [0u32; 40];
        v[0] = 1280;
        v[1] = 720;
        v[2] = 1280;
        v[3] = 720;
        v[6] = 32;
        v[NONSTD_WORD] = 0x10 | (8 << 8); // a YUV format, layer moved
        v
    }

    #[test]
    fn the_box_s_boot_state_is_not_set_up() {
        assert!(!is_set_up(&boot_logo_var(), 2560));
    }

    #[test]
    fn the_request_is_full_screen_bgra_forced() {
        let v = var_bgra(boot_logo_var());
        assert_eq!(v[NONSTD_WORD], HAL_PIXEL_FORMAT_BGRA_8888);
        assert_eq!(v[ACTIVATE_WORD], FB_ACTIVATE_NOW_FORCE);
        assert_eq!((v[6], v[8], v[11], v[14], v[17]), (32, 16, 8, 0, 24));
        assert_eq!((v[2], v[3], v[4], v[5]), (1280, 720, 0, 0));
        // what rk_fb answers after set_par: stride 1280 * 4
        assert!(is_set_up(&v, 5120));
        assert!(!is_set_up(&v, 2560));
    }

    #[test]
    fn rk_fb_is_found_by_its_sysfs_files() {
        let dir = std::env::temp_dir().join(format!("rkfb-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("fb0")).unwrap();
        std::fs::create_dir_all(dir.join("fb1")).unwrap();
        std::fs::write(dir.join("fb0").join("disp_info"), "").unwrap();
        assert!(is_rk_fb_in(&dir, "fb0"));
        assert!(!is_rk_fb_in(&dir, "fb1"));
        std::os::unix::fs::symlink(
            "../../devices/platform/rockchip-fb",
            dir.join("fb1").join("device"),
        )
        .unwrap();
        assert!(is_rk_fb_in(&dir, "fb1"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
