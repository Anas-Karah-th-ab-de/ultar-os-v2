//! Typing: which text field is typed in now – one of the window (the address field, the
//! search field of the start page) or one of the page – so that the window can tell the
//! compositor ([`Browser::text_input`]): its on-screen keyboard shows for that field and its
//! text comes back through [`Browser::text`].
//!
//! With a remote control ([`Browser::with_remote`], `--dpad`) the focus passes a field without
//! typing in it: OK begins the typing (the keyboard shows and takes the arrows), Back or the
//! keyboard's Enter ends it. For the window's fields the toolkit keeps that rule
//! (`Ui::set_remote`). For a field of the page it is kept here, because the page moves its focus
//! itself (the engine only says that a field has it, `EngineEvent::TextField`): a field the
//! page chose or the arrows reached waits for OK, one the person pressed is typed in at once.

use super::{AppError, Browser, Overlay};
use crate::engine::{KeyInput, TabId, WebEngine};

/// Kind of the address field for the input method (`ultar-ime`: an address).
const ADDRESS: u8 = 7;
/// The keys that mean OK: Enter, the keypad's Enter and the OK keys of remote controls.
const OK: [u16; 5] = [28, 96, 232, 352, 353];

/// The typing in a text field of the page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct PageText {
    /// A remote control operates the window.
    pub(super) remote: bool,
    /// The person began to type in the page's field.
    typing: bool,
    /// The last the page got was a pointer press: a field it focuses now was pressed.
    pub(super) pressed: bool,
    /// The OK that began the typing is still down: its release is not for the page.
    held: Option<u16>,
}

impl<E: WebEngine> Browser<E> {
    /// The window is operated by a remote control (arrows, OK, Back): the arrows move the focus
    /// through the window, and a text field is typed in only after OK.
    pub fn with_remote(mut self, on: bool) -> Browser<E> {
        self.text.remote = on;
        self.ui.set_remote(on);
        self
    }

    /// `true` when a remote control operates the window.
    pub fn is_remote(&self) -> bool {
        self.text.remote
    }

    /// The kind of the text field that is typed in now (a code of `ultar-ime`), `None` when
    /// none is: what the window tells the compositor with every change.
    pub fn text_input(&mut self) -> Option<u8> {
        if let Some(kind) = ultar_surface::ui::text_input::focused(&self.ui) {
            let address = self.ui.focused() == Some(self.chrome.address);
            return Some(if address { ADDRESS } else { kind });
        }
        let field = self.page_field();
        if field.is_none() {
            self.text.typing = false;
        }
        field.filter(|_| self.text.typing || !self.text.remote)
    }

    /// Text from the compositor's input method (the on-screen keyboard, a composed character):
    /// typed into the page while it has the keyboard, else into the window's focused field.
    pub fn text(&mut self, text: &str) -> Result<(), AppError> {
        let Some(tab) = self.page_tab() else {
            let actions = self.ui.paste(text);
            return self.handle_actions(&actions);
        };
        self.type_in_page(tab, text)
    }

    /// Types `text` into the page of `tab`, a key press for each character.
    pub(super) fn type_in_page(&mut self, tab: TabId, text: &str) -> Result<(), AppError> {
        for c in text.chars().filter(|c| !c.is_control()) {
            for pressed in [true, false] {
                let key = KeyInput {
                    code: 0,
                    character: u32::from(c),
                    modifiers: 0,
                    pressed,
                };
                self.engine.key(tab, key)?;
            }
        }
        Ok(())
    }

    /// The tab whose page has the keyboard: the page has the focus and nothing is open above it.
    pub(super) fn page_tab(&self) -> Option<TabId> {
        let page = self.chrome.page?;
        let free = matches!(self.overlay, Overlay::None) && self.ui.menu_owner().is_none();
        if self.ui.focused() != Some(page) || !free {
            return None;
        }
        self.state.tabs.active().map(|t| t.engine)
    }

    /// The kind of the page's focused text field while the page has the keyboard.
    fn page_field(&self) -> Option<u8> {
        self.page_tab()?;
        self.state.tabs.active()?.text_field
    }

    /// The engine said that a text field of `tab`'s page got (`field`: its kind) or lost the
    /// keyboard.
    pub(super) fn page_text_field(&mut self, tab: TabId, field: Option<u8>) {
        let shown = self.state.tabs.active().map(|t| t.engine) == Some(tab);
        if let Some(t) = self.state.tabs.by_engine(tab) {
            t.text_field = field;
        }
        if shown {
            self.text.typing = field.is_some() && self.text.pressed;
        }
    }

    /// What a key for the page means for the typing in its text field. `true` when the key was
    /// only that: OK on a field a remote control passed begins the typing, and the page gets
    /// neither that press nor its release (it would submit the field).
    pub(super) fn typing_key(&mut self, key: KeyInput) -> bool {
        self.text.pressed = false;
        if !key.pressed && self.text.held == Some(key.code) {
            self.text.held = None;
            return true;
        }
        if !self.text.remote || self.page_field().is_none() {
            return false;
        }
        let ok = key.pressed && OK.contains(&key.code);
        if ok && !self.text.typing {
            self.text.typing = true;
            self.text.held = Some(key.code);
            return true;
        }
        // the keyboard's Enter goes to the field (it submits) and ends the typing
        if ok {
            self.text.typing = false;
        }
        false
    }

    /// Back while a remote control types in a field of the page: the typing ends (the keyboard
    /// goes) and the page stays. `false` when there was no such typing.
    pub(super) fn end_page_typing(&mut self) -> bool {
        let typing = self.text.remote && self.text.typing && self.page_field().is_some();
        self.text.typing = false;
        typing
    }
}
