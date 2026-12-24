//! Pasting from the system's clipboard (OFFEN-PLAN 2.10b): Ctrl+V and "Paste" of the context menu
//! in a text field of the page, Ctrl+V in the address field. The window asks the compositor for
//! the text ([`Browser::take_paste`]) and hands it back ([`Browser::pasted`]).
//!
//! The engine has a clipboard of its own and pastes only what the page itself copied. That stays
//! its way for such a text (it keeps the formatting and tells the page about the paste). The text
//! of another program is handed to the engine as a whole ([`WebEngine::insert_text`]): the engine
//! knows the field, so line breaks stay in one of several lines and become spaces in one of a
//! single line, and no Enter reaches the page that could send a form. An engine that cannot do
//! that gets the text typed like the on-screen keyboard's, in one line.

use super::{AppError, Browser};
use crate::engine::page_ui::{self, EditCommand};
use crate::engine::{KeyInput, TabId, WebEngine};

/// Longest text put into a page at once (bytes): three messages to the engine.
pub const MAX_PASTED: usize = 3 * page_ui::MAX_COPIED;
/// Longest text typed into a page at once (characters).
pub const MAX_TYPED: usize = 20_000;
/// The V key (as the toolkit's shortcuts: the key of the US layout).
const V: u16 = 47;

/// Where the pasting stands.
#[derive(Debug, Default)]
pub(super) struct Paste {
    /// The page of this tab waits for the clipboard's text; `true`: the window has not asked yet.
    wanted: Option<(TabId, bool)>,
    /// The V that asked is still down: its release is not for the page.
    held: bool,
    /// What a page copied last: the engine still has it.
    own: Option<String>,
}

impl Paste {
    /// The page of `tab` is to get the clipboard's text.
    pub(super) fn ask(&mut self, tab: TabId) {
        self.wanted = Some((tab, true));
    }

    pub(super) fn copied_by_page(&mut self, text: &str) {
        self.own = Some(text.to_owned());
    }
}

impl<E: WebEngine> Browser<E> {
    /// Ctrl+V while a text field of the page is typed in: asks for the clipboard; the page gets
    /// neither the press nor the release. Without such a field the key is the page's.
    pub(super) fn paste_key(&mut self, tab: TabId, key: KeyInput) -> bool {
        let field = self.state.tabs.active().and_then(|t| t.text_field);
        let paste = &mut self.state.page.paste;
        if key.code != V {
            return false;
        }
        if !key.pressed {
            return std::mem::take(&mut paste.held);
        }
        let ctrl = key.modifiers & (super::input::CTRL | super::input::ALT) == super::input::CTRL;
        if !ctrl || field.is_none() {
            return false;
        }
        paste.held = true;
        paste.ask(tab);
        true
    }

    /// `true` once when the window has to read the system's clipboard.
    pub fn take_paste(&mut self) -> bool {
        if self.ui.take_paste() {
            self.state.page.paste.wanted = None;
            return true;
        }
        match &mut self.state.page.paste.wanted {
            Some((_, new)) => std::mem::take(new),
            None => false,
        }
    }

    /// The clipboard's text (`None`: it holds none, or it could not be read).
    pub fn pasted(&mut self, text: Option<&str>) -> Result<(), AppError> {
        let paste = &mut self.state.page.paste;
        let Some((tab, _)) = paste.wanted.take() else {
            let actions = self.ui.paste(text.unwrap_or_default());
            return self.handle_actions(&actions);
        };
        let own = text.is_none() || text == paste.own.as_deref();
        // the person went to another tab or field meanwhile: nothing is typed there
        let shown = self.state.tabs.active().map(|t| t.engine) == Some(tab);
        if !shown || ultar_surface::ui::text_input::focused(&self.ui).is_some() {
            return Ok(());
        }
        if own {
            self.engine.edit(tab, EditCommand::Paste)?;
            return Ok(());
        }
        self.insert(tab, text.unwrap_or_default())
    }

    /// The text of another program for the field of `tab`; what does not fit is said.
    fn insert(&mut self, tab: TabId, text: &str) -> Result<(), AppError> {
        let whole = plain(text);
        let fits = page_ui::cut(&whole, MAX_PASTED);
        let mut rest = fits.as_str();
        while !rest.is_empty() {
            let part = page_ui::cut(rest, page_ui::MAX_COPIED);
            if !self.engine.insert_text(tab, &part)? {
                let line = one_line(rest);
                let short = rest.chars().count() > MAX_TYPED;
                self.type_in_page(tab, &line)?;
                if short {
                    self.notify("web.paste.cut");
                }
                return Ok(());
            }
            rest = rest.get(part.len()..).unwrap_or_default();
        }
        if fits.len() < whole.len() {
            self.notify("web.paste.cut");
        }
        Ok(())
    }
}

/// `text` for a page: every kind of line break as one, tabs kept, no other control character.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                chars.next_if_eq(&'\n');
                out.push('\n');
            }
            '\n' | '\t' => out.push(c),
            c if !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out
}

/// `text` as it can be typed into any field: line breaks and tabs become one space, other
/// control characters go, at most [`MAX_TYPED`] characters.
fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(MAX_TYPED));
    let text = text.trim_end_matches(['\r', '\n']);
    for c in text.chars().take(MAX_TYPED) {
        match c {
            '\n' | '\r' | '\t' if !out.ends_with(' ') => out.push(' '),
            c if !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_keeps_its_lines_and_loses_what_steers_a_terminal() {
        assert_eq!(plain("a\r\nb\rc\n\td"), "a\nb\nc\n\td");
        assert_eq!(plain("a\u{1b}[31mb\u{0}\u{85}"), "a[31mb");
        assert_eq!(plain("مرحبا\nبك 😀"), "مرحبا\nبك 😀");
    }

    #[test]
    fn a_pasted_text_never_sends_a_form() {
        assert_eq!(one_line("geheim\n"), "geheim");
        assert_eq!(one_line("Zeile 1\r\nZeile 2\tC"), "Zeile 1 Zeile 2 C");
        assert_eq!(one_line("a\u{1b}[31mb\u{0}"), "a[31mb");
        assert_eq!(one_line("مرحبا 😀"), "مرحبا 😀");
        assert_eq!(one_line(&"x".repeat(MAX_TYPED + 5)).len(), MAX_TYPED);
    }
}
