//! A finger on the page: a tap is a click, the page goes with a finger that moves, and one that
//! rests opens the menu of what lies under it. The engine is told as of a pointer: a page that
//! follows fingers itself (a map) is served as by a mouse, and two fingers do not enlarge it.

use super::{AppError, Browser};
use crate::engine::{PointerInput, WebEngine};
use std::time::Instant;
use ultar_ui::event::Event;
use ultar_ui::finger::Act;

impl<E: WebEngine> Browser<E> {
    /// A finger's event: what it does on the page, if that is where it came down. The window's
    /// own controls see it as well.
    pub(super) fn page_finger(&mut self, event: &Event) -> Result<(), AppError> {
        if let Event::TouchDown { pos, .. } = event {
            if self.on_page(*pos).is_none() {
                return Ok(());
            }
        }
        let acts = self.page.finger.touch(event, Instant::now());
        self.finger_did(acts)
    }

    /// A finger that still rests on the page: the menu comes while it is down.
    pub(super) fn page_rests(&mut self) -> Result<(), AppError> {
        let acts = self.page.finger.rests(Instant::now());
        self.finger_did(acts)
    }

    fn finger_did(&mut self, acts: Vec<Act>) -> Result<(), AppError> {
        for act in acts {
            match act {
                Act::Pointer(event) => self.pointer(event)?,
                Act::Rolls { at, dx, dy } => self.roll_page(at, (dx, dy))?,
            }
        }
        Ok(())
    }

    /// The page goes with the finger: the other way round than the wheel counts.
    fn roll_page(&mut self, at: ultar_ui::Point, by: (f32, f32)) -> Result<(), AppError> {
        let tab = self.state.tabs.active().map(|t| t.engine);
        let (Some(tab), Some((x, y))) = (tab, self.on_page(at)) else {
            return Ok(());
        };
        let s = self.ui.env().scale;
        let (dx, dy) = (-by.0 * s, -by.1 * s);
        let input = PointerInput::Scroll { x, y, dx, dy };
        Ok(self.engine.pointer(tab, input)?)
    }
}
