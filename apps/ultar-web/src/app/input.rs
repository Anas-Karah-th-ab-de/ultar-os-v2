//! Keys and pointer: browser shortcuts first, then the page (while it has the focus and
//! nothing is open above it), then the window's widgets.

use super::{AppError, Browser, Overlay};
use crate::engine::{KeyInput, PointerInput, WebEngine};
use crate::model::tabs::Asked;
use ultar_ui::event::{Event, Key, PointerButton};
use ultar_ui::Point;

/// Modifier bit: Shift.
pub const SHIFT: u8 = 1;
/// Modifier bit: Ctrl.
pub const CTRL: u8 = 2;
/// Modifier bit: Alt.
pub const ALT: u8 = 4;

/// Linux key codes the browser uses for shortcuts.
mod code {
    pub const ESC: u16 = 1;
    pub const W: u16 = 17;
    pub const T: u16 = 20;
    pub const TAB: u16 = 15;
    pub const L: u16 = 38;
    pub const N: u16 = 49;
    pub const F: u16 = 33;
    pub const H: u16 = 35;
    pub const J: u16 = 36;
    pub const O: u16 = 24;
    pub const ZERO: u16 = 11;
    pub const MINUS: u16 = 12;
    pub const EQUAL: u16 = 13;
    pub const KP_MINUS: u16 = 74;
    pub const KP_PLUS: u16 = 78;
    pub const F5: u16 = 63;
    pub const F10: u16 = 68;
    pub const DOWN: u16 = 108;
    pub const LEFT: u16 = 105; // physical arrow key
    pub const RIGHT: u16 = 106; // physical arrow key
    pub const MENU: u16 = 127;
    /// Back of a remote control and of media keyboards.
    pub const BACK: u16 = 158;
}

fn button_number(button: PointerButton) -> u8 {
    match button {
        PointerButton::Primary => 1,
        PointerButton::Middle => 2,
        PointerButton::Secondary => 3,
    }
}

impl<E: WebEngine> Browser<E> {
    /// A key from the compositor (`ui_event` is the toolkit's form of it, if it has one).
    pub fn key(&mut self, key: KeyInput, ui_event: Option<Event>) -> Result<(), AppError> {
        if !(key.pressed && self.shortcut(key)?) {
            self.plain_key(key, ui_event)?;
        }
        self.make_room()
    }

    fn plain_key(&mut self, key: KeyInput, ui_event: Option<Event>) -> Result<(), AppError> {
        if let Some(tab) = self.page_tab() {
            if !self.typing_key(key) && !self.paste_key(tab, key) {
                self.engine.key(tab, key)?;
            }
            return Ok(());
        }
        let Some(event) = ui_event else {
            return Ok(());
        };
        let tab = matches!(event, Event::Key { key: Key::Tab, .. });
        if tab {
            // (the keyboard goes on to the button beside the address)
            self.whole_bar()?;
        }
        let before = self.ui.focused();
        let response = self.ui.handle(event);
        if tab && before != self.ui.focused() && self.types_address() {
            self.mark_address();
        }
        self.handle_actions(&response.actions)
    }

