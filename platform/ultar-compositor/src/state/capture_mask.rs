//! What the helper's screen capture (`Request::CaptureMasked`) leaves black: every surface
//! that can show what is not the helper's to see. Kept: the desktop background, the shell's
//! panels (bar, dock) and the app windows with their own menus. Black: system dialogs
//! (passwords, permission prompts – the helper's own consent among them), windows marked
//! secure, the on-screen keyboard (it shows what is typed), the lock and call screens,
//! overlays, the popups of the shell's panels (sheets, menus, notifications with their
//! previews, the helper's own sheet and figure), and every window or panel whose password or
//! PIN field is typed in, with its popups (`surface::Field`, OFFEN-PLAN 5.2a): whole, because
//! the client does not say where on it the field stands.

use super::{ClientId, State, SurfaceKey};
use crate::geom::Rect;
use crate::output::Output;
use ultar_surface::proto::{ErrorCode, Event, FrontWindow, OutputId, Rights, Role};

impl State {
    /// The parts of the scene the helper may not see (logical points), in the scene's order.
    pub fn helper_mask(&self) -> Vec<Rect> {
        let scene = self.scene();
        let hidden = scene.iter().filter(|p| self.hidden_from_helper(p));
        hidden
            .map(|p| match p.window.and_then(|i| self.windows.get(i)) {
                // a secure window with its frame and title bar
                Some(w) => w.frame,
                None => p.content,
            })
            .collect()
    }

    /// The helper may not see this surface: its picture comes black, its operating tree is not
    /// told (`tree.rs`).
    pub(super) fn hidden_from_helper(&self, placed: &super::Placed) -> bool {
        if let Some(i) = placed.window {
            let hide = |w: &super::Window| w.secure || self.shows_secret(w.key);
            return self.windows.get(i).is_some_and(hide);
        }
        let Some(surface) = self.surface(placed.key) else {
            return false;
        };
        let hide = match surface.role {
            Role::Background | Role::Panel { .. } | Role::Toplevel => false,
            // a popup of a shell panel is the shell's (sheet, menu, banner); an app's
            // menu stays with its window
            Role::Popup { parent, .. } => self.layers.iter().any(|k| {
                k.client == placed.key.client
                    && k.surface == parent
                    && self
                        .surface(*k)
                        .is_some_and(|p| matches!(p.role, Role::Panel { .. }))
            }),
            Role::Overlay
            | Role::SystemDialog
            | Role::InputPanel
            | Role::Lock
            | Role::CallScreen => true,
        };
        hide || self.shows_secret(placed.key)
    }

    /// `FrontWindow` (capture right): the app and title of the window the person works in;
    /// nothing while it is not the helper's to see.
    pub(super) fn tell_front_window(&mut self, client: ClientId) -> Result<(), ErrorCode> {
        let c = self.clients.get(&client).ok_or(ErrorCode::UnknownObject)?;
        if !c.rights.contains(Rights::CAPTURE) {
            return Err(ErrorCode::Permission);
        }
        let front = self.front_window();
        self.send(client, Event::FrontWindow(front));
        Ok(())
    }

    fn front_window(&self) -> Option<FrontWindow> {
        if self.locked() || self.system_dialog().is_some() {
            return None;
        }
        let key = self.focus.filter(|k| !self.shows_secret(*k))?;
        let window = self.windows.iter().find(|w| w.key == key)?;
        (window.visible() && !window.secure).then_some(())?;
        Some(FrontWindow {
            app_id: self.clients.get(&key.client)?.app_id.clone(),
            title: self.surface(key)?.title.clone(),
        })
    }

    /// A password or PIN is typed on this surface, or on the one it is a popup of.
    fn shows_secret(&self, key: SurfaceKey) -> bool {
        let Some(surface) = self.surface(key) else {
            return false;
        };
        let above = match surface.role {
            Role::Popup { parent, .. } => self.surface(SurfaceKey {
                surface: parent,
                ..key
            }),
            _ => None,
        };
        surface.field.secret || above.is_some_and(|s| s.field.secret)
    }

