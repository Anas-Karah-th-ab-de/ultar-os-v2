//! What an app asks of its window for itself, not for a widget: the clipboard text for its
//! own text (the editor), what the person types into it, and the pointer over pictures it
//! draws itself.

use super::{text_input, UiWindow, MAX_UNHANDLED, TEXT_MIME};
use crate::client::ClientError;
use crate::proto::Request;
use std::time::{Duration, Instant};
use ultar_ui::event::{Action, Event as UiEvent, Key, Modifiers};
use ultar_ui::finger::{Act, Finger, Rested};

/// How long a window waits for the compositor's answer to [`UiWindow::activation_token`].
const TOKEN_WAIT: Duration = Duration::from_millis(300);
/// Most characters of typed text that wait for the app as keys.
const MAX_TYPED: usize = 1024;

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
    /// What a finger does as the pointer (`UiWindow::set_finger`).
    hand: Option<Finger>,
    /// The app's own text is typed into now (`UiWindow::set_typing`).
    pub(super) typing: bool,
    /// A finger touched the window.
    pub(super) finger: bool,
    /// What it drags, and what is dragged over it ([`super::drag`]).
    pub(super) drags: super::drag::Drags,
    /// The app follows the person's look itself (`UiWindow::set_follow_look`).
    pub(super) own_look: bool,
    /// Another device's entry on the clipboard and when the window learnt of it
    /// (`Event::SelectionOrigin`, OFFEN-PLAN 6.10).
    pub(super) origin: Option<(crate::proto::ClipOrigin, Instant)>,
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
                self.app.origin = origin.clone().map(|o| (o, Instant::now()));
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

    /// The app draws a picture itself and knows the pointer alone: what a finger does on it
    /// comes with [`UiWindow::take_pointer_events`] as well – a tap as a click, a moving finger as
    /// the wheel, one that rested as `rested` says. `turn`: how far one turn of the wheel moves
    /// the picture (points); an app may say it every time round. Without this, and without
    /// [`UiWindow::take_touch_events`], a finger does nothing in the picture.
    pub fn set_finger(&mut self, rested: Rested, turn: f32) {
        let new = || Finger::new(rested);
        self.app.hand.get_or_insert_with(new).set_turn(turn);
    }

    /// Pointer presses, releases, scrolls and moves with a button held since the last call,
    /// oldest first (the widget tree handled them too). An app that draws a picture itself
    /// (the editor's text) places its caret and selection with them.
    pub fn take_pointer_events(&mut self) -> Vec<UiEvent> {
        self.app.finger_did(|hand| hand.rests(Instant::now()));
        std::mem::take(&mut self.app.pointer_events)
    }

    /// Touch contacts since the last call, oldest first (the widget tree handled them too). An
    /// app that draws a picture itself (the PDF reader) pans and pinches with them.
    pub fn take_touch_events(&mut self) -> Vec<UiEvent> {
        std::mem::take(&mut self.app.touch_events)
    }

    /// The app draws its text itself and is typed into now (`on`) or not: the on-screen
    /// keyboard comes for it as for a text field, once a finger touched the window. What it
    /// types arrives with [`UiWindow::take_unhandled_keys`].
    pub fn set_typing(&mut self, on: bool) {
        self.app.typing = on;
    }

    /// The kind of text typed into now: the focused field's, or the app's own text.
    pub(super) fn typed_into(&self) -> Option<u8> {
        let own = self.app.typing && self.app.finger;
        text_input::focused(&self.ui).or(own.then_some(text_input::TEXT))
    }

    /// An activation token for what the person just did in this window (the last key, button or
    /// touch): handed over with the start of another app, whose window then comes up with the
    /// keyboard. One action buys one token; without one (`None`) the other window opens inactive,
    /// as everything that opens by itself.
    pub fn activation_token(&mut self) -> Result<Option<u64>, ClientError> {
        self.client.activation(self.serial, TOKEN_WAIT)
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

    /// Text the compositor typed as a whole: the Arabic key that writes two letters, a composed
    /// accent, the on-screen keyboard, the viewer of a remote session. The focused field takes
    /// it like a paste. An app that draws its text itself has no field: there every character
    /// is the key that types it.
    pub(super) fn typed(&mut self, text: &str) -> Vec<Action> {
        if text_input::in_field(&self.ui) {
            return self.ui.paste(text);
        }
        let press = |c| UiEvent::Key {
            key: match c {
                '\n' | '\r' => Key::Enter,
                '\t' => Key::Tab,
                ' ' => Key::Space,
                c => Key::Char(c),
            },
            modifiers: Modifiers::default(),
        };
        let keys = text.chars().map(press);
        keys.flat_map(|key| self.feed(key, MAX_TYPED)).collect()
    }

    /// Something the person did, for the widget tree: the app's own keys
    /// ([`UiWindow::set_shortcuts`]) pass it, and a key it does not use waits for the app, at
    /// most `room` of them ([`UiWindow::take_unhandled_keys`]).
    pub(super) fn feed(&mut self, event: UiEvent, room: usize) -> Vec<Action> {
        let free = self.unhandled.len() < room;
        if free && self.shortcuts.is_some_and(|f| f(&event)) {
            self.key_input = true;
            self.unhandled.push(event);
            return Vec::new();
        }
        let key = matches!(event, UiEvent::Key { .. });
        if !matches!(event, UiEvent::Modifiers { .. }) {
            self.key_input = key;
        }
        let response = self.ui.handle(event);
        if key && free && !response.consumed {
            self.unhandled.push(event);
        }
        response.actions
    }

    pub(super) fn note_pointer(&mut self, event: &UiEvent) {
        if matches!(
            event,
            UiEvent::TouchDown { .. }
                | UiEvent::TouchMove { .. }
                | UiEvent::TouchUp { .. }
                | UiEvent::TouchCancel { .. }
        ) {
            self.app.finger = true;
            if self.app.touch_events.len() >= MAX_UNHANDLED {
                self.app.touch_events.remove(0);
            }
            self.app.touch_events.push(*event);
            let now = Instant::now();
            self.app.finger_did(|hand| hand.touch(event, now));
            return;
        }
        self.app.keep_pointer(*event);
    }
}

impl AppInput {
    /// Keeps what the finger did as the pointer's events, for an app that knows no fingers.
    fn finger_did(&mut self, did: impl FnOnce(&mut Finger) -> Vec<Act>) {
        let Some(mut hand) = self.hand.take() else {
            return;
        };
        for act in did(&mut hand) {
            self.keep_pointer(hand.event(act));
        }
        self.hand = Some(hand);
    }

    /// Keeps a pointer event for the app, if it is one.
    fn keep_pointer(&mut self, event: UiEvent) {
        let keep = match event {
            UiEvent::PointerDown { .. } => {
                self.held = true;
                true
            }
            UiEvent::PointerUp { .. } => {
                self.held = false;
                true
            }
            UiEvent::Scroll { .. } => true,
            UiEvent::PointerMove { .. } => self.held,
            _ => false,
        };
        if keep {
            if self.pointer_events.len() >= MAX_UNHANDLED {
                self.pointer_events.remove(0);
            }
            self.pointer_events.push(event);
        }
    }
}
