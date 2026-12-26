//! Typing in the address. In a compact window (`chrome::bars`) the address has the toolbar to
//! itself while the person types in it: the window tells the toolbar when that begins and ends,
//! and brings "Back" and the menu button back before something opens that hangs on them.
//!
//! The typing ends with Enter, with Escape, with the key Back, and with a press elsewhere; then
//! the address says again what is open, and the page has the keyboard.

use super::{AppError, Browser};
use crate::engine::WebEngine;
use ultar_ui::event::{Event, Key, Modifiers};

impl<E: WebEngine> Browser<E> {
    /// The person types in the address (a remote control only passes it until OK).
    pub(super) fn types_address(&self) -> bool {
        let typing = ultar_surface::ui::text_input::focused(&self.ui).is_some();
        typing && self.ui.focused() == Some(self.chrome.address)
    }

    /// Gives the address the toolbar of a compact window when the typing began, and takes it
    /// back when it ended; not under the person's hand. Whatever could begin or end it asks here.
    pub(super) fn make_room(&mut self) -> Result<(), AppError> {
        if self.closed || self.ui.is_busy() {
            return Ok(());
        }
        self.set_room(self.types_address())
    }

    fn set_room(&mut self, typing: bool) -> Result<(), AppError> {
        if !self.chrome.is_compact() || typing == self.chrome.is_typing() {
            return Ok(());
        }
        let view = self.view();
        if self.chrome.make_room(&mut self.ui, &view, typing)? {
            self.mark_address();
        }
        Ok(())
    }

    /// The whole toolbar, for something that is to open at one of its buttons.
    pub(super) fn whole_bar(&mut self) -> Result<(), AppError> {
        self.set_room(false)
    }

    /// The address is marked: what is typed takes its place.
    pub(super) fn mark_address(&mut self) {
        self.ui.handle(Event::Key {
            key: Key::Char('a'),
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::NONE
            },
        });
    }

    /// The person leaves the address: it says again what is open, and the page has the keyboard
    /// (without a page the menu button: any other field would be typed in).
    pub(super) fn end_typing(&mut self) -> Result<(), AppError> {
        self.whole_bar()?;
        let _ = self.ui.focus(self.chrome.page.unwrap_or(self.chrome.menu));
        self.refresh()
    }

    /// A press beside everything, below the bars of a compact window, ends the typing: on a phone
    /// the keyboard goes with it. (A press on something takes the keyboard there by itself.)
    pub(super) fn pressed_beside(&mut self, event: &Event) -> Result<(), AppError> {
        let (Event::PointerDown { pos, .. } | Event::TouchDown { pos, .. }) = event else {
            return Ok(());
        };
        let bar = self.ui.rect(self.chrome.toolbar);
        let below = bar.is_some_and(|bar| pos.y >= bar.bottom());
        let typing = self.chrome.is_typing() && self.types_address();
        if below && typing && !self.ui.is_busy() {
            self.end_typing()?;
        }
        Ok(())
    }
}
