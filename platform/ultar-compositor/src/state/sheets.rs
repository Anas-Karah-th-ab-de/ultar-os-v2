//! The shell's sheets and the keyboard on the screen (the helper's page, a search, the password of
//! a network): what the person types into is never behind the keys they type with. A sheet the
//! keyboard would cover goes up. One that has no room there – the page of the phone between its
//! bars – is asked to be lower, and gets its own height back when the keyboard goes.

use super::{State, SurfaceKey};
use crate::geom::Rect;
use ultar_surface::proto::{OutputId, Role};

impl State {
    /// What the panels and the keyboard on the screen leave of `output`, while one is shown.
    fn room_above_keys(&self, output: OutputId) -> Option<Rect> {
        let free = self.free_area(output);
        let room = self.above_keyboard(free, output);
        (room != free).then_some(room)
    }

    /// Where a sheet at `rect` on `output` stands: as high as the keyboard on the screen asks for,
    /// never over a panel at the top.
    pub(super) fn above_keys(&self, rect: Rect, output: OutputId) -> Rect {
        let Some(room) = self.room_above_keys(output) else {
            return rect;
        };
        let up = (room.max_y() - rect.h).max(room.y);
        Rect::new(rect.x, rect.y.min(up), rect.w, rect.h)
    }

    /// Fits every sheet to the room the keyboard on the screen leaves (it came, went or changed).
    pub(super) fn fit_sheets(&mut self) {
        let sheets = self.layers.iter().filter(|key| self.is_sheet(**key));
        let sheets: Vec<SurfaceKey> = sheets.copied().collect();
        if sheets.is_empty() {
            return;
        }
        // (they moved without a new picture of their own)
        self.damage_all();
        for key in sheets {
            self.fit_sheet(key);
        }
    }

    /// A popup at a panel of the shell.
    fn is_sheet(&self, key: SurfaceKey) -> bool {
        let role = self.surface(key).map(|s| s.role);
        matches!(role, Some(Role::Popup { .. })) && self.is_shell_surface(key)
    }

    /// Asks the sheet `key` to be lower when it is higher than its room above the keyboard; tells
    /// it to take its own size again when the keyboard went or left more room.
    pub(super) fn fit_sheet(&mut self, key: SurfaceKey) {
        let told = self.session.shell.lowered.get(&key).copied();
        if !self.is_sheet(key) {
            return;
        }
        let Some(rect) = self.layer_rect(key) else {
            return;
        };
        let on = self.layout.output_at(rect.x + rect.w / 2, rect.y);
        let room = on.and_then(|output| self.room_above_keys(output.id));
        let lower = room.and_then(|room| {
            let high = room.max_y() - rect.y;
            match rect.h > high {
                true => Some((rect.w, high)),
                false => told.filter(|(_, told)| *told >= high),
            }
        });
        if lower == told {
            return;
        }
        let lowered = &mut self.session.shell.lowered;
        match lower {
            Some(size) => lowered.insert(key, size),
            None => lowered.remove(&key),
        };
        self.configure_layer(key);
    }
}
