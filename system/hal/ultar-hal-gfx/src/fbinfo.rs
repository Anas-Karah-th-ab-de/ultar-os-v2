//! What the Ultar kernel tells about its screens beyond fbdev: the modes a monitor offers and its
//! EDID, in `/proc/ultar/anzeige` (`modi=` / `edid=` for `fb0`, `zweiter-modi=` / `zweiter-edid=`
//! for `fb1`). Modes are `<width>x<height>@<refresh in mHz>` separated by spaces, preferred first
//! (refresh 0: not known). Linux has no such file: there a framebuffer keeps its one mode.

use ultar_hal::DisplayMode;

/// The kernel's display report.
pub const INFO_PATH: &str = "/proc/ultar/anzeige";

/// Refresh rate assumed when the kernel does not know it (mHz).
pub const ASSUMED_REFRESH_MHZ: u32 = 60_000;

/// Modes and identification of one screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenInfo {
    /// Modes, preferred first (empty: only the running one is known).
    pub modes: Vec<DisplayMode>,
    /// EDID bytes.
    pub edid: Option<Vec<u8>>,
}

/// The keys of screen `index` (0 = `fb0`, 1 = `fb1`).
fn keys(index: u8) -> Option<(&'static str, &'static str)> {
    match index {
        0 => Some(("modi=", "edid=")),
        1 => Some(("zweiter-modi=", "zweiter-edid=")),
        _ => None,
    }
}

/// Reads screen `index` from the report text.
pub fn parse(text: &str, index: u8) -> ScreenInfo {
    let Some((modes_key, edid_key)) = keys(index) else {
        return ScreenInfo::default();
    };
    let mut info = ScreenInfo::default();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(modes_key) {
            info.modes = rest.split_whitespace().filter_map(mode).collect();
        } else if let Some(rest) = line.strip_prefix(edid_key) {
            info.edid = hex(rest.trim());
        }
    }
    info
}

/// Reads screen `index` from [`INFO_PATH`] (empty when the file is missing: Linux, or a reader
/// outside the machine's own namespace).
pub fn read(index: u8) -> ScreenInfo {
    std::fs::read_to_string(INFO_PATH)
        .map(|t| parse(&t, index))
        .unwrap_or_default()
}

fn mode(word: &str) -> Option<DisplayMode> {
    let (size, rate) = word.split_once('@').unwrap_or((word, "0"));
    let (w, h) = size.split_once('x')?;
    let (width, height): (u32, u32) = (w.parse().ok()?, h.parse().ok()?);
    if width == 0 || height == 0 {
        return None;
    }
    let mhz = match rate.parse().ok()? {
        0 => ASSUMED_REFRESH_MHZ,
        r => r,
    };
    Some(DisplayMode {
        size: ultar_hal::Size::new(width, height),
        refresh_millihertz: mhz,
    })
}

fn hex(s: &str) -> Option<Vec<u8>> {
    if s.is_empty() || !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "anzeige=intel-display 1920x1080\n\
modi=1920x1080@60000 1280x1024@75025 800x600@0\n\
edid=00ffffffffffff00\n\
zweiter=2560x1440\n\
zweiter-modi=2560x1440@59951\n\
zweiter-edid=00ff\n\
intel-display=4 output(s)\n";

    #[test]
    fn the_first_screen_has_its_modes_and_edid() {
        let i = parse(REPORT, 0);
        assert_eq!(
            i.modes,
            vec![
                DisplayMode {
                    size: ultar_hal::Size::new(1920, 1080),
                    refresh_millihertz: 60_000
                },
                DisplayMode {
                    size: ultar_hal::Size::new(1280, 1024),
                    refresh_millihertz: 75_025
                },
                DisplayMode::new(800, 600, 60),
            ]
        );
        assert_eq!(i.edid, Some(vec![0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]));
    }

    #[test]
    fn the_second_screen_has_its_own_lines() {
        let i = parse(REPORT, 1);
        assert_eq!(i.modes.len(), 1);
        assert_eq!(i.modes[0].size, ultar_hal::Size::new(2560, 1440));
        assert_eq!(i.edid, Some(vec![0, 0xff]));
        assert_eq!(parse(REPORT, 2), ScreenInfo::default());
    }

    #[test]
    fn broken_words_are_skipped() {
        let i = parse(
            "modi=1920x1080@x 0x5@0 axb 640x480 1024x768@70000\nedid=0f0\n",
            0,
        );
        assert_eq!(
            i.modes,
            vec![
                DisplayMode::new(640, 480, 60),
                DisplayMode::new(1024, 768, 70)
            ]
        );
        assert_eq!(i.edid, None);
        assert_eq!(parse("edid=zz\n", 0).edid, None);
        assert_eq!(parse("", 0), ScreenInfo::default());
    }
}
