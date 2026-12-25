//! The shell's background and bars on the other displays (`Request::SurfaceOnOutput`, the setting
//! `bar.displays`, OFFEN-PLAN 11.12). Without the request a background or panel stands on the main
//! display, as every other layer does. One that names a display stands there and only there: while
//! that display is gone, off, a mirror of the main one or the main one itself, it is not shown and
//! reserves nothing – the main display has its own –, until the shell closes it.

use super::{ClientId, State, Surface, SurfaceKey};
use crate::geom::Rect;
use crate::output::{DisplayMode, Output};
use ultar_surface::proto::{Edge, ErrorCode, OutputId, Rights, Role, SurfaceId};

impl State {
    /// The display a layer stands on (`None`: it is not shown now).
    pub(super) fn layer_output(&self, key: SurfaceKey) -> Option<&Output> {
        let main = self.layout.primary()?;
        let Some(&id) = self.session.shell.on_output.get(&key) else {
            return Some(main);
        };
        let extended = self.layout.mode == DisplayMode::Extend;
        let there = self.layout.enabled().find(|o| o.id == id);
        there.filter(|o| extended && o.id != main.id)
    }

    /// The panels that are shown on `output`: where, and how much room they take.
    pub(super) fn panels_on(&self, output: OutputId) -> Vec<(Edge, i32)> {
        let shown = |key: &&SurfaceKey| {
            !self.panel_hidden(**key) && self.layer_output(**key).is_some_and(|o| o.id == output)
        };
        let room = |key: &SurfaceKey| match self.surface(*key) {
            Some(s) if s.image.is_some() => match s.role {
                Role::Panel { edge, size } => Some((edge, size as i32)),
                _ => None,
            },
            _ => None,
        };
        self.layers.iter().filter(shown).filter_map(room).collect()
    }

    /// `area` of `output` without what the keyboard on the screen covers of it: windows end above
    /// it, so that the field the person types into stays in sight.
    pub(super) fn above_keyboard(&self, area: Rect, output: OutputId) -> Rect {
        let keyboard = |key: &&SurfaceKey| {
            let shown = |s: &Surface| s.role == Role::InputPanel && s.image.is_some();
            self.surface(**key).is_some_and(shown)
                && self.layer_output(**key).is_some_and(|o| o.id == output)
        };
        let keyboards = self.layers.iter().filter(keyboard);
        let tops = keyboards.filter_map(|key| self.layer_rect(*key).map(|r| r.y));
        let bottom = tops.fold(area.max_y(), i32::min);
        // (one that takes nearly everything is no reason to leave a window without room)
        if bottom - area.y < area.h / 3 {
            return area;
        }
        Rect::new(area.x, area.y, area.w, bottom - area.y)
    }

    /// `SurfaceOnOutput`: only a shell client, and only for a background or panel of its own.
    pub(super) fn surface_on_output(
        &mut self,
        client: ClientId,
        surface: SurfaceId,
        output: OutputId,
    ) -> Result<(), ErrorCode> {
        self.require(client, Rights::SHELL)?;
        let key = SurfaceKey { client, surface };
        let role = self.surface(key).map(|s| s.role);
        if !matches!(role, Some(Role::Background | Role::Panel { .. })) {
            return Err(ErrorCode::UnknownObject);
        }
        let before: Option<Rect> = self.layer_rect(key);
        self.session.shell.on_output.insert(key, output);
        for rect in [before, self.layer_rect(key)].into_iter().flatten() {
            self.damage_logical(rect);
        }
        // its size and scale are that display's
        self.configure_layer(key);
        self.sync_work_area();
        Ok(())
    }
}
