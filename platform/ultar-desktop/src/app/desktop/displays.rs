//! The other displays (OFFEN-PLAN 11.12): each shows the desktop's picture, and with `bar.displays`
//! on "all" a bar of its own. The icons, the dock, the banners and the helper's figure stay on the
//! main display. What such a bar opens stands beside it, on its display ([`DesktopApp::here`]).

use super::{panels, screen, DesktopApp};
use crate::app::{primary, AppError};
use crate::model::autohide::AutoHide;
use crate::model::Shape;
use crate::shell::build_bar;
use crate::view::Look;
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{OutputId, OutputInfo, Request, Role, SurfaceId};
use ultar_ui::geom::{Rect, Size};

/// What the picture of a display was made for: the look, the display and the picture's number.
type Shown = (Look, Size, (u32, u32), Option<u64>);

/// What stands on another display than the main one.
#[derive(Debug)]
pub(super) struct Other {
    output: OutputId,
    size: Size,
    pixels: (u32, u32),
    picture: Option<(SurfaceId, Shown)>,
    bar: Option<SurfaceId>,
    hide: AutoHide,
}

/// The displays beside the main one, as the compositor names them: those that show a part of the
/// desktop of their own (a mirror lies where the main one does).
fn others(outputs: &[OutputInfo]) -> Vec<Other> {
    let Some(main) = primary(outputs) else {
        return Vec::new();
    };
    let own = |o: &&OutputInfo| o.id != main.id && (o.x, o.y) != (main.x, main.y);
    let other = |o: &OutputInfo| {
        let scale = o.scale_milli.max(1) as f32 / 1000.0;
        Other {
            output: o.id,
            size: Size::new(o.width as f32 / scale, o.height as f32 / scale),
            pixels: (o.width.max(1), o.height.max(1)),
            picture: None,
            bar: None,
            hide: AutoHide::default(),
        }
    };
    outputs.iter().filter(own).map(other).collect()
}

impl DesktopApp {
    /// A bar: the main display's, or another one's.
    pub(super) fn is_bar(&self, id: SurfaceId) -> bool {
        id == self.bar || self.side.others.iter().any(|o| o.bar == Some(id))
    }

    /// From now on what is opened stands on the display of this bar.
    pub(super) fn opened_from(&mut self, bar: SurfaceId) {
        let other = self.side.others.iter().find(|o| o.bar == Some(bar));
        self.side.at = other.map(|o| o.output);
    }

    /// The bar what is open belongs to, and the size of its display.
    pub(super) fn here(&self) -> (SurfaceId, Size) {
        let at = self.side.at;
        let other = self.side.others.iter().find(|o| Some(o.output) == at);
        match other.and_then(|o| Some((o.bar?, o.size))) {
            Some(here) => here,
            None => (self.bar, screen(&self.host)),
        }
    }

    /// Brings the other displays up to date: what stood on a display that went is closed, a new
    /// one gets its picture; `bars`: what the bars show changed.
    pub(super) fn sync_others(&mut self, bars: bool) -> Result<(), AppError> {
        let mut old = std::mem::take(&mut self.side.others);
        let everywhere = self.shell.d.prefs.bar_everywhere;
        for mut other in others(self.host.client.outputs()) {
            let known = old.iter().position(|o| o.output == other.output);
            if let Some(known) = known.map(|i| old.swap_remove(i)) {
                other.picture = known.picture;
                (other.bar, other.hide) = (known.bar, known.hide);
            }
            self.sync_picture(&mut other)?;
            self.sync_bar(&mut other, everywhere, bars)?;
            self.side.others.push(other);
        }
        for gone in old {
            let picture = gone.picture.map(|(id, _)| id);
            for id in [gone.bar, picture].into_iter().flatten() {
                self.host.close(id)?;
            }
        }
        if !self
            .side
            .others
            .iter()
            .any(|o| Some(o.output) == self.side.at)
        {
            self.side.at = None;
        }
        Ok(())
    }

