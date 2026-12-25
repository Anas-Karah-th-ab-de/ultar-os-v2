//! What an app asks of its window for itself, not for a widget: the clipboard text for its
//! own text (the editor), and the pointer over pictures it draws itself.

use super::{UiWindow, MAX_UNHANDLED, TEXT_MIME};
use crate::client::ClientError;
use crate::proto::Request;
use ultar_ui::event::Event as UiEvent;

/// The app's own input.
#[derive(Default)]
pub(super) struct AppInput {
    /// The paste in progress was asked for by the app ([`UiWindow::request_paste`]).
    pub(super) paste: bool,
    /// Clipboard text the app asked for, once it arrived.
    pub(super) pasted: Option<String>,
    /// Pointer presses, releases, scrolls and moves with a button held, oldest first.
    pub(super) pointer_events: Vec<UiEvent>,
    /// A pointer button is held.
    pub(super) held: bool,
    /// Touch contacts (down, move, up, cancel), oldest first.
    pub(super) touch_events: Vec<UiEvent>,
    /// What it drags, and what is dragged over it ([`super::drag`]).
    pub(super) drags: super::drag::Drags,
    /// The app follows the person's look itself (`UiWindow::set_follow_look`).
    pub(super) own_look: bool,
    /// Another device's entry on the clipboard and when the window learnt of it
    /// (`Event::SelectionOrigin`, OFFEN-PLAN 6.10).
    pub(super) origin: Option<(crate::proto::ClipOrigin, std::time::Instant)>,
    /// Answers for the window's operating tree (`ui_tree.rs`).
    pub(super) tree: super::tree::TreeTeller,
    /// The compositor was told that the window is being watched.
    awake: bool,
}

impl UiWindow {
    /// The window shows something that is watched without touching anything (a film, the
    /// camera's picture): while it can be seen the screen stays lit and nothing is locked.
    /// Said only when it changes, so an app may call it every turn.
    pub fn keep_awake(&mut self, on: bool) -> Result<(), ClientError> {
        if self.app.awake == on {
            return Ok(());
        }
        self.app.awake = on;
        let surface = self.window.surface();
        self.client.send(&Request::KeepAwake { surface, on })
    }

    /// Another device's entry on the clipboard: its device, kind, size and age now (`None`:
    /// the clipboard holds a copy made on this device, or nothing). A paste menu names the
    /// device with it ("Paste from KM One").
    pub fn clipboard_origin(&self) -> Option<crate::proto::ClipOrigin> {
        let (origin, at) = self.app.origin.as_ref()?;
        let since = u32::try_from(at.elapsed().as_secs()).unwrap_or(u32::MAX);
        Some(crate::proto::ClipOrigin {
            age_s: origin.age_s.saturating_add(since),
            ..origin.clone()
        })
    }

    /// Takes `Event::SelectionOrigin`; `true` when `event` was one. The widget tree learns
    /// the origin as well, so every text field's menu says "Paste from <device>"
    /// ([`ultar_ui::ui::Ui::set_paste_from`]); with any other event only its age is brought up
    /// to date.
    pub(super) fn note_origin(&mut self, event: &crate::proto::Event) -> bool {
        let taken = match event {
            crate::proto::Event::SelectionOrigin(origin) => {
                self.app.origin = origin.clone().map(|o| (o, std::time::Instant::now()));
                true
            }
            _ => false,
        };
        if taken || self.app.origin.is_some() {
            let from = self.clipboard_origin().map(|o| ultar_ui::ui::PasteFrom {
                device: o.device,
                image: o.image,
                size: o.size,
                age_s: o.age_s,
            });
            self.ui.set_paste_from(from);
        }
        taken
    }

    /// Pointer presses, releases, scrolls and moves with a button held since the last call,
    /// oldest first (the widget tree handled them too). An app that draws a picture itself
    /// (the editor's text) places its caret and selection with them.
    pub fn take_pointer_events(&mut self) -> Vec<UiEvent> {
        std::mem::take(&mut self.app.pointer_events)
    }

    /// Touch contacts since the last call, oldest first (the widget tree handled them too). An
    /// app that draws a picture itself (the PDF reader) pans and pinches with them.
    pub fn take_touch_events(&mut self) -> Vec<UiEvent> {
        std::mem::take(&mut self.app.touch_events)
    }

    /// Asks the compositor for the clipboard text for the app itself (not for a field);
    /// it arrives with [`UiWindow::take_pasted`].
    pub fn request_paste(&mut self) -> Result<(), ClientError> {
        if self.app.drags.reading() {
            return Ok(());
        }
        self.pasting = Some(Vec::new());
        self.app.paste = true;
        self.client.send(&Request::ReadSelection {
            serial: self.serial,
            mime: TEXT_MIME.to_owned(),
        })
    }

    /// The clipboard text asked for with [`UiWindow::request_paste`], once it arrived.
    pub fn take_pasted(&mut self) -> Option<String> {
        self.app.pasted.take()
    }

    pub(super) fn note_pointer(&mut self, event: &UiEvent) {
        if matches!(
            event,
            UiEvent::TouchDown { .. }
                | UiEvent::TouchMove { .. }
                | UiEvent::TouchUp { .. }
                | UiEvent::TouchCancel { .. }
        ) {
            if self.app.touch_events.len() >= MAX_UNHANDLED {
                self.app.touch_events.remove(0);
            }
            self.app.touch_events.push(*event);
            return;
        }
        let keep = match event {
            UiEvent::PointerDown { .. } => {
                self.app.held = true;
                true
            }
            UiEvent::PointerUp { .. } => {
                self.app.held = false;
                true
            }
            UiEvent::Scroll { .. } => true,
            UiEvent::PointerMove { .. } => self.app.held,
            _ => false,
        };
        if keep {
            if self.app.pointer_events.len() >= MAX_UNHANDLED {
                self.app.pointer_events.remove(0);
            }
            self.app.pointer_events.push(*event);
        }
    }
}
