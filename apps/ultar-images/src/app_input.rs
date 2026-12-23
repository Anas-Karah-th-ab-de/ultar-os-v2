//! Fingers, keys and the pointer on the picture (part of [`crate::app::ImagesApp`]): moving
//! it, zooming around a point, and the keys of the commands.

use crate::app::{Command, ImagesApp};
use ultar_ui::event::{Event, Key, PointerButton};
use ultar_ui::touch::Gesture;
use ultar_ui::ui::UiError;
use ultar_ui::Point;

impl ImagesApp {
    /// A touch on the picture: one finger moves it, two zoom it around the point between them.
    pub fn touch(&mut self, event: Event) -> Result<(), UiError> {
        if let Event::TouchDown { pos, .. } = event {
            let r = self.rect();
            let inside = r.is_some_and(|r| {
                pos.x >= r.0 && pos.y >= r.1 && pos.x < r.0 + r.2 && pos.y < r.1 + r.3
            });
            if !inside {
                return Ok(());
            }
            self.text.pressed = Some(pos);
        }
        let single = self.pinch.is_none();
        let Some(gesture) = self.touches.handle(&event) else {
            return match event {
                // a tap on a line of text copies it, as a click does
                Event::TouchUp { pos, .. } if single => self.text_click(pos),
                _ => Ok(()),
            };
        };
        let (Some(size), Some(area), Some(rect)) = (self.size(), self.area(), self.rect()) else {
            return Ok(());
        };
        let s = self.ui.env().scale;
        match gesture {
            Gesture::Pan { dx, dy } => {
                self.view.move_by(dx * s, dy * s, size, area);
                self.redraw()
            }
            Gesture::PinchStart => {
                // the finger that moved the picture is part of the pinch now
                (self.drag, self.text.pressed) = (None, None);
                let at = self.touches.middle().unwrap_or_default();
                let at = ((at.x - rect.0) * s, (at.y - rect.1) * s);
                let point = self.view.under(size, area, at);
                self.pinch = Some((self.view.scale(size, area), point));
                Ok(())
            }
            Gesture::PinchMove { start, dist } => {
                let (Some((zoom, point)), Some(at)) = (self.pinch, self.touches.middle()) else {
                    return Ok(());
                };
                let at = ((at.x - rect.0) * s, (at.y - rect.1) * s);
                let factor = zoom * dist / start.max(1.0);
                self.view.zoom_at(factor, point, at, size, area);
                self.redraw()
            }
            Gesture::PinchEnd => {
                self.pinch = None;
                // the bar names the zoom
                self.rebuild()
            }
        }
    }

    /// A key the widgets did not use.
    pub fn key(&mut self, event: Event) -> Result<(), UiError> {
        let Event::Key { key, modifiers } = event else {
            return Ok(());
        };
        if modifiers.ctrl || modifiers.alt {
            return Ok(());
        }
        // the arrow towards the end of the line is "next": right in English, left in Arabic
        let rtl = self.ui.env().direction == ultar_ui::Direction::Rtl;
        let command = match key {
            Key::ArrowRight if rtl => Command::Prev,          // physical
            Key::ArrowLeft if rtl => Command::Next,           // physical
            Key::ArrowRight | Key::PageDown => Command::Next, // physical
            Key::ArrowLeft | Key::PageUp => Command::Prev,    // physical
            Key::Char('+' | '=') => Command::ZoomIn,
            Key::Char('-') => Command::ZoomOut,
            Key::Char('0') => Command::Fit,
            Key::Char('1') => Command::Actual,
            Key::Char('r' | 'R') => Command::Turn,
            Key::Char('t' | 'T') => Command::Text,
            _ => return Ok(()),
        };
        self.command(command)
    }

    /// Pointer input: dragging moves a picture larger than the window, the wheel zooms.
    pub fn pointer(&mut self, event: Event) -> Result<(), UiError> {
        let inside = |app: &mut ImagesApp, pos: Point| {
            app.rect().is_some_and(|r| {
                pos.x >= r.0 && pos.y >= r.1 && pos.x < r.0 + r.2 && pos.y < r.1 + r.3
            })
        };
        match event {
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } if inside(self, pos) => {
                self.drag = Some(pos);
                self.text.pressed = Some(pos);
            }
            Event::PointerMove { pos } => {
                let (Some(from), Some(size), Some(area)) = (self.drag, self.size(), self.area())
                else {
                    return Ok(());
                };
                let s = self.ui.env().scale;
                self.view
                    .move_by((pos.x - from.x) * s, (pos.y - from.y) * s, size, area);
                self.drag = Some(pos);
                return self.redraw();
            }
            Event::PointerUp { pos, .. } => {
                self.drag = None;
                // a press that did not move is a click: on a line of text it copies the line
                return self.text_click(pos);
            }
            Event::PointerLeave => self.drag = None,
            Event::Scroll { pos, lines } if inside(self, pos) && lines != 0.0 => {
                let command = if lines < 0.0 {
                    Command::ZoomIn
                } else {
                    Command::ZoomOut
                };
                return self.command(command);
            }
            _ => {}
        }
        Ok(())
    }
}
