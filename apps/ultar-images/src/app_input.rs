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
        if self.elsewhere(event)? {
            return Ok(());
        }
        if let Event::TouchDown { pos, .. } = event {
            if !self.inside(pos) {
                return Ok(());
            }
            if !self.black_down(pos) {
                self.text_down(pos, true);
            }
        }
        let single = self.hands.pinch.is_none();
        let Some(gesture) = self.hands.touches.handle(&event) else {
            return match event {
                // a tap on a line of text copies it, as a click does; a drag on it marked words
                Event::TouchUp { pos, .. } if single => self.let_go(pos),
                _ => Ok(()),
            };
        };
        let (Some(size), Some(area), Some(rect)) = (self.size(), self.area(), self.rect()) else {
            return Ok(());
        };
        let s = self.ui.env().scale;
        match gesture {
            Gesture::Pan { dx, dy } => {
                if self.pulled(event)? {
                    return Ok(());
                }
                self.view.move_by(dx * s, dy * s, size, area);
                self.redraw()
            }
            Gesture::PinchStart => {
                // the finger that moved the picture is part of the pinch now
                self.hands.drag = None;
                self.text.pick.give_up();
                self.black_drop();
                let at = self.hands.touches.middle().unwrap_or_default();
                let at = ((at.x - rect.0) * s, (at.y - rect.1) * s);
                let point = self.view.under(size, area, at);
                self.hands.pinch = Some((self.view.scale(size, area), point));
                Ok(())
            }
            Gesture::PinchMove { start, dist } => {
                let (pinch, middle) = (self.hands.pinch, self.hands.touches.middle());
                let (Some((zoom, point)), Some(at)) = (pinch, middle) else {
                    return Ok(());
                };
                let at = ((at.x - rect.0) * s, (at.y - rect.1) * s);
                let factor = zoom * dist / start.max(1.0);
                self.view.zoom_at(factor, point, at, size, area);
                self.redraw()
            }
            Gesture::PinchEnd => {
                self.hands.pinch = None;
                // the bar names the zoom
                self.rebuild()
            }
        }
    }

    /// One finger draws a box while something is marked to be blacked out, or marks words of the
    /// text it went down on; `false`: it moves the picture.
    fn pulled(&mut self, event: Event) -> Result<bool, UiError> {
        match event {
            Event::TouchMove { pos, .. } => Ok(self.black_pull(pos)? || self.text_pull(pos)?),
            _ => Ok(false),
        }
    }

    /// The pointer or the one finger went up: a box or a word is marked, or – a press that did not
    /// move is a click – the line of text there is copied.
    fn let_go(&mut self, pos: Point) -> Result<(), UiError> {
        if self.black_up(pos)? {
            return Ok(());
        }
        self.text_up(pos)
    }

    /// Whether `pos` lies on the picture.
    fn inside(&mut self, pos: Point) -> bool {
        self.rect()
            .is_some_and(|r| pos.x >= r.0 && pos.y >= r.1 && pos.x < r.0 + r.2 && pos.y < r.1 + r.3)
    }

    /// A dialog, the slide show or the frame of a cut takes `event`; `false`: it is meant for
    /// the picture.
    fn elsewhere(&mut self, event: Event) -> Result<bool, UiError> {
        if self.print.is_open() || self.asks() {
            return Ok(true);
        }
        if self.showing() {
            return self.show_event(event).map(|()| true);
        }
        if self.cutting() {
            return self.cut_event(event).map(|()| true);
        }
        Ok(false)
    }

    /// A key the widgets did not use.
    pub fn key(&mut self, event: Event) -> Result<(), UiError> {
        let Event::Key { key, modifiers } = event else {
            return Ok(());
        };
        if self.print.is_open() || self.asks() {
            return Ok(());
        }
        if self.showing() {
            return self.show_key(key);
        }
        if self.cutting() {
            return self.cut_key(key, modifiers);
        }
        match key {
            Key::Escape if self.black_marks().is_some() => return self.discard_black(),
            Key::Enter if self.black_marks().is_some_and(|n| n > 0) => return self.black_out(),
            _ if self.text_key(key, modifiers)? => return Ok(()),
            // Escape takes the marks away first, then the text
            Key::Escape if self.text.busy() => return self.close_text(),
            _ => {}
        }
        if modifiers.ctrl {
            let command = match key {
                Key::Char('p' | 'P') => Command::Print,
                Key::Char('o' | 'O') => Command::Open,
                Key::Char('s' | 'S') => Command::Save,
                Key::Char('z' | 'Z') => Command::Undo,
                _ => return Ok(()),
            };
            return self.command(command);
        }
        if modifiers.alt {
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
            Key::Char('c' | 'C') => Command::Cut,
            Key::F(5) => Command::Show,
            Key::Escape => Command::Stop,
            _ => return Ok(()),
        };
        self.command(command)
    }

    /// Pointer input: dragging moves a picture larger than the window, the wheel zooms.
    pub fn pointer(&mut self, event: Event) -> Result<(), UiError> {
        if self.elsewhere(event)? {
            return Ok(());
        }
        match event {
            Event::PointerDown {
                pos,
                button: PointerButton::Primary,
            } if self.inside(pos) => {
                if !self.black_down(pos) && !self.text_down(pos, false) {
                    self.hands.drag = Some(pos);
                }
            }
            Event::PointerMove { pos } => {
                if self.black_pull(pos)? || self.text_pull(pos)? {
                    return Ok(());
                }
                let (from, area) = (self.hands.drag, self.area());
                let (Some(from), Some(size), Some(area)) = (from, self.size(), area) else {
                    return Ok(());
                };
                let s = self.ui.env().scale;
                self.view
                    .move_by((pos.x - from.x) * s, (pos.y - from.y) * s, size, area);
                self.hands.drag = Some(pos);
                return self.redraw();
            }
            Event::PointerUp { pos, .. } => {
                self.hands.drag = None;
                return self.let_go(pos);
            }
            Event::PointerLeave => {
                self.hands.drag = None;
                self.text.pick.give_up();
            }
            Event::Scroll { pos, lines } if self.inside(pos) && lines != 0.0 => {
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
