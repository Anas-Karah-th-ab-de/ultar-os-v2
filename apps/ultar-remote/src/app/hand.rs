//! The person's hand on the picture: pointer, wheel and keys, as they go to the other device.

use super::touch::Finger;
use super::{Phase, RemoteApp};
use crate::{keys, picture};
use ultar_bus::messages::mesh_view::{Button as Pad, RemoteInput};
use ultar_ui::event::{Event, Key, PointerButton};
use ultar_ui::ui::UiError;

/// The person's hand as the window tracks it towards the other device.
#[derive(Default)]
pub(super) struct Mouse {
    /// The last position not sent yet (moves are held back to one per look).
    pub(super) pending: Option<(u32, u32)>,
    /// The button held down.
    pub(super) held: Option<Pad>,
    /// The first finger on the picture.
    pub(super) finger: Option<Finger>,
    /// A finger touched the picture: the toolbar has the button for the on-screen keyboard.
    pub(super) touched: bool,
    /// The on-screen keyboard is wanted.
    pub(super) keyboard: bool,
}

impl Mouse {
    /// Nothing is held or on its way any more (the session begins or ends).
    pub(super) fn let_go(&mut self) {
        *self = Mouse {
            touched: self.touched,
            ..Mouse::default()
        };
    }
}

fn pad(button: PointerButton) -> Pad {
    match button {
        PointerButton::Primary => Pad::Left,    // physical
        PointerButton::Secondary => Pad::Right, // physical
        PointerButton::Middle => Pad::Middle,
    }
}

impl RemoteApp {
    pub(super) fn send(&mut self, input: RemoteInput) {
        self.flush_move();
        if self.phase == Phase::Running && !self.port.input(input) {
            self.dropped += 1;
        }
    }

    pub(super) fn flush_move(&mut self) {
        if let Some((x, y)) = self.mouse.pending.take() {
            if self.phase == Phase::Running && !self.port.input(RemoteInput::Move { x, y }) {
                self.dropped += 1;
            }
        }
    }

    /// The remote position under window position `pos` (points); `clamp` keeps a drag that
    /// left the picture on its edge.
    pub(super) fn remote_at(&mut self, pos: ultar_ui::Point, clamp: bool) -> Option<(u32, u32)> {
        let screen = self.remote.as_ref().map(|r| (r.width(), r.height()))?;
        let (x0, y0, w, h) = self.area()?;
        let s = self.ui.env().scale;
        let fit = picture::fit(screen, (w, h));
        let (px, py) = ((pos.x - x0) * s, (pos.y - y0) * s);
        if clamp {
            Some(fit.clamped(px, py))
        } else {
            fit.to_remote(px, py)
        }
    }

    /// The keys belong to the other device: a session runs and nothing in the toolbar has the
    /// keyboard.
    pub fn takes_keys(&self) -> bool {
        let focus = self.ui.focused();
        self.phase == Phase::Running && (focus.is_none() || focus == self.nodes.picture)
    }

    /// A pointer event of the window: over the picture it goes to the other device. A press
    /// there that closed a menu of the toolbar does only that.
    pub fn pointer(&mut self, event: Event) -> Result<(), UiError> {
        if self.phase != Phase::Running {
            return Ok(());
        }
        match event {
            Event::PointerDown { pos, .. }
                if !self.takes_keys() && self.remote_at(pos, false).is_some() =>
            {
                return self.rebuild();
            }
            Event::PointerMove { pos } => {
                if let Some(at) = self.remote_at(pos, self.mouse.held.is_some()) {
                    if self.mouse.pending != Some(at) {
                        self.mouse.pending = Some(at);
                    }
                }
            }
            Event::PointerDown { pos, button } => {
                if let Some((x, y)) = self.remote_at(pos, false) {
                    let button = pad(button);
                    self.mouse.held = Some(button);
                    self.send(RemoteInput::Button {
                        x,
                        y,
                        button,
                        down: true,
                    });
                }
            }
            Event::PointerUp { pos, button } => {
                if self.mouse.held == Some(pad(button)) {
                    if let Some((x, y)) = self.remote_at(pos, true) {
                        self.mouse.held = None;
                        self.send(RemoteInput::Button {
                            x,
                            y,
                            button: pad(button),
                            down: false,
                        });
                    }
                }
            }
            Event::Scroll { pos, lines } => {
                if let Some((x, y)) = self.remote_at(pos, false) {
                    let lines = lines.round().clamp(-100.0, 100.0) as i16;
                    if lines != 0 {
                        self.send(RemoteInput::Wheel { x, y, lines });
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// A key for the app: F11 and Ctrl+Alt+Home are the window's own, everything else goes to
    /// the other device, a character as itself (`keys.rs`). While the toolbar has the keyboard
    /// only Escape, which gives it back.
    pub fn key(&mut self, event: Event) -> Result<(), UiError> {
        let Event::Key { key, modifiers } = event else {
            return Ok(());
        };
        if key == Key::F(11) {
            return self.toggle_fullscreen();
        }
        if self.phase != Phase::Running {
            return Ok(());
        }
        if key == Key::Home && modifiers.ctrl && modifiers.alt {
            return match self.nodes.keys {
                Some(first) => self.ui.focus_with_ring(first),
                None => Ok(()),
            };
        }
        if !self.takes_keys() {
            return match key {
                Key::Escape => self.rebuild(),
                _ => Ok(()),
            };
        }
        for input in keys::sequence(key, modifiers).unwrap_or_default() {
            self.send(input);
        }
        Ok(())
    }
}
