//! Several framebuffers as one display backend: `fb0` and every further `fbN` the kernel offers
//! (the Ultar kernel's second monitor is `/dev/fb1`). Display `N` is `/dev/fbN`; each request is
//! passed on to that framebuffer as its display 0.
//!
//! Screens come and go at run time (a monitor plugged in or pulled, the kernel adds or removes
//! `fbN` and sends a uevent): [`Display::poll_events`] looks for them and reports
//! `Connected`/`Disconnected`; a screen whose size changed underneath is reported as both.

use crate::fbdev::FbDev;
use crate::GfxError;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use ultar_hal::{
    Display, DisplayEvent, DisplayId, DisplayInfo, DisplayMode, FrameView, HalError, HalResult,
    Level, Rect, Rotation,
};

/// More framebuffers than this are not looked for.
const MAX_SCREENS: usize = 4;

/// The framebuffers of the machine (`fb0` is always there; the others may come and go).
#[derive(Debug)]
pub struct FbMulti {
    screens: Mutex<Vec<Option<FbDev>>>,
}

fn path(i: usize) -> PathBuf {
    PathBuf::from(format!("/dev/fb{i}"))
}

/// All framebuffers of the machine; `fb0` must open.
pub fn open_all() -> Result<Box<dyn Display>, GfxError> {
    let first = FbDev::open(None)?;
    let mut screens = vec![Some(first)];
    screens.extend((1..MAX_SCREENS).map(|i| FbDev::open(Some(&path(i))).ok()));
    Ok(Box::new(FbMulti {
        screens: Mutex::new(screens),
    }))
}

/// Display 0 of each screen renamed to its place in the list (the first one stays internal).
fn renumber(i: usize, mut d: DisplayInfo) -> DisplayInfo {
    d.id = DisplayId(i as u32);
    d.connector = format!("fb{i}");
    d.internal = i == 0 && d.internal;
    d
}

const OWN: DisplayId = DisplayId(0);

/// What happened to screen `i` between two looks: it was there (`was`), it is there now (`now`),
/// and whether its size stayed (`same`).
pub fn change(i: u32, was: bool, now: bool, same: bool) -> Vec<DisplayEvent> {
    let id = DisplayId(i);
    match (was, now) {
        (false, true) => vec![DisplayEvent::Connected(id)],
        (true, false) => vec![DisplayEvent::Disconnected(id)],
        (true, true) if !same => vec![DisplayEvent::Disconnected(id), DisplayEvent::Connected(id)],
        _ => Vec::new(),
    }
}

impl FbMulti {
    fn with<T>(&self, id: DisplayId, f: impl FnOnce(&FbDev) -> HalResult<T>) -> HalResult<T> {
        let g = self.screens.lock().map_err(|_| HalError::Busy)?;
        match g.get(id.0 as usize) {
            Some(Some(s)) => f(s),
            _ => Err(HalError::NotFound),
        }
    }

    /// Looks at screen `i` again (opened, gone, or reopened with another size).
    fn look(slot: &mut Option<FbDev>, i: usize) -> Vec<DisplayEvent> {
        let fresh = if Path::new(&path(i)).exists() {
            FbDev::open(Some(&path(i))).ok()
        } else {
            None
        };
        let same = match (slot.as_ref(), fresh.as_ref()) {
            (Some(a), Some(b)) => a.geometry() == b.geometry(),
            _ => true,
        };
        let events = change(i as u32, slot.is_some(), fresh.is_some(), same);
        if !events.is_empty() || fresh.is_none() {
            *slot = fresh;
        }
        events
    }
}

impl Display for FbMulti {
    fn displays(&self) -> HalResult<Vec<DisplayInfo>> {
        let g = self.screens.lock().map_err(|_| HalError::Busy)?;
        let mut out = Vec::new();
        for (i, s) in g.iter().enumerate() {
            if let Some(s) = s {
                out.extend(s.displays()?.into_iter().map(|d| renumber(i, d)));
            }
        }
        Ok(out)
    }

    fn modes(&self, id: DisplayId) -> HalResult<Vec<DisplayMode>> {
        self.with(id, |s| s.modes(OWN))
    }

    fn current_mode(&self, id: DisplayId) -> HalResult<DisplayMode> {
        self.with(id, |s| s.current_mode(OWN))
    }

    fn set_mode(&self, id: DisplayId, mode: DisplayMode) -> HalResult<()> {
        self.with(id, |s| s.set_mode(OWN, mode))
    }

    fn set_power(&self, id: DisplayId, on: bool) -> HalResult<()> {
        self.with(id, |s| s.set_power(OWN, on))
    }

    fn present(&self, id: DisplayId, frame: &FrameView<'_>, damage: &[Rect]) -> HalResult<()> {
        self.with(id, |s| s.present(OWN, frame, damage))
    }

    fn brightness(&self, id: DisplayId) -> HalResult<Level> {
        self.with(id, |s| s.brightness(OWN))
    }

    fn set_brightness(&self, id: DisplayId, level: Level) -> HalResult<()> {
        self.with(id, |s| s.set_brightness(OWN, level))
    }

    fn rotation(&self, id: DisplayId) -> HalResult<Rotation> {
        self.with(id, |s| s.rotation(OWN))
    }

    fn set_rotation(&self, id: DisplayId, rotation: Rotation) -> HalResult<()> {
        self.with(id, |s| s.set_rotation(OWN, rotation))
    }

    /// The screens that came, went or changed size since the last call (`fb0` never goes).
    fn poll_events(&self) -> HalResult<Vec<DisplayEvent>> {
        let mut g = self.screens.lock().map_err(|_| HalError::Busy)?;
        let mut events = Vec::new();
        if let Some(Some(first)) = g.first() {
            // the first screen never goes: it stays the same output with another size
            if first.refresh() {
                events.push(DisplayEvent::ModeChanged(DisplayId(0)));
            }
        }
        for (i, slot) in g.iter_mut().enumerate().skip(1) {
            events.extend(Self::look(slot, i));
        }
        Ok(events)
    }

    fn identification(&self, id: DisplayId) -> HalResult<Option<Vec<u8>>> {
        self.with(id, |s| s.identification(OWN))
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
    fn an_unknown_or_gone_screen_is_not_found() {
        let m = FbMulti {
            screens: Mutex::new(vec![None, None]),
        };
        assert_eq!(m.with(DisplayId(0), |_| Ok(())), Err(HalError::NotFound));
        assert_eq!(m.with(DisplayId(7), |_| Ok(())), Err(HalError::NotFound));
        assert_eq!(m.displays().unwrap(), Vec::new());
    }

    #[test]
    fn screens_that_come_go_or_change_are_reported() {
        let id = DisplayId(1);
        assert_eq!(
            change(1, false, true, true),
            vec![DisplayEvent::Connected(id)]
        );
        assert_eq!(
            change(1, true, false, true),
            vec![DisplayEvent::Disconnected(id)]
        );
        assert_eq!(
            change(1, true, true, false),
            vec![DisplayEvent::Disconnected(id), DisplayEvent::Connected(id)]
        );
        assert!(change(1, true, true, true).is_empty());
        assert!(change(1, false, false, true).is_empty());
    }
}
