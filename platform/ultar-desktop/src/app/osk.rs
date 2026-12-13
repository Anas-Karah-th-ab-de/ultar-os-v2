//! The on-screen keyboard program (`ultar-osk`): learns from the compositor whether a text
//! field is focused (`ImeState`), shows itself as the *input panel* when the settings want
//! it, and sends what is typed to that field (`ImeCommit`, `ImeKey`). It has no other way
//! to reach an app: the compositor checks the right `ui.input-method` and that the panel
//! is shown, and passes text only to the focused field.

use super::{AppError, Options};
use crate::host::{Host, HostEvent};
use crate::osk::dpad::Dir;
use crate::osk::{view, Keyboard, OskSettings, Out, Special, FOLLOWED};
use crate::view::{Look, Target};
use std::time::Duration;
use ultar_bus::messages::devices::Capabilities;
use ultar_bus::messages::settings::{Changed, Get};
use ultar_bus::{Client, ClientOptions, TypedSubscription};
use ultar_surface::client::WindowConfig;
use ultar_surface::proto::{Event, ImeKey, Request, Role, SurfaceId};
use ultar_ui::event::{ActionKind, Event as UiEvent, Key};
use ultar_ui::geom::Size;
use ultar_ui::tokens::ThemeKind;

/// Application id of the keyboard.
pub const APP_ID: &str = "org.ultar.osk";
/// How long one settings read may take.
const BUS_WAIT: Duration = Duration::from_secs(2);
/// The size the panel is built at before the compositor sends its own.
const FIRST_SIZE: Size = Size::new(800.0, 320.0);

/// The running keyboard.
pub struct OskApp {
    host: Host,
    /// The keyboard's state (tests).
    pub keyboard: Keyboard,
    look: Look,
    surface: Option<SurfaceId>,
    size: Size,
    changes: Option<TypedSubscription<Changed>>,
    devices: Option<TypedSubscription<Capabilities>>,
    dirty: bool,
    /// What the shown tree was built for (keys, page, language, suggestions, size): a change of
    /// anything else - the D-pad's cursor, a letter typed - only moves the focus ring. Building
    /// the whole tree again for each key was slow on the TV box (CPU drawing, Cortex-A7).
    built: Option<String>,
}

impl std::fmt::Debug for OskApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OskApp")
            .field("keyboard", &self.keyboard)
            .finish_non_exhaustive()
    }
}

impl OskApp {
    /// Connects to the compositor and the bus and reads the settings; `dpad` for a TV remote
    /// (the D-pad moves over the keys, [`Keyboard::dpad`]).
    pub fn start(options: &Options, dpad: bool) -> Result<OskApp, AppError> {
        let mut host = Host::connect(&options.compositor, APP_ID)?;
        if dpad {
            host.key_filter = Some(dpad_key);
        }
        let client = options
            .bus
            .as_deref()
            .and_then(|p| Client::connect(p, ClientOptions::named(APP_ID)).ok());
        let mut settings = OskSettings::default();
        if let Some(c) = &client {
            for key in FOLLOWED {
                let reply = c.call(&Get { key: key.into() }, BUS_WAIT);
                if let Some(value) = reply.ok().and_then(|r| r.value) {
                    settings.apply(key, &value);
                }
            }
        }
        let theme = if options.light {
            ThemeKind::Light
        } else {
            ThemeKind::Dark
        };
        let mut look = Look::new(options.lang, theme);
        if let Some(c) = &client {
            super::look_follow::read(c, &mut look);
        }
        let mut keyboard = Keyboard::new(settings);
        keyboard.dpad = dpad;
        Ok(OskApp {
            host,
            keyboard,
            look,
            surface: None,
            size: FIRST_SIZE,
            changes: client.as_ref().and_then(|c| c.subscribe::<Changed>().ok()),
            devices: client
                .as_ref()
                .and_then(|c| c.subscribe::<Capabilities>().ok()),
            dirty: true,
            built: None,
        })
    }

    /// Runs until `stop`.
    pub fn run(&mut self, stop: &dyn Fn() -> bool) -> Result<(), AppError> {
        while !stop() {
            self.turn()?;
        }
        Ok(())
    }

    /// One turn: compositor events, then the bus, then show, hide or rebuild.
    pub fn turn(&mut self) -> Result<(), AppError> {
        for event in self.host.dispatch(Some(Duration::from_millis(250)))? {
            self.event(event)?;
        }
        self.bus();
        self.show()?;
        self.host.draw()?;
        Ok(())
    }

    fn bus(&mut self) {
        while let Some(Ok(Some(c))) = self.changes.as_ref().map(|s| s.try_recv()) {
            if super::look_follow::apply(&mut self.look, &c.key, &c.value) {
                self.dirty = true;
            }
            if self.keyboard.setting(&c.key, &c.value) {
                self.dirty = true;
            }
        }
        while let Some(Ok(Some(caps))) = self.devices.as_ref().map(|s| s.try_recv()) {
            self.keyboard.hardware = caps.has("keyboard");
            self.dirty = true;
        }
    }

