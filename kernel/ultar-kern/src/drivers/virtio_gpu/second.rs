//! What the host changed about its displays while the system runs: the size it wishes for the first one, and a second
//! one – `/dev/fb1` – that comes with a window or a viewer and goes with it.

use super::screen::{bytes_of, Screen};
use super::{Gpu, CHANGED, GPU};
use crate::driver::Result;
use crate::efi::Framebuffer;
use crate::grafik::Zweiter;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

/// What [`look`] has to tell the others when the device is free again.
#[derive(Default)]
struct News {
    /// The first display wishes another size.
    first: Option<(u32, u32)>,
    /// The second one: `add`, `remove` or `change`.
    second: Option<(&'static str, Option<Framebuffer>)>,
}

impl Gpu {
    /// Reads the host's displays and follows them.
    fn follow(&mut self) -> Result<News> {
        let mut news = News::default();
        let shown = self.dev.displays().map_err(|e| alloc::format!("display info: {e}"))?;
        let at = |s: u32| shown.get(s as usize).copied().flatten();
        if let Some(wish) = at(self.first.scanout).filter(|w| *w != self.first.preferred) {
            self.first.preferred = wish;
            let _ = self.first.read_edid(&mut self.dev);
            news.first = Some(wish);
        }
        if let Some(s) = &mut self.second {
            match at(s.scanout) {
                Some(wish) if wish != s.preferred => {
                    s.preferred = wish;
                    let _ = s.read_edid(&mut self.dev);
                    news.second = Some(("change", Some(s.frame_buffer())));
                }
                Some(_) => {}
                None => {
                    if let Err(e) = s.dark(&mut self.dev) {
                        crate::kprintln!("[virtio-gpu] the second display was not switched off: {e}");
                    }
                    self.second = None;
                    news.second = Some(("remove", None));
                }
            }
            return Ok(news);
        }
        let other = (0..self.dev.scanouts).find(|i| *i != self.first.scanout && at(*i).is_some());
        if let Some(scanout) = other {
            let mut s = Box::new(Screen::new(1, scanout, at(scanout)));
            let _ = s.read_edid(&mut self.dev);
            s.memory(&self.dev, bytes_of(s.preferred).max(bytes_of((1920, 1080))))?;
            let mode = s.modes().first().copied().ok_or("no mode fits the picture memory")?;
            s.set_mode(&mut self.dev, mode)?;
            news.second = Some(("add", Some(s.frame_buffer())));
            self.second = Some(s);
        }
        Ok(news)
    }
}

/// From [`super::poll`]: the device said that a display changed (or it is time to ask).
pub(super) fn look() {
    let Some(mut guard) = GPU.try_lock() else { return CHANGED.store(true, Ordering::Release) };
    let Some(gpu) = guard.as_mut() else { return };
    // (at the start and after a restart no event says so)
    let anew = core::mem::take(&mut gpu.anew);
    if !gpu.dev.display_event() && !anew {
        return;
    }
    let news = gpu.follow();
    drop(guard);
    let news = match news {
        Ok(news) => news,
        Err(e) => return crate::kprintln!("[virtio-gpu] second display: {e}"),
    };
    if let Some((w, h)) = news.first {
        crate::kprintln!("[virtio-gpu] display changed: the host wishes {w}x{h}");
        // programs that list the modes (the display service) look again
        let vars = [("DEVNAME", String::from("fb0")), ("MAJOR", String::from("29")), ("MINOR", String::from("0"))];
        crate::devices::events::emit("change", "/devices/virtual/graphics/fb0", "graphics", &vars);
    }
    if let Some((what, fb)) = news.second {
        let size = fb.map(|f| alloc::format!(" {}x{}", f.width, f.height)).unwrap_or_default();
        crate::kprintln!("[virtio-gpu] second display: {what}{size}");
        crate::grafik::zweiter_setzen(fb.map(|f| (f, &SCREEN as &'static dyn Zweiter)));
        crate::grafik::zweiter_ereignis(what);
    }
}

/// The device leaves: `/dev/fb1` goes with it.
pub(super) fn gone() {
    crate::grafik::zweiter_setzen(None);
    crate::grafik::zweiter_ereignis("remove");
}

/// The second display as the display layer sees it.
struct Second;
static SCREEN: Second = Second;

impl Zweiter for Second {
    fn modi(&self) -> Vec<(u32, u32, u32)> {
        let modes = GPU.lock().as_ref().and_then(|g| g.second.as_ref().map(|s| s.modes()));
        modes.unwrap_or_default().into_iter().map(|(w, h)| (w, h, 0)).collect()
    }
    fn edid(&self) -> Option<Vec<u8>> {
        GPU.lock().as_ref()?.second.as_ref()?.edid()
    }
    fn schalten(&self, w: u32, h: u32, _mhz: u32) -> Result<Framebuffer> {
        let mut guard = GPU.lock();
        let gpu = guard.as_mut().ok_or("virtio-gpu is gone")?;
        let s = gpu.second.as_mut().ok_or("no second display")?;
        s.set_mode(&mut gpu.dev, (w, h))?;
        Ok(s.frame_buffer())
    }
}
