//! What the person does here from another device (`Request::ViewerInput`, right
//! `ui.remote-input`; `docs/archiv/integration/remote-view.md`). On the whole screen it counts as
//! their own hand on this device; in one window it stays in that window: a press where
//! another window covers it, a key while something else is typed in, and every shortcut of
//! the desktop go nowhere. Nothing arrives while the session is locked, and what is held is
//! let go when the client ends.

use super::input::PointerGrab;
use super::{ClientId, State, SurfaceKey};
use crate::decor::Part;
use crate::keymap::{self, Layout as KeyLayout, Output as KeyOutput};
use ultar_hal::KeyState;
use ultar_surface::proto::{ErrorCode, Event, Modifiers, OutputId, Rights, ViewerInput};

/// What another device sees of this one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// An output, whole.
    Screen(OutputId),
    /// The window with this id.
    Window(u32),
}

/// What a client shows to another device and holds down for it.
#[derive(Clone, Debug, Default)]
pub struct Viewer {
    /// What it shows, from its first capture to its end.
    pub shown: Option<Shown>,
    /// In one window: its last position is covered there, so a press goes nowhere.
    astray: bool,
    /// Buttons held.
    buttons: Vec<u16>,
    /// Keys held and, in one window, the surface that got the press.
    keys: Vec<(u16, Option<SurfaceKey>)>,
    /// Modifiers held in one window (the keyboard of this device has its own).
    modifiers: u8,
}

impl Viewer {
    /// Notes a button going `down` or up; `false` when it is there already.
    fn hold(&mut self, code: u16, down: bool) -> bool {
        let at = self.buttons.iter().position(|&b| b == code);
        match (at, down) {
            (None, true) => self.buttons.push(code),
            (Some(i), false) => drop(self.buttons.remove(i)),
            _ => return false,
        }
        true
    }
}

impl State {
    /// `client` shows `what` from now on; only the one with a viewer counts.
    pub(super) fn shows(&mut self, client: ClientId, what: Shown) {
        let Some(c) = self.clients.get_mut(&client) else {
            return;
        };
        if c.rights.contains(Rights::REMOTE_INPUT) && c.viewer.shown != Some(what) {
            c.viewer.shown = Some(what);
            self.damage_all();
        }
    }

    /// What another device sees now (the frame around it: `viewed_frame.rs`).
    pub fn shown(&self) -> Option<Shown> {
        let shown = self.clients.values().find_map(|c| c.viewer.shown);
        shown.filter(|_| !self.locked())
    }

    /// The client ends: what its viewer held is let go, the frame goes.
    pub(super) fn viewer_gone(&mut self, client: ClientId) {
        let Some(c) = self.clients.get_mut(&client) else {
            return;
        };
        let viewer = std::mem::take(&mut c.viewer);
        for (code, surface) in viewer.keys {
            match surface {
                Some(key) => self.window_key(key, code, false, 0),
                None => self.key(code, KeyState::Released),
            }
        }
        for code in viewer.buttons {
            self.button(code, false);
        }
        if viewer.shown.is_some() {
            self.damage_all();
        }
    }

    /// Carries out [`ViewerInput`] on the screen (`window` 0) or in one window.
    pub(super) fn viewer_input(
        &mut self,
        client: ClientId,
        window: u32,
        input: ViewerInput,
    ) -> Result<(), ErrorCode> {
        self.require(client, Rights::REMOTE_INPUT)?;
        // on dark screens it only lights them, as the hand on this device does
        if self.locked() || self.session.manage.idle.on_input(self.now) {
            return Ok(());
        }
        if window == 0 {
            self.on_the_screen(client, input);
            return Ok(());
        }
        let found = self.windows.iter().find(|w| w.id == window && !w.secure);
        if let Some(key) = found.map(|w| w.key) {
            self.in_the_window(client, key, input);
        }
        Ok(())
    }

    fn on_the_screen(&mut self, client: ClientId, input: ViewerInput) {
        match input {
            ViewerInput::Move { x, y } => {
                let Some(o) = self.layout.primary() else {
                    return;
                };
                let at = |origin: i32, v: u32| f64::from(origin) + (f64::from(v) + 0.5) / o.scale();
                let (x, y) = (at(o.x, x), at(o.y, y));
                self.pointer_to(x, y);
            }
            ViewerInput::Button { code, down } => {
                if self.viewer_mut(client).is_some_and(|v| v.hold(code, down)) {
                    self.button(code, down);
                }
            }
            // the wheel of the input devices counts up
            ViewerInput::Wheel { lines } => self.scroll(0.0, -f64::from(lines)),
            ViewerInput::Key { code, down } => {
                let held = self.note_key(client, code, None, down);
                let state = match (held, down) {
                    (false, true) => KeyState::Pressed,
                    (true, true) => KeyState::Repeated,
                    (true, false) => KeyState::Released,
                    (false, false) => return,
                };
                self.keyboard.far_key = true;
                self.key(code, state);
                self.keyboard.far_key = false;
            }
            ViewerInput::Text(text) => self.type_text(&text),
        }
    }

