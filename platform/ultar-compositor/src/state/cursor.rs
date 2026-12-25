//! The pointer image: an app chooses the shape over the content of its own windows
//! (`Request::SetCursorShape`); everywhere else the pointer is the compositor's arrow.

use super::{ClientId, PointerGrab, State, SurfaceKey};
use crate::decor::Part;
use std::collections::HashMap;
use ultar_surface::proto::{CursorShape, ErrorCode, SurfaceId};

/// The pointer shapes of the session.
#[derive(Debug, Default)]
pub struct CursorShapes {
    /// The shape every window asked for; a window that wants the arrow has no entry.
    wanted: HashMap<SurfaceKey, CursorShape>,
    /// The shape drawn now.
    shown: CursorShape,
}

impl CursorShapes {
    /// The shape drawn now.
    pub fn shown(&self) -> CursorShape {
        self.shown
    }

    /// The shape a window asked for (the arrow until it asks).
    pub fn of(&self, window: SurfaceKey) -> CursorShape {
        self.wanted.get(&window).copied().unwrap_or_default()
    }

    /// A window is gone: a later surface with its id starts with the arrow again.
    pub(super) fn forget(&mut self, window: SurfaceKey) {
        self.wanted.remove(&window);
    }
}

impl State {
    /// `SetCursorShape`: remembers the shape of an own window. A surface that is unknown
    /// or has no window (panels, popups) ends the client like every unknown object.
    pub(super) fn set_cursor_shape(
        &mut self,
        client: ClientId,
        surface: SurfaceId,
        shape: CursorShape,
    ) -> Result<(), ErrorCode> {
        let key = self.own_surface(client, surface)?;
        self.window_index(key).ok_or(ErrorCode::UnknownObject)?;
        if shape == CursorShape::Default {
            self.session.cursor.forget(key);
        } else {
            self.session.cursor.wanted.insert(key, shape);
        }
        self.sync_cursor_shape();
        Ok(())
    }

    /// The shape the pointer has now: the one of the window whose content is under it,
    /// or that got the press the pointer still holds. Over title bars, borders, panels and
    /// the ground, and while the compositor moves or resizes a window, it is the arrow; while
    /// data is dragged it says whether the window under it takes the data.
    fn wanted_cursor_shape(&self) -> CursorShape {
        if let Some(shape) = self.drag_cursor() {
            return shape;
        }
        if self.session.cursor.wanted.is_empty() {
            return CursorShape::Default;
        }
        let key = match self.pointer.grab {
            Some(PointerGrab::Implicit(key)) => Some(key),
            Some(_) => None,
            None => match self.hit_test(self.pointer.x, self.pointer.y) {
                Some((key, Part::Content, _)) => Some(key),
                _ => None,
            },
        };
        key.map_or(CursorShape::Default, |k| self.session.cursor.of(k))
    }

    /// Makes the drawn shape the wanted one; a change repaints where the old image was
    /// and where the new one is. Called before every composition, so whatever changed
    /// what is under the pointer (motion, a window opening, closing or being raised, a
    /// grab) is followed without each of them knowing about pointer shapes.
    pub fn sync_cursor_shape(&mut self) {
        let wanted = self.wanted_cursor_shape();
        if wanted != self.session.cursor.shown {
            self.damage_cursor();
            self.session.cursor.shown = wanted;
            self.damage_cursor();
        }
    }
}