    /// Blacks out in `data` (rows from `row` of `output`'s frame) what the helper may not
    /// see, when `client` asked for the masked capture; the scene as it is drawn now.
    pub fn mask_capture(
        &self,
        client: ClientId,
        output: OutputId,
        data: &mut [u8],
        width: u32,
        row: u32,
    ) {
        if !self.clients.get(&client).is_some_and(|c| c.capture_masked) {
            return;
        }
        if let Some(o) = self.layout.get(output) {
            black_out(data, width, row, &mask_pixels(&self.helper_mask(), o));
        }
    }
}

/// `mask` (logical points) in the pixels of `output`'s frame, cut to the frame.
pub fn mask_pixels(mask: &[Rect], output: &Output) -> Vec<Rect> {
    let scale = output.scale();
    let frame = Rect::new(0, 0, output.width as i32, output.height as i32);
    mask.iter()
        .filter_map(|r| {
            let x0 = (f64::from(r.x - output.x) * scale).floor() as i32;
            let y0 = (f64::from(r.y - output.y) * scale).floor() as i32;
            let x1 = (f64::from(r.max_x() - output.x) * scale).ceil() as i32;
            let y1 = (f64::from(r.max_y() - output.y) * scale).ceil() as i32;
            Rect::new(x0, y0, x1 - x0, y1 - y0).intersect(&frame)
        })
        .collect()
}

/// Blacks out `mask` (frame pixels) in `data`: rows `row..` of a frame `width` pixels wide,
/// four bytes a pixel (premultiplied, little-endian `0xAARRGGBB`).
pub fn black_out(data: &mut [u8], width: u32, row: u32, mask: &[Rect]) {
    const BLACK: [u8; 4] = 0xff00_0000u32.to_le_bytes();
    let stride = width as usize * 4;
    if stride == 0 {
        return;
    }
    let rows = (data.len() / stride) as i32;
    let first = row as i32;
    for r in mask {
        let y0 = r.y.max(first);
        let y1 = r.max_y().min(first + rows);
        let x0 = (r.x.max(0) as usize).min(width as usize);
        let x1 = (r.max_x().max(0) as usize).min(width as usize);
        if x0 >= x1 {
            continue;
        }
        for y in y0..y1 {
            let line = (y - first) as usize * stride;
            for px in data[line + x0 * 4..line + x1 * 4].chunks_exact_mut(4) {
                px.copy_from_slice(&BLACK);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_masked_pixels_of_the_sent_rows_turn_black() {
        // a frame 4 wide; rows 2 and 3 are sent; the mask covers columns 1..3 of rows 1..3
        let mut data = vec![0x11u8; 4 * 4 * 2];
        black_out(&mut data, 4, 2, &[Rect::new(1, 1, 2, 2)]);
        let px = |row: usize, col: usize| &data[(row * 4 + col) * 4..(row * 4 + col) * 4 + 4];
        assert_eq!(px(0, 0), [0x11; 4]);
        assert_eq!(px(0, 1), [0, 0, 0, 0xff]);
        assert_eq!(px(0, 2), [0, 0, 0, 0xff]);
        assert_eq!(px(0, 3), [0x11; 4]);
        // row 3 is below the mask
        assert!(data[16..].iter().all(|&b| b == 0x11));
    }

    #[test]
    fn a_mask_outside_the_frame_changes_nothing_and_never_panics() {
        let mut data = vec![7u8; 4 * 3];
        black_out(
            &mut data,
            3,
            0,
            &[Rect::new(-5, -5, 2, 2), Rect::new(10, 0, 4, 4)],
        );
        assert!(data.iter().all(|&b| b == 7));
        black_out(&mut data, 3, 0, &[Rect::new(-1, 0, 2, 1)]);
        assert_eq!(&data[..4], [0, 0, 0, 0xff]);
        assert_eq!(&data[4..], [7u8; 8]);
    }
}