    fn in_the_window(&mut self, client: ClientId, window: SurfaceKey, input: ViewerInput) {
        match input {
            ViewerInput::Move { x, y } => {
                let Some((x, y)) = self.point_in(window, x, y) else {
                    return;
                };
                let free = match self.pointer.grab {
                    None => self.reaches(window, x, y),
                    // a drag that began in the window may leave it
                    Some(PointerGrab::Implicit(k)) => self.is_part_of(k, window),
                    Some(_) => false,
                };
                if let Some(v) = self.viewer_mut(client) {
                    v.astray = !free;
                }
                if free {
                    self.pointer_to(x, y);
                }
            }
            ViewerInput::Button { code, down } => {
                let may = !down || self.points_into(client, window);
                if may && self.viewer_mut(client).is_some_and(|v| v.hold(code, down)) {
                    self.button(code, down);
                }
            }
            ViewerInput::Wheel { lines } => {
                if self.points_into(client, window) {
                    self.scroll(0.0, -f64::from(lines));
                }
            }
            ViewerInput::Key { code, down } => self.key_in(client, window, code, down),
            ViewerInput::Text(text) => {
                if self.text_target() == Some(window) {
                    self.type_text(&text);
                }
            }
        }
    }

    fn viewer_mut(&mut self, client: ClientId) -> Option<&mut Viewer> {
        self.clients.get_mut(&client).map(|c| &mut c.viewer)
    }

    /// Notes a key of the viewer; `true` when it was held before.
    fn note_key(
        &mut self,
        client: ClientId,
        code: u16,
        surface: Option<SurfaceKey>,
        down: bool,
    ) -> bool {
        let Some(v) = self.viewer_mut(client) else {
            return false;
        };
        let at = v.keys.iter().position(|(c, _)| *c == code);
        match at {
            Some(i) if !down => drop(v.keys.remove(i)),
            None if down => v.keys.push((code, surface)),
            _ => {}
        }
        at.is_some()
    }

    /// The logical point under pixel (`x`, `y`) of a window's picture.
    fn point_in(&self, window: SurfaceKey, x: u32, y: u32) -> Option<(f64, f64)> {
        let image = self.surface(window)?.image.as_ref()?;
        let content = self.windows.get(self.window_index(window)?)?.content();
        let at = |origin: i32, points: i32, v: u32, pixels: u32| {
            f64::from(origin) + (f64::from(v) + 0.5) * f64::from(points) / f64::from(pixels)
        };
        Some((
            at(content.x, content.w, x, image.width()),
            at(content.y, content.h, y, image.height()),
        ))
    }

    /// The viewer's last position was free, and the pointer still stands in the window (the
    /// person here may have moved it).
    fn points_into(&self, client: ClientId, window: SurfaceKey) -> bool {
        let astray = |c: &super::Client| c.viewer.astray;
        !self.clients.get(&client).is_none_or(astray)
            && self.reaches(window, self.pointer.x, self.pointer.y)
    }

    /// The point is on the window's content or one of its menus, and nothing covers it there.
    fn reaches(&self, window: SurfaceKey, x: f64, y: f64) -> bool {
        self.hit_test(x, y)
            .is_some_and(|(key, part, _)| part == Part::Content && self.is_part_of(key, window))
    }

    /// A key in one window: only while the window is typed in; the release goes where the
    /// press went.
    fn key_in(&mut self, client: ClientId, window: SurfaceKey, code: u16, down: bool) {
        if down && self.text_target() != Some(window) {
            return;
        }
        let held = self.note_key(client, code, Some(window), down);
        if !down && !held {
            return;
        }
        let Some(v) = self.viewer_mut(client) else {
            return;
        };
        if let Some(bit) = keymap::modifier_bit(code) {
            v.modifiers = if down {
                v.modifiers | bit
            } else {
                v.modifiers & !bit
            };
        }
        let modifiers = v.modifiers;
        self.window_key(window, code, down, modifiers);
    }

    fn window_key(&mut self, window: SurfaceKey, code: u16, down: bool, modifiers: u8) {
        let modifiers = Modifiers(modifiers);
        let (output, serial) = if down {
            let output = keymap::translate(KeyLayout::English, code, modifiers, false);
            (output, self.user_serial(window.client))
        } else {
            (KeyOutput::None, self.next_serial())
        };
        self.deliver_key(window, code, u8::from(down), modifiers, (output, serial));
    }

    /// The viewer's text goes into the field that is typed in. Where nothing takes text (a
    /// game, a list that jumps to a letter) every character comes as the key it stands on.
    fn type_text(&mut self, text: &str) {
        let Some(target) = self.text_target() else {
            return;
        };
        let takes_text = |s: &crate::surface::Surface| s.field.kind.is_some();
        if self.surface(target).is_some_and(takes_text) {
            self.commit_text(target, text.to_owned());
            return;
        }
        for c in text.chars() {
            let Some((code, shift)) = keymap::key_of(self.key_layout(), c) else {
                self.commit_text(target, c.to_string());
                continue;
            };
            let modifiers = Modifiers(if shift { Modifiers::SHIFT } else { 0 });
            let serial = self.user_serial(target.client);
            self.deliver_key(target, code, 1, modifiers, (KeyOutput::Char(c), serial));
            let serial = self.next_serial();
            self.deliver_key(target, code, 0, modifiers, (KeyOutput::None, serial));
        }
    }

    fn commit_text(&mut self, target: SurfaceKey, text: String) {
        let surface = target.surface;
        self.send(target.client, Event::Text { surface, text });
    }
}