    /// The desktop's picture on another display.
    fn sync_picture(&mut self, other: &mut Other) -> Result<(), AppError> {
        let (d, tr) = (&self.shell.d, &self.shell.tr);
        let picture = d.wallpaper().map(|_| d.places.wallpapers);
        let shown: Shown = (self.look, other.size, other.pixels, picture);
        if other.picture.is_some_and(|(_, s)| s == shown) {
            return Ok(());
        }
        let mut view = crate::view::wallpaper::plain(self.look, other.size, tr)?;
        crate::view::wallpaper::dress(&mut view, d, other.pixels);
        let id = match other.picture {
            Some((id, _)) => {
                self.host.replace(id, view, Some(other.size));
                id
            }
            None => {
                let config = WindowConfig::with_role(Role::Background, "", false);
                let id = self.host.open(&config, view, Some(other.size))?;
                self.put_on(id, other.output)?;
                id
            }
        };
        other.picture = Some((id, shown));
        Ok(())
    }

    /// The bar of another display: opened, closed, or built again with what it shows now.
    fn sync_bar(&mut self, other: &mut Other, wanted: bool, new: bool) -> Result<(), AppError> {
        match other.bar {
            Some(id) if !wanted => {
                self.host.close(id)?;
                (other.bar, other.hide) = (None, AutoHide::default());
            }
            Some(id) if new => {
                let view = build_bar(&self.shell, self.look, other.size.w)?;
                self.host.replace(id, view, None);
            }
            None if wanted => {
                let view = build_bar(&self.shell, self.look, other.size.w)?;
                let config = panels::bar_config(self.shell.shape);
                let id = self.host.open(&config, view, None)?;
                self.put_on(id, other.output)?;
                other.bar = Some(id);
            }
            _ => {}
        }
        Ok(())
    }

    fn put_on(&mut self, surface: SurfaceId, output: OutputId) -> Result<(), AppError> {
        let on = Request::SurfaceOnOutput { surface, output };
        Ok(self.host.client.send(&on)?)
    }

    /// The bars get another shape: a panel keeps the edge it was created with, so the old ones go.
    pub(super) fn reshape_others(&mut self, shape: Shape) -> Result<(), AppError> {
        self.shell.shape = shape;
        for i in 0..self.side.others.len() {
            if let Some(bar) = self.side.others[i].bar.take() {
                self.host.close(bar)?;
            }
            self.side.others[i].hide = AutoHide::default();
        }
        self.sync_others(true)
    }

    /// Hides or shows the other displays' bars (`bar.autohide`): each by the pointer on it and by
    /// what it opened.
    pub(super) fn sync_others_autohide(&mut self) -> Result<(), AppError> {
        let (on, now) = (self.shell.d.prefs.autohide, self.now_ms());
        let open = self.popup.is_some() || self.shell.d.open != crate::model::Open::None;
        for other in &mut self.side.others {
            let Some(surface) = other.bar else { continue };
            let pointer = (self.host.surface(surface)).is_some_and(|s| s.pointer_inside());
            let kept = pointer || (open && self.side.at == Some(other.output));
            if let Some(hidden) = other.hide.step(on, kept, now) {
                (self.host.client).send(&Request::SetPanelHidden { surface, hidden })?;
            }
        }
        Ok(())
    }

    /// Milliseconds until the first of those bars is due to hide.
    pub(super) fn others_wait(&self, now: u64) -> Option<u64> {
        let waits = self.side.others.iter().map(|o| o.hide.wait(now));
        waits.flatten().min()
    }

    /// Where the node of `target` is on the bar of another display, in points of that bar (tests
    /// drive the pointer with it; `None`: no bar there).
    pub fn locate_on(&self, output: OutputId, target: &crate::view::Target) -> Option<Rect> {
        let other = self.side.others.iter().find(|o| o.output == output)?;
        let view = self.host.view(other.bar?)?;
        view.ui.rect(view.node(target)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(id: u32, x: i32, scale_milli: u32, primary: bool) -> OutputInfo {
        OutputInfo {
            id: OutputId(id),
            x,
            y: 0,
            width: 1920,
            height: 1080,
            scale_milli,
            refresh_millihertz: 60_000,
            primary,
            name: String::new(),
        }
    }

    #[test]
    fn a_mirror_has_nothing_of_its_own() {
        let main = output(1, 0, 1000, true);
        let beside = output(2, 1920, 1500, false);
        let found = others(&[main.clone(), beside, output(3, 0, 1000, false)]);
        let what: Vec<_> = found
            .iter()
            .map(|o| (o.output.0, o.size, o.pixels))
            .collect();
        assert_eq!(what, [(2, Size::new(1280.0, 720.0), (1920, 1080))]);
        assert!(others(&[main]).is_empty() && others(&[]).is_empty());
    }
}
