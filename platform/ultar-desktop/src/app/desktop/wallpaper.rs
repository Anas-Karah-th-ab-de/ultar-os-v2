//! `shell.wallpaper` (OFFEN-PLAN 9.12): the picture viewer hands over a background for the
//! person in front. It is read and kept on a thread of its own; then it is shown, the setting
//! `appearance.wallpaper.mode` says so, and the viewer gets its answer.

use super::DesktopApp;
use crate::app::{primary, AppError};
use crate::model::wallpaper::Picture;
use crate::ports::SettingsPort;
use std::fs::File;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::shell_wallpaper::{Wallpaper, WallpaperReply, WallpaperRoomReply};
use ultar_bus::IncomingRequest;

/// The setting that names the kind of background.
pub const MODE: &str = "appearance.wallpaper.mode";
/// Its value for the person's own picture.
pub const OWN: &str = "custom";

/// The picture being read, and who waits for it.
pub(super) type Incoming = (IncomingRequest, Receiver<Option<Picture>>);

fn answer(request: IncomingRequest, kept: bool) {
    let _ = request.reply(&WallpaperReply { kept });
}

impl DesktopApp {
    /// The main screen's pixels.
    pub(super) fn screen_pixels(&self) -> (u32, u32) {
        let main = primary(self.host.client.outputs());
        main.map_or((1280, 800), |o| (o.width.max(1), o.height.max(1)))
    }

    /// Somebody asked how large a background may be.
    pub(super) fn say_wallpaper_room(&self, request: IncomingRequest) {
        let (width, height) = self.screen_pixels();
        let _ = request.reply(&WallpaperRoomReply::of(width, height));
    }

    /// Somebody hands over a background: one at a time.
    pub(super) fn take_wallpaper(&mut self, mut request: IncomingRequest, size: Wallpaper) {
        let mut fds = request.take_fds();
        let (Some(pixels), true, None) = (fds.pop(), fds.is_empty(), &self.side.incoming) else {
            return answer(request, false);
        };
        let (dir, user) = (self.history_dir.clone(), self.shell.user.clone());
        let (tell, read) = channel();
        let work = move || {
            let picture = Picture::receive(size, File::from(pixels));
            // (what cannot be kept would be gone after the next start: it is not taken at all)
            let _ = tell.send(picture.filter(|p| p.keep(dir.as_deref(), &user)));
        };
        let thread = std::thread::Builder::new().name("wallpaper".into());
        if thread.spawn(work).is_err() {
            return answer(request, false);
        }
        self.side.incoming = Some((request, read));
    }

    /// Shows the background that was read.
    pub(super) fn finish_wallpaper(&mut self) -> Result<(), AppError> {
        let Some((request, read)) = self.side.incoming.take() else {
            return Ok(());
        };
        let picture = match read.try_recv() {
            Ok(picture) => picture,
            Err(TryRecvError::Empty) => {
                self.side.incoming = Some((request, read));
                return Ok(());
            }
            Err(TryRecvError::Disconnected) => None,
        };
        let kept = picture.is_some();
        if let Some(picture) = picture {
            let d = &mut self.shell.d;
            d.places.wallpaper = Some(Arc::new(picture));
            d.places.wallpapers += 1;
            d.prefs.own_wallpaper = true;
            if let Some(link) = &self.link {
                let _ = link.ports.set(MODE, SettingValue::Text(OWN.into()));
            }
            self.sync_background()?;
        }
        answer(request, kept);
        Ok(())
    }
}