    fn shortcut(&mut self, key: KeyInput) -> Result<bool, AppError> {
        let m = key.modifiers & (SHIFT | CTRL | ALT);
        let index = self.state.tabs.active_index();
        if (m, key.code) == (0, code::BACK) && self.end_page_typing() {
            return Ok(true);
        }
        match (m, key.code) {
            (CTRL, code::T) => self.new_tab(false)?,
            (x, code::N) if x == CTRL | SHIFT => self.new_tab(true)?,
            (CTRL, code::W) => self.close_tab(index)?,
            (CTRL, code::L) => {
                // (what is typed takes the place of the open page's address)
                if self.ui.focus(self.chrome.address).is_ok() {
                    self.mark_address();
                }
            }
            (CTRL, code::TAB) => {
                let next = (index + 1) % self.state.tabs.len().max(1);
                self.select_tab(next)?
            }
            (0, code::F5) => self.reload_or_stop()?,
            (ALT, code::LEFT) => self.history_step(true)?, // physical arrow key
            (ALT, code::RIGHT) => self.history_step(false)?, // physical arrow key
            (0, code::F10) | (0, code::MENU) | (ALT, code::F) => self.open_menu()?,
            // the lists of the browser menu on their own (board BrowserMenu)
            (CTRL, code::H) => self.open_history()?,
            (x, code::O) if x == CTRL | SHIFT => self.open_bookmarks()?,
            (CTRL, code::J) => self.open_downloads()?,
            // Ctrl+− / Ctrl++ (also Ctrl+Shift+= and the number block), Ctrl+0
            (CTRL, code::MINUS | code::KP_MINUS) => self.zoom(Some(false))?,
            (CTRL, code::EQUAL | code::KP_PLUS) => self.zoom(Some(true))?,
            (x, code::EQUAL) if x == CTRL | SHIFT => self.zoom(Some(true))?,
            (CTRL, code::ZERO) => self.zoom(None)?,
            // (a remote control's Down leads on from the field instead: `Ui::set_remote`)
            (0, code::DOWN)
                if self.ui.focused() == Some(self.chrome.address) && !self.is_remote() =>
            {
                return self.open_suggestions();
            }
            (0, code::ESC) if self.chrome.is_loading() && matches!(self.overlay, Overlay::None) => {
                self.reload_or_stop()?
            }
            // (by itself the field would only be emptied, and nothing have the keyboard)
            (0, code::ESC) if self.types_address() && self.ui.menu_owner().is_none() => {
                self.end_typing()?
            }
            // with something open, Back closes it (the toolkit takes it as Escape)
            (0, code::BACK)
                if matches!(self.overlay, Overlay::None) && self.ui.menu_owner().is_none() =>
            {
                return self.back();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Back with nothing open. `false` when the key is the toolkit's (it ends the typing in a
    /// field of the window).
    fn back(&mut self) -> Result<bool, AppError> {
        let typing = ultar_surface::ui::text_input::focused(&self.ui).is_some();
        let behind = self.state.tabs.active().is_some_and(|t| t.can_back);
        let address = self.types_address();
        match self.chrome.page {
            // from the address field back to the page
            Some(page) if self.ui.focused() == Some(self.chrome.address) => {
                let _ = self.ui.focus(page);
            }
            _ if typing && self.is_remote() => return Ok(false),
            _ if address => self.end_typing()?,
            // nothing behind: the menu, from where a remote control reaches everything else
            _ if self.is_remote() && !behind => self.open_menu()?,
            _ => self.history_step(true)?,
        }
        Ok(true)
    }

    /// One page back or forward. What stands in place of a page that was not opened goes with
    /// it: from then on the engine is told where to go, it does not turn back by itself.
    pub(super) fn history_step(&mut self, back: bool) -> Result<(), AppError> {
        let tab = self.state.tabs.active();
        if back && tab.is_some_and(|t| self.home_back(t)) {
            self.leave_home()?;
        }
        if let Some(tab) = self.state.tabs.active_mut() {
            let goes = if back { tab.can_back } else { tab.can_forward };
            if goes {
                (tab.refused, tab.asked) = (None, Asked::now(false));
            }
            let id = tab.engine;
            if back {
                self.engine.back(id)?;
            } else {
                self.engine.forward(id)?;
            }
        }
        Ok(())
    }

    /// A pointer or touch event. Over the page (with nothing open above it) the event goes
    /// to the engine in page pixels and a press gives the page the keyboard focus; else to
    /// the widgets. A secondary click on the tab strip or the toolbar opens the menu.
    pub fn pointer(&mut self, event: Event) -> Result<(), AppError> {
        self.point(event)?;
        self.pressed_beside(&event)?;
        self.make_room()
    }

    fn point(&mut self, event: Event) -> Result<(), AppError> {
        self.page_finger(&event)?;
        if let Some(input) = self.page_input(&event) {
            if let (Some(tab), Some(page)) =
                (self.state.tabs.active().map(|t| t.engine), self.chrome.page)
            {
                if matches!(input, PointerInput::Down { .. }) {
                    let _ = self.ui.focus(page);
                    self.text.pressed = true;
                }
                self.engine.pointer(tab, input)?;
                return Ok(());
            }
        }
        if let Event::PointerDown {
            pos,
            button: PointerButton::Secondary,
        } = event
        {
            let bars = [self.chrome.strip, self.chrome.toolbar];
            if self.ui.node_at(pos).is_some_and(|n| bars.contains(&n)) {
                return self.open_menu();
            }
        }
        let response = self.ui.handle(event);
        self.handle_actions(&response.actions)
    }

    /// The place on the page (its pixels) under a point of the window; `None` beside the page
    /// and while something is above it.
    pub(super) fn on_page(&self, pos: Point) -> Option<(f32, f32)> {
        // a dialog of the browser (also one of a page's questions) or a menu is above the page
        if !matches!(self.overlay, Overlay::None)
            || self.ui.menu_owner().is_some()
            || self.ui.open_dialog_node().is_some()
        {
            return None;
        }
        let rect = self.ui.rect(self.chrome.page?)?;
        let s = self.ui.env().scale;
        let place = ((pos.x - rect.x) * s, (pos.y - rect.y) * s);
        rect.contains(pos).then_some(place)
    }

    fn page_input(&self, event: &Event) -> Option<PointerInput> {
        let s = self.ui.env().scale;
        let (pos, kind) = match *event {
            Event::PointerMove { pos } => (pos, 0),
            Event::PointerDown { pos, button } => (pos, 10 + button_number(button)),
            Event::PointerUp { pos, button } => (pos, 20 + button_number(button)),
            Event::Scroll { pos, lines } => (pos, if lines == 0.0 { return None } else { 30 }),
            _ => return None,
        };
        let (x, y) = self.on_page(pos)?;
        Some(match (kind, event) {
            (0, _) => PointerInput::Move { x, y },
            (30, Event::Scroll { lines, .. }) => PointerInput::Scroll {
                x,
                y,
                dx: 0.0,
                dy: lines * ultar_ui::tokens::size::SCROLL_LINE * s,
            },
            (k, _) if k < 20 => PointerInput::Down {
                x,
                y,
                button: k - 10,
            },
            (k, _) => PointerInput::Up {
                x,
                y,
                button: k - 20,
            },
        })
    }

    /// Advances the window's clock and handles what it caused (toast timeouts).
    pub fn tick(&mut self, now_ms: u64) -> Result<(), AppError> {
        self.ui.advance_to(now_ms);
        self.page_rests()?;
        self.vault_tick(now_ms)?;
        let actions = self.ui.take_actions();
        self.handle_actions(&actions)?;
        self.make_room()
    }

    /// Escape key for tests and the window: closes what is open.
    pub fn escape(&mut self) -> Result<(), AppError> {
        let response = self.ui.handle(Event::Key {
            key: Key::Escape,
            modifiers: ultar_ui::event::Modifiers::NONE,
        });
        self.handle_actions(&response.actions)?;
        self.make_room()
    }
}
