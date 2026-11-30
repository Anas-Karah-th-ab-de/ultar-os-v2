//! Several framebuffers as one display backend: `fb0` and every further `fbN` the kernel offers
//! (the Ultar kernel's second monitor is `/dev/fb1`). Display `N` is `/dev/fbN`; each request is
//! passed on to that framebuffer as its display 0.

use crate::fbdev::FbDev;
use crate::GfxError;
use std::path::PathBuf;
use ultar_hal::{
    Display, DisplayEvent, DisplayId, DisplayInfo, DisplayMode, FrameView, HalError, HalResult,
    Level, Rect, Rotation,
};

/// More framebuffers than this are not looked for.
const MAX_SCREENS: u8 = 4;

/// The framebuffers of the machine.
#[derive(Debug)]
pub struct FbMulti {
    screens: Vec<FbDev>,
}

/// `fb0` alone when it is the only framebuffer, else all of them (`fb0` must open; the others
/// are looked for in order and the search stops at the first missing one).
pub fn open_all() -> Result<Box<dyn Display>, GfxError> {
    let first = FbDev::open(None)?;
    let more: Vec<FbDev> = (1..MAX_SCREENS)
        .map(|i| FbDev::open(Some(&PathBuf::from(format!("/dev/fb{i}")))))
        .take_while(Result::is_ok)
        .filter_map(Result::ok)
        .collect();
    if more.is_empty() {
        return Ok(Box::new(first));
    }
    let mut screens = vec![first];
    screens.extend(more);
    Ok(Box::new(FbMulti { screens }))
}

impl FbMulti {
    fn screen(&self, id: DisplayId) -> HalResult<&FbDev> {
        self.screens.get(id.0 as usize).ok_or(HalError::NotFound)
    }
}

/// Display 0 of each screen renamed to its place in the list (the first one stays internal).
fn renumber(i: usize, mut d: DisplayInfo) -> DisplayInfo {
    d.id = DisplayId(i as u32);
    d.connector = format!("fb{i}");
    d.internal = i == 0 && d.internal;
    d
}

const OWN: DisplayId = DisplayId(0);

impl Display for FbMulti {
    fn displays(&self) -> HalResult<Vec<DisplayInfo>> {
        let mut out = Vec::new();
        for (i, s) in self.screens.iter().enumerate() {
            out.extend(s.displays()?.into_iter().map(|d| renumber(i, d)));
        }
        Ok(out)
    }

    fn modes(&self, id: DisplayId) -> HalResult<Vec<DisplayMode>> {
        self.screen(id)?.modes(OWN)
    }

    fn current_mode(&self, id: DisplayId) -> HalResult<DisplayMode> {
        self.screen(id)?.current_mode(OWN)
    }

    fn set_mode(&self, id: DisplayId, mode: DisplayMode) -> HalResult<()> {
        self.screen(id)?.set_mode(OWN, mode)
    }

    fn present(&self, id: DisplayId, frame: &FrameView<'_>, damage: &[Rect]) -> HalResult<()> {
        self.screen(id)?.present(OWN, frame, damage)
    }

    fn brightness(&self, id: DisplayId) -> HalResult<Level> {
        self.screen(id)?.brightness(OWN)
    }

    fn set_brightness(&self, id: DisplayId, level: Level) -> HalResult<()> {
        self.screen(id)?.set_brightness(OWN, level)
    }

    fn rotation(&self, id: DisplayId) -> HalResult<Rotation> {
        self.screen(id)?.rotation(OWN)
    }

    fn set_rotation(&self, id: DisplayId, rotation: Rotation) -> HalResult<()> {
        self.screen(id)?.set_rotation(OWN, rotation)
    }

    fn poll_events(&self) -> HalResult<Vec<DisplayEvent>> {
        Ok(Vec::new())
    }

    fn identification(&self, id: DisplayId) -> HalResult<Option<Vec<u8>>> {
        self.screen(id)?.identification(OWN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_hal::Size;

    fn info(internal: bool) -> DisplayInfo {
        DisplayInfo {
            id: DisplayId(0),
            connector: "fb0".into(),
            internal,
            physical_mm: Size::new(0, 0),
            preferred_mode: DisplayMode::new(1920, 1080, 60),
        }
    }

    #[test]
    fn further_screens_get_their_own_number_and_are_external() {
        let a = renumber(0, info(true));
        assert_eq!(
            (a.id, a.connector.as_str(), a.internal),
            (DisplayId(0), "fb0", true)
        );
        let b = renumber(1, info(true));
        assert_eq!(
            (b.id, b.connector.as_str(), b.internal),
            (DisplayId(1), "fb1", false)
        );
        assert_eq!(b.preferred_mode, DisplayMode::new(1920, 1080, 60));
    }

    #[test]
    fn an_unknown_screen_is_not_found() {
        let m = FbMulti {
            screens: Vec::new(),
        };
        assert_eq!(m.screen(DisplayId(0)).err(), Some(HalError::NotFound));
        assert_eq!(m.displays().unwrap(), Vec::new());
    }
}
