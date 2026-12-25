//! The helper's signs over everything (`proto::helper_sign`, OFFEN-PLAN 5.4; board HelperGlow):
//! the glow along the edges of the screens while it listens or works, and its figure, which
//! stays when the panel it is attached to is hidden. Only a client with [`Rights::SHELL`] sets
//! them. The glow stands still (no redrawing while it shows) and is never drawn on a locked
//! screen or while a system dialog is open.

use super::{ClientId, State, SurfaceKey};
use crate::geom::Rect;
use crate::output::Output;
use crate::pixels::{self, Image};
use ultar_surface::proto::{ErrorCode, Glow, HelperSign, Rights, Role};
use ultar_ui::color::Color;
use ultar_ui::tokens::{ColorRole, Space};

/// How far the glow reaches in from the edge (logical points).
fn depth() -> i32 {
    Space::S12.points() as i32
}

/// How much of the colour the outermost line has.
const STRONGEST: f32 = 0.8;

/// How much of the colour line `i` of `lines` has: it fades towards the middle.
fn strength(i: i32, lines: i32) -> f32 {
    let rest = (lines - i).max(0) as f32 / lines.max(1) as f32;
    STRONGEST * rest * rest
}

/// The four strips of the frame `i` device pixels in from the edge of `r`.
fn ring(r: Rect, i: i32) -> [Rect; 4] {
    let (w, h) = (r.w - 2 * i, r.h - 2 * i);
    let (x, y) = (r.x + i, r.y + i);
    [
        Rect::new(x, y, w, 1),
        Rect::new(x, y + h - 1, w, 1),
        Rect::new(x, y + 1, 1, h - 2),
        Rect::new(x + w - 1, y + 1, 1, h - 2),
    ]
}

impl State {
    /// Applies [`Request::HelperSign`](ultar_surface::proto::Request::HelperSign).
    pub(super) fn helper_sign(
        &mut self,
        client: ClientId,
        sign: HelperSign,
    ) -> Result<(), ErrorCode> {
        self.require(client, Rights::SHELL)?;
        match sign {
            HelperSign::Glow(glow) => {
                if self.session.shell.glow != glow {
                    self.session.shell.glow = glow;
                    self.damage_edges();
                }
            }
            HelperSign::Figure(surface) => {
                let key = SurfaceKey { client, surface };
                let role = self.surface(key).map(|s| s.role);
                let popup = matches!(role, Some(Role::Popup { .. })) && self.is_shell_surface(key);
                self.session.shell.figure = popup.then_some(key);
                if let Some(area) = self.layer_rect(key) {
                    self.damage_logical(area);
                }
            }
        }
        Ok(())
    }

    fn damage_edges(&mut self) {
        let screens: Vec<Rect> = self.layout.enabled().map(|o| o.logical_rect()).collect();
        let deep = depth();
        for r in screens {
            for edge in [
                Rect::new(r.x, r.y, r.w, deep),
                Rect::new(r.x, r.y + r.h - deep, r.w, deep),
                Rect::new(r.x, r.y, deep, r.h),
                Rect::new(r.x + r.w - deep, r.y, deep, r.h),
            ] {
                self.damage_logical(edge);
            }
        }
    }

    /// The colour the edges glow in now.
    pub fn glow(&self) -> Option<ColorRole> {
        let system_asks = || self.windows.iter().any(|w| w.secure && w.visible());
        if self.locked() || system_asks() {
            return None;
        }
        match self.session.shell.glow {
            Glow::Off => None,
            Glow::Listens => Some(ColorRole::Info),
            Glow::Works => Some(ColorRole::Accent),
        }
    }
}

/// Draws the glow over `frame` of output `o`.
pub(crate) fn paint(color: Color, o: &Output, frame: &mut Image, clip: &Rect) {
    let screen = Rect::new(0, 0, o.width as i32, o.height as i32);
    let lines = ((f64::from(depth()) * o.scale()).round() as i32).max(1);
    let middle = Rect::new(lines, lines, screen.w - 2 * lines, screen.h - 2 * lines);
    if middle.intersect(clip).as_ref() == Some(clip) {
        return;
    }
    for i in 0..lines {
        let line = crate::decor::to_pixel(color.with_alpha(strength(i, lines)));
        let Some(tile) = Image::new(1, 1, line) else {
            return;
        };
        for strip in ring(screen, i) {
            if strip.intersect(clip).is_some() {
                pixels::scale(frame, strip, clip, &tile, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glow_fades_and_its_frames_never_overlap() {
        let all: Vec<f32> = (0..24).map(|i| strength(i, 24)).collect();
        assert!((all[0] - STRONGEST).abs() < f32::EPSILON);
        assert!(
            all.windows(2).all(|w| w[0] > w[1]) && all[23] < 0.01,
            "{all:?}"
        );
        let mut drawn = [[0u8; 12]; 9];
        for i in 0..3 {
            for s in ring(Rect::new(0, 0, 12, 9), i) {
                for y in s.y..s.y + s.h {
                    for x in s.x..s.x + s.w {
                        drawn[y as usize][x as usize] += 1;
                    }
                }
            }
        }
        for (y, row) in drawn.iter().enumerate() {
            for (x, n) in row.iter().enumerate() {
                let inside = (3..9).contains(&x) && (3..6).contains(&y);
                assert_eq!(*n, u8::from(!inside), "{x} {y}");
            }
        }
    }
}
