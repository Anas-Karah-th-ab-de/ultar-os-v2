//! What the person does in the window: buttons and choices, the pointer and fingers on the
//! picture (the corners of a sheet, the zoom), keys.

use crate::app::{CameraApp, Mode, Notice};
use crate::corners;
use crate::fingers::Did;
use crate::frame;
use crate::scan::Tone;
use crate::timer::Timer;
use crate::zoom::Zoom;
use std::time::Instant;
use ultar_ui::event::{Action, ActionKind, Event, Key, PointerButton};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::Point;

/// How near (pixels of the window) the pointer must be to grab a corner.
const REACH: f32 = 28.0;
/// Lines the wheel turns for one step of the zoom.
const LINES: f32 = 1.0;

impl CameraApp {
    /// The window's actions.
    pub fn actions(
        &mut self,
        actions: Vec<Action>,
        wall: u64,
        now: Instant,
    ) -> Result<(), UiError> {
        for a in actions {
            if self.gallery_action(&a)? || self.code_action(&a)? || self.still_action(&a)? {
                continue;
            }
            match a.kind {
                ActionKind::Selected(i) => self.chosen(Some(a.node), i, now)?,
                ActionKind::Activated => self.pressed(&a, wall, now)?,
                _ => {}
            }
        }
        Ok(())
    }

    /// One of several was chosen: what the camera is used for, zoom, self-timer, look of pages.
    fn chosen(&mut self, at: Option<NodeId>, i: usize, now: Instant) -> Result<(), UiError> {
        let set = &self.nodes.set;
        if at == self.nodes.mode {
            self.set_mode(Mode::ALL.get(i).copied().unwrap_or_default(), now)
        } else if at == set.zoom {
            self.set_zoom(Zoom::ALL.get(i).copied().unwrap_or_default())
        } else {
            if at == set.timer {
                self.set.timer = Timer::ALL.get(i).copied().unwrap_or_default();
            } else if at == set.tone {
                self.set.tone = Tone::ALL.get(i).copied().unwrap_or_default();
            }
            Ok(())
        }
    }

    fn pressed(&mut self, a: &Action, wall: u64, now: Instant) -> Result<(), UiError> {
        let at = Some(a.node);
        if at == self.nodes.shoot {
            self.shoot(wall, now)
        } else if at == self.nodes.set.next {
            self.next_camera()
        } else if at == self.nodes.finish {
            self.finish(wall)
        } else if at == self.nodes.discard {
            self.doc.clear();
            self.say(Notice::Ready)
        } else if at == self.nodes.text {
            self.read_sheet()
        } else if at == self.nodes.auto {
            // the next picture is searched at once
            self.forget();
            self.say(Notice::Ready)
        } else if at == self.nodes.retry {
            self.retry()
        } else {
            Ok(())
        }
    }

    /// Whether something else has the window: the question about a web address, the text on a
    /// still picture.
    pub(crate) fn asks(&self) -> bool {
        self.live.ask || self.doc.sheet.open()
    }

    /// Keys the tree did not take: Space and Enter are the round button, + and - the zoom,
    /// Escape stops the self-timer or leaves the gallery.
    pub fn key(&mut self, event: Event, wall: u64, now: Instant) -> Result<(), UiError> {
        let Event::Key { key, modifiers } = event else {
            return Ok(());
        };
        if self.doc.sheet.open() {
            return self.still_key(key, modifiers);
        }
        if self.shots.open {
            // nothing is taken while the gallery shows
            return match key {
                Key::Escape => self.show_gallery(false),
                _ => Ok(()),
            };
        }
        match key {
            // a dialog keeps the keys to itself
            _ if self.asks() => Ok(()),
            Key::Space | Key::Enter => self.shoot(wall, now),
            Key::Char('+' | '=') => self.set_zoom(self.set.zoom.step(true)),
            Key::Char('-') => self.set_zoom(self.set.zoom.step(false)),
            Key::Escape => self.stop_timer(),
            _ => Ok(()),
        }
    }

