//! Captures in progress: the frame of an output (the person's screenshot, the helper's look,
//! the whole screen for another device) or the picture of one window for another device
//! (`Request::CaptureWindow`). They pause while the session is locked.

use super::{ClientId, State, SurfaceKey};
use crate::pixels::{self, Image};
use ultar_surface::proto::{ErrorCode, Event, OutputId, Rights, Role, MAX_CHUNK};

/// What a client is being sent, and how far it is.
#[derive(Clone, Debug)]
pub struct CaptureJob {
    /// What it sees.
    pub what: Captured,
    /// The next row.
    pub row: u32,
}

/// What a capture shows.
#[derive(Clone, Debug)]
pub enum Captured {
    /// The frame of an output.
    Output {
        /// Which.
        output: OutputId,
        /// The helper's: what is not its to see comes black (`capture_mask.rs`).
        masked: bool,
    },
    /// A window's picture, taken when its first row is sent.
    Window {
        /// Id of the window.
        window: u32,
        /// The picture.
        picture: Option<Image>,
    },
}

/// Rows of a picture `width` pixels wide that fit one message.
pub fn rows_per_piece(width: u32) -> u32 {
    (MAX_CHUNK / (width.max(1) as usize * 4)).max(1) as u32
}

impl State {
    /// `Capture`: the client gets the frame of `output` (needs the capture right).
    pub(super) fn capture(
        &mut self,
        client: ClientId,
        output: OutputId,
        masked: bool,
    ) -> Result<(), ErrorCode> {
        self.require(client, Rights::CAPTURE)?;
        if self.layout.get(output).is_none() {
            return Err(ErrorCode::UnknownObject);
        }
        self.begin_capture(client, Captured::Output { output, masked });
        self.shows(client, super::Shown::Screen(output));
        Ok(())
    }

    /// `CaptureWindow`: one window for another device (needs the right for its viewer).
    pub(super) fn capture_window(
        &mut self,
        client: ClientId,
        window: u32,
        raise: bool,
    ) -> Result<(), ErrorCode> {
        self.require(client, Rights::REMOTE_INPUT)?;
        if raise && !self.locked() {
            self.bring_forward(window);
        }
        let picture = None;
        self.begin_capture(client, Captured::Window { window, picture });
        self.shows(client, super::Shown::Window(window));
        Ok(())
    }

    fn begin_capture(&mut self, client: ClientId, what: Captured) {
        if let Some(c) = self.clients.get_mut(&client) {
            c.capture = Some(CaptureJob { what, row: 0 });
        }
    }

    /// The person's choice of a window: its workspace, out of the dock, in front, focused.
    pub(super) fn bring_forward(&mut self, window: u32) {
        let found = |w: &super::Window| w.id == window && !w.secure;
        let Some(i) = self.windows.iter().position(found) else {
            return;
        };
        let key = self.windows[i].key;
        self.reveal_window(i);
        self.drop_shell_focus();
        self.unminimize(i);
        self.user_focus(key);
    }

    /// The next rows of the window `client` is shown; the capture ends with the last (or at
    /// once, with size 0, when the window is gone).
    pub fn window_piece(&mut self, client: ClientId) -> Option<Event> {
        let mut job = self.clients.get_mut(&client)?.capture.take()?;
        let Captured::Window { window, picture } = &mut job.what else {
            return None;
        };
        if job.row == 0 {
            *picture = self.window_picture(*window);
        }
        let output = OutputId(*window);
        let Some(image) = picture else {
            return Some(Event::CaptureData {
                output,
                width: 0,
                height: 0,
                row: 0,
                data: Vec::new(),
                last: true,
            });
        };
        let (width, height, row) = (image.width(), image.height(), job.row);
        let n = rows_per_piece(width).min(height - row);
        let rect = crate::geom::Rect::new(0, row as i32, width as i32, n as i32);
        let data = image.to_bytes(rect);
        let last = row + n >= height;
        if !last {
            job.row = row + n;
            self.clients.get_mut(&client)?.capture = Some(job);
        }
        Some(Event::CaptureData {
            output,
            width,
            height,
            row,
            data,
            last,
        })
    }

    /// What a window shows, with its menus, in the pixels its app drew; `None` when it is
    /// gone, has no content yet or is a system dialog.
    pub fn window_picture(&self, window: u32) -> Option<Image> {
        let w = self
            .windows
            .iter()
            .find(|w| w.id == window && !w.secure && w.mapped)?;
        let (key, content) = (w.key, w.content());
        let mut picture = self.surface(key)?.image.clone()?;
        let whole = picture.bounds();
        let across = f64::from(whole.w) / f64::from(content.w.max(1));
        let down = f64::from(whole.h) / f64::from(content.h.max(1));
        for &menu in self.layers.iter().filter(|k| self.is_part_of(**k, key)) {
            let shown = self.surface(menu).and_then(|s| s.image.as_ref());
            let (Some(at), Some(image)) = (self.layer_whole(menu), shown) else {
                continue;
            };
            let x = (f64::from(at.x - content.x) * across).round() as i32;
            let y = (f64::from(at.y - content.y) * down).round() as i32;
            pixels::blend(&mut picture, x, y, image, image.bounds(), &whole);
        }
        for pixel in picture.data_mut() {
            *pixel |= 0xff00_0000;
        }
        Some(picture)
    }

    /// `key` is the window `window` itself or one of its menus.
    pub(super) fn is_part_of(&self, key: SurfaceKey, window: SurfaceKey) -> bool {
        let menu = match self.surface(key).map(|s| s.role) {
            Some(Role::Popup { parent, .. }) => parent == window.surface,
            _ => false,
        };
        key == window || (key.client == window.client && menu)
    }
}
