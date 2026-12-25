//! "As background" (part of [`crate::app::ImagesApp`]): the picture as it is shown – turned,
//! cut – becomes the background of the desktop. The app makes plain pixels of it in the size
//! the desktop names and hands them over (`shell.wallpaper`); the file is not named and not
//! needed any more. Where no desktop answers (a phone), the command is not there.

use crate::app::{ImagesApp, Shown};
use crate::change;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{Label, Toast, Tone};

/// Id of the toast about the background.
const TOAST: u32 = 6;

/// The desktop that takes a background (the bus; a test's stand-in).
pub trait WallPort: Send + Sync {
    /// Width and height of a background in pixels; `None`: there is no desktop to take one.
    fn room(&self) -> Option<(u32, u32)>;

    /// The background is `rgb` from now on (red, green, blue, row by row); `false`: it is not.
    fn set(&self, size: (u32, u32), rgb: &[u8]) -> bool;
}

/// What the window keeps for the background.
#[derive(Default)]
pub(crate) struct Wall {
    port: Option<Arc<dyn WallPort>>,
    room: Option<(u32, u32)>,
    asking: Option<Receiver<Option<(u32, u32)>>>,
    setting: Option<Receiver<bool>>,
}

impl Wall {
    /// There is a desktop, and it has the picture before.
    pub fn offered(&self) -> bool {
        self.room.is_some() && self.setting.is_none()
    }
}

/// Runs `work` on a thread of its own (`inline`: here) and gives its answer when it is there.
fn apart<T: Send + 'static>(
    inline: bool,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (tell, answer) = channel();
    let work = move || {
        let _ = tell.send(work());
    };
    if inline {
        work();
    } else {
        std::thread::spawn(work);
    }
    answer
}

impl ImagesApp {
    /// The desktop that takes a background (`None`: no bus). It is asked for its size at once.
    pub fn set_desktop(&mut self, port: Option<Arc<dyn WallPort>>) {
        let asked = port.clone();
        self.tools.wall = Wall {
            asking: asked.map(|p| apart(self.inline_work, move || p.room())),
            port,
            ..Wall::default()
        };
    }

    /// The background is being made or handed over.
    pub fn setting_background(&self) -> bool {
        self.tools.wall.setting.is_some()
    }

    /// Makes the picture the background.
    pub(crate) fn set_background(&mut self) {
        let wall = &self.tools.wall;
        let (Shown::Picture(picture), Some(port), Some(room)) =
            (&self.shown, wall.port.clone(), wall.room)
        else {
            return;
        };
        let (picture, turn) = (picture.clone(), self.view.turn);
        let work = move || port.set(room, &change::background(&picture, turn, room));
        self.tools.wall.setting = Some(apart(self.inline_work, work));
    }

    /// Takes what the desktop answered; `true` when the window changed.
    pub(crate) fn poll_wall(&mut self) -> Result<bool, UiError> {
        let wall = &mut self.tools.wall;
        if let Some(asking) = wall.asking.take() {
            match asking.try_recv() {
                Ok(room) => {
                    wall.room = room;
                    self.rebuild()?;
                    return Ok(true);
                }
                Err(TryRecvError::Empty) => wall.asking = Some(asking),
                Err(TryRecvError::Disconnected) => {}
            }
        }
        let Some(setting) = wall.setting.take() else {
            return Ok(false);
        };
        let done = match setting.try_recv() {
            Err(TryRecvError::Empty) => {
                wall.setting = Some(setting);
                return Ok(false);
            }
            done => done.unwrap_or(false),
        };
        let (tone, key) = if done {
            (Tone::Success, "images.wallpaper.done")
        } else {
            (Tone::Danger, "images.wallpaper.failed")
        };
        self.ui
            .show_toast(Toast::new(TOAST, tone, Label::key(key)))?;
        Ok(true)
    }
}