    /// The place in the camera's picture under a point of the window, and how many pixels of
    /// the picture one pixel of the window covers.
    fn in_picture(&mut self, pos: Point) -> Option<((f32, f32), f32)> {
        let (x, y, w, h) = self.place()?;
        let scale = self.ui.env().scale;
        let frame = self.live.frame.as_ref()?;
        let fit = frame::fit((frame.w, frame.h), (w, h));
        let per = frame.w as f32 / fit.w.max(1) as f32;
        let px = ((pos.x - x) * scale - fit.x as f32) * per;
        let py = ((pos.y - y) * scale - fit.y as f32) * per;
        Some(((px, py), per))
    }

    /// Whether `pos` is on the picture.
    pub(crate) fn over_picture(&mut self, pos: Point) -> bool {
        let Some((x, y, w, h)) = self.place() else {
            return false;
        };
        let scale = self.ui.env().scale;
        let (w, h) = (w as f32 / scale, h as f32 / scale);
        (x..x + w).contains(&pos.x) && (y..y + h).contains(&pos.y)
    }

    /// The wheel over the picture: a step of the zoom for every [`LINES`].
    fn wheel(&mut self, pos: Point, lines: f32) -> Result<(), UiError> {
        if !self.over_picture(pos) {
            return Ok(());
        }
        self.live.wheel += lines;
        if self.live.wheel.abs() < LINES {
            return Ok(());
        }
        // away from the person is closer
        let closer = self.live.wheel < 0.0;
        self.live.wheel = 0.0;
        self.set_zoom(self.set.zoom.step(closer))
    }

    /// A finger on the window: one is the pointer, two change the zoom.
    pub fn touch(&mut self, event: Event) -> Result<(), UiError> {
        let did = self.live.fingers.touch(event);
        if self.doc.sheet.open() {
            return match did {
                Some(Did::Pointer(event)) => self.still_pointer(event, true),
                _ => Ok(()),
            };
        }
        match did {
            Some(Did::Pointer(event)) => self.pointer(event),
            Some(Did::Zoom(closer)) => self.set_zoom(self.set.zoom.step(closer)),
            None => Ok(()),
        }
    }

    /// The pointer over the picture: the wheel changes the zoom, and in the document tab a
    /// corner of the outline is grabbed and dragged.
    pub fn pointer(&mut self, event: Event) -> Result<(), UiError> {
        let button = PointerButton::Primary;
        if self.doc.sheet.open() {
            return self.still_pointer(event, false);
        }
        match event {
            _ if self.asks() => Ok(()),
            Event::Scroll { pos, lines } => self.wheel(pos, lines),
            Event::PointerDown { pos, button: b } if b == button => self.grab(pos),
            Event::PointerMove { pos } => self.drag(pos),
            Event::PointerUp { pos, button: b } if b == button => self.release(pos),
            _ => Ok(()),
        }
    }

    /// The size of the camera's picture shown now.
    fn size(&self) -> Option<(u32, u32)> {
        self.live.frame.as_ref().map(|f| (f.w, f.h))
    }

    /// Takes hold of the corner of the sheet near `pos`, if there is one.
    fn grab(&mut self, pos: Point) -> Result<(), UiError> {
        if self.mode != Mode::Document {
            return Ok(());
        }
        let (Some((p, per)), Some(size)) = (self.in_picture(pos), self.size()) else {
            return Ok(());
        };
        let quad = (self.live.quad).unwrap_or_else(|| corners::start(size.0, size.1));
        let Some(at) = corners::nearest(&quad, p, REACH * per) else {
            return Ok(());
        };
        self.live.grab = Some(at);
        self.live.quad = Some(quad);
        self.live.manual = true;
        Ok(())
    }

    /// The corner is let go, or the last picture was tapped. The button back to the search
    /// appears only now: the picture keeps its place under the finger until then.
    fn release(&mut self, pos: Point) -> Result<(), UiError> {
        if self.live.grab.take().is_none() {
            return self.click_last(pos).map(|_| ());
        }
        match self.nodes.auto {
            Some(_) => Ok(()),
            None => self.rebuild(),
        }
    }

    /// The corner that is held follows.
    fn drag(&mut self, pos: Point) -> Result<(), UiError> {
        let (Some(at), Some(quad)) = (self.live.grab, self.live.quad) else {
            return Ok(());
        };
        let (Some((p, _)), Some(size)) = (self.in_picture(pos), self.size()) else {
            return Ok(());
        };
        self.live.quad = Some(corners::moved(&quad, at, p, size));
        self.redraw()
    }
}