    fn event(&mut self, event: HostEvent) -> Result<(), AppError> {
        match event {
            HostEvent::Compositor(Event::ImeState { active, purpose }) => {
                self.keyboard.ime_state(active, purpose);
                self.dirty = true;
            }
            HostEvent::Resized(_, size) => {
                self.size = size;
                self.dirty = true;
            }
            HostEvent::Key(_, key, _) => {
                let dir = match key {
                    Key::ArrowUp => Some(Dir::Up),
                    Key::ArrowDown => Some(Dir::Down),
                    Key::ArrowLeft => Some(Dir::Left), // physical
                    Key::ArrowRight => Some(Dir::Right), // physical
                    _ => None,
                };
                let out = match dir {
                    Some(dir) => {
                        self.keyboard.step(dir);
                        Vec::new()
                    }
                    None if key == Key::Enter => self.keyboard.press_cursor(),
                    None => Vec::new(),
                };
                self.send(&out)?;
                self.dirty = true;
            }
            HostEvent::Action(id, action) if action.kind == ActionKind::Activated => {
                let target = self
                    .host
                    .view(id)
                    .and_then(|v| v.target(action.node))
                    .cloned();
                let out = match target {
                    Some(Target::OskKey(r, i)) => {
                        let act = self
                            .keyboard
                            .rows()
                            .get(r)
                            .and_then(|row| row.keys.get(i))
                            .map(|k| k.act.clone());
                        act.map(|a| self.keyboard.press(&a)).unwrap_or_default()
                    }
                    Some(Target::OskSuggestion(i)) => {
                        let word = self.keyboard.suggestions().get(i).copied();
                        word.map(|w| self.keyboard.choose(w)).unwrap_or_default()
                    }
                    _ => Vec::new(),
                };
                self.send(&out)?;
                self.dirty = true;
            }
            _ => {}
        }
        Ok(())
    }

    /// Sends what was typed to the focused field.
    fn send(&mut self, out: &[Out]) -> Result<(), AppError> {
        for o in out {
            let request = match o {
                Out::Commit(text) => Request::ImeCommit { text: text.clone() },
                Out::Key(Special::Backspace) => Request::ImeKey {
                    key: ImeKey::Backspace,
                },
                Out::Key(Special::Enter) => Request::ImeKey { key: ImeKey::Enter },
            };
            self.host.client.send(&request)?;
        }
        Ok(())
    }

    /// Everything the tree shows apart from the focus ring.
    fn shape(&self) -> String {
        let k = &self.keyboard;
        let rows: Vec<String> = k
            .rows()
            .iter()
            .map(|r| {
                r.keys
                    .iter()
                    .map(|key| format!("{:?}{}", key.act, key.label))
                    .collect()
            })
            .collect();
        let words = if k.dpad {
            String::new()
        } else {
            k.suggestions().join(" ")
        };
        format!(
            "{:?}|{:?}|{:?}|{}|{}|{:?}|{:?}|{}|{}",
            k.lang,
            k.page,
            k.shift,
            rows.join("/"),
            words,
            self.size,
            self.look.theme,
            self.look.high_contrast,
            self.look.scale
        )
    }

    /// Opens the panel when it should be seen, closes it when not, rebuilds it after a
    /// change.
    fn show(&mut self) -> Result<(), AppError> {
        // the translations are parsed only when the panel is built (every turn cost ~3 % CPU
        // on the TV box while the keyboard was hidden)
        let tr = || crate::i18n::translator_or_keys(self.look.lang);
        match (self.keyboard.visible(), self.surface) {
            (true, None) => {
                self.built = Some(self.shape());
                let built = view::build(&self.keyboard, self.look, self.size, &tr())?;
                let config = WindowConfig::with_role(Role::InputPanel, "keyboard", false);
                self.surface = Some(self.host.open(&config, built, None)?);
            }
            (true, Some(surface)) if self.dirty => {
                let shape = self.shape();
                if self.built.as_ref() == Some(&shape) {
                    // the same keys: only the D-pad's focus ring moves
                    if self.keyboard.dpad {
                        let (r, i) =
                            crate::osk::dpad::clamp(&self.keyboard.rows(), self.keyboard.cursor);
                        if let Some(view) = self.host.view_mut(surface) {
                            if let Some(node) = view.node(&Target::OskKey(r, i)) {
                                let _ = view.ui.focus_with_ring(node);
                            }
                        }
                    }
                } else {
                    let built = view::build(&self.keyboard, self.look, self.size, &tr())?;
                    self.host.replace(surface, built, None);
                    self.built = Some(shape);
                }
            }
            (false, Some(surface)) => {
                self.host.close(surface)?;
                self.surface = None;
                self.built = None;
            }
            _ => {}
        }
        self.dirty = false;
        Ok(())
    }
}

/// The keys of a remote's D-pad the keyboard handles itself (the compositor sends them here
/// with `--dpad` only while the panel is shown).
fn dpad_key(event: &UiEvent) -> bool {
    matches!(
        event,
        UiEvent::Key {
            key: Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::Enter, // physical
            ..
        }
    )
}

/// Runs the keyboard (`dpad`: on a TV remote).
pub fn run(options: &Options, dpad: bool, stop: &dyn Fn() -> bool) -> Result<(), AppError> {
    let mut app = OskApp::start(options, dpad)?;
    app.run(stop)
}
