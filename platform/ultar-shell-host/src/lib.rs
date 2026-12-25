//! `ultar-shell-host` – the compositor side shared by the shells of Ultar OS (area 5,
//! platform): one connection with several surfaces, each running a widget tree; input is
//! translated for the toolkit, swipes are recognised, damaged pixels are committed.
//!
//! It holds no view of its own: the desktop shell (`ultar-desktop`) and the phone shell
//! (`ultar-mobile`) each bring their trees through [`Tree`], so the two stay separate.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]

pub mod helper;
pub mod sign;
mod surface;
pub mod talk;

pub use surface::HostSurface;

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::IncomingRequest;
use ultar_surface::client::{Client, ClientError, Window, WindowConfig};
use ultar_surface::proto::{Event, Request, SurfaceId, TreeEvent};
use ultar_ui::event::{Action, Event as UiEvent, Key, Modifiers, PointerButton};
use ultar_ui::geom::Size;
use ultar_ui::ui::{NodeId, Ui};

/// How far a press must travel to be reported as a swipe (logical points).
pub const SWIPE_MIN: f32 = 24.0;
/// Most surfaces one program shows.
pub const MAX_SURFACES: usize = 8;

/// A widget tree a surface shows (the shell's own view type around a [`Ui`]).
pub trait Tree {
    /// The tree.
    fn ui(&self) -> &Ui;
    /// The tree, for changes.
    fn ui_mut(&mut self) -> &mut Ui;
    /// The node of this tree that is the same control as node `id` of `old`, the tree it
    /// replaces: a press, hover or drag there carries over ([`Ui::carry_input`]). The
    /// standard names none (a bare tree knows no meaning of its nodes).
    fn same_node(&self, _old: &Self, _id: NodeId) -> Option<NodeId> {
        None
    }
}

impl Tree for Ui {
    fn ui(&self) -> &Ui {
        self
    }
    fn ui_mut(&mut self) -> &mut Ui {
        self
    }
}

/// What happened.
#[derive(Debug, Clone, PartialEq)]
pub enum HostEvent {
    /// A tree's action.
    Action(SurfaceId, Action),
    /// A key the tree did not use (Esc of a sheet, Enter of a panel).
    Key(SurfaceId, Key, Modifiers),
    /// The secondary button or the menu key on a node, and where (the pointer, or the middle
    /// of the focused node for the menu key; logical points of the surface).
    Menu(SurfaceId, NodeId, ultar_ui::geom::Point),
    /// A primary press on nothing operable that was released elsewhere: the distance
    /// (swipe up on the phone's home screen or lock screen).
    Swipe(SurfaceId, ultar_ui::geom::Point),
    /// A surface got a new size from the compositor (the program builds it again).
    Resized(SurfaceId, Size),
    /// A compositor event that is not for one tree (window list, shell key, lock …).
    Compositor(Event),
    /// The clipboard's text the program asked for ([`Host::read_clipboard`]); empty when there
    /// is none, or the compositor gave none.
    Clipboard(String),
}

/// One connection and its surfaces.
pub struct Host<T: Tree> {
    /// The connection.
    pub client: Client,
    surfaces: BTreeMap<SurfaceId, HostSurface<T>>,
    started: Instant,
    serial: Option<u32>,
    caps_lock: bool,
    press: Option<Press>,
    /// The kind of each surface's focused text field last told to the compositor.
    text_fields: BTreeMap<SurfaceId, u8>,
    /// The clipboard's text as it arrives (`None`: not asked for).
    reading: Option<Vec<u8>>,
    /// Who waits for the activation tokens on their way, in the order they were asked for: a
    /// caller on the bus ([`Host::sign_for`]), else the program itself.
    tokens: VecDeque<Option<IncomingRequest>>,
}

/// Longest clipboard text taken ([`Host::read_clipboard`]), in bytes; the rest is left out.
pub const MAX_CLIPBOARD: usize = 64 * 1024;

impl<T: Tree> std::fmt::Debug for Host<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host")
            .field("surfaces", &self.surfaces.len())
            .finish_non_exhaustive()
    }
}

impl<T: Tree> Host<T> {
    /// Connects (retrying while a restarting compositor comes back).
    pub fn connect(path: &Path, app_id: &str) -> Result<Host<T>, ClientError> {
        let mut client = Client::connect_retry(path, app_id, 50, Duration::from_millis(100))?;
        client.tell_trees()?;
        Ok(Host::with_client(client))
    }

    /// A host over a connection.
    pub fn with_client(client: Client) -> Host<T> {
        Host {
            client,
            surfaces: BTreeMap::new(),
            started: Instant::now(),
            serial: None,
            caps_lock: false,
            press: None,
            text_fields: BTreeMap::new(),
            reading: None,
            tokens: VecDeque::new(),
        }
    }

    /// Opens a surface showing `view`; `fixed` is its size when the compositor leaves it
    /// to the client (popups).
    pub fn open(
        &mut self,
        config: &WindowConfig,
        view: T,
        fixed: Option<Size>,
    ) -> Result<SurfaceId, ClientError> {
        if self.surfaces.len() >= MAX_SURFACES {
            return Err(ClientError::InvalidSize);
        }
        let window = Window::create(&mut self.client, config)?;
        let id = window.surface();
        self.surfaces.insert(
            id,
            HostSurface::new(window, view, fixed, config.translucent),
        );
        Ok(id)
    }

    /// Shows another tree in a surface.
    pub fn replace(&mut self, id: SurfaceId, view: T, fixed: Option<Size>) {
        if let Some(s) = self.surfaces.get_mut(&id) {
            s.replace(view, fixed);
        }
    }

    /// Removes a surface.
    pub fn close(&mut self, id: SurfaceId) -> Result<(), ClientError> {
        match self.surfaces.remove(&id) {
            Some(s) => s.window.destroy(&mut self.client),
            None => Ok(()),
        }
    }

    /// A surface's tree.
    pub fn view(&self, id: SurfaceId) -> Option<&T> {
        self.surfaces.get(&id).map(|s| &s.view)
    }

    /// A surface's tree, for changes.
    pub fn view_mut(&mut self, id: SurfaceId) -> Option<&mut T> {
        self.surfaces.get_mut(&id).map(|s| &mut s.view)
    }

    /// A surface.
    pub fn surface(&self, id: SurfaceId) -> Option<&HostSurface<T>> {
        self.surfaces.get(&id)
    }

    /// The serial of the user's last press or key (for activation tokens).
    pub fn last_serial(&self) -> Option<u32> {
        self.serial
    }

    /// Caps Lock was on at the last key.
    pub fn caps_lock(&self) -> bool {
        self.caps_lock
    }

    /// Asks for an activation token for the last user action (answer: `ActivationToken`).
    pub fn request_activation(&mut self) -> Result<bool, ClientError> {
        match self.serial {
            Some(serial) => {
                self.client.send(&Request::RequestActivation { serial })?;
                self.tokens.push_back(None);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Asks for the clipboard's text for the program itself, for the person's last press or key;
    /// it comes as [`HostEvent::Clipboard`]. `false`: nothing was pressed yet, or it is on its
    /// way. Only for programs with the shell right: the compositor answers them with nothing
    /// when the keyboard is elsewhere by now; another client would lose its connection.
    pub fn read_clipboard(&mut self) -> Result<bool, ClientError> {
        let Some(serial) = self.serial.filter(|_| self.reading.is_none()) else {
            return Ok(false);
        };
        self.client.send(&Request::ReadSelection {
            serial,
            mime: ultar_surface::ui::TEXT_MIME.to_owned(),
        })?;
        self.reading = Some(Vec::new());
        Ok(true)
    }

    /// Takes an answer to [`Host::read_clipboard`]; `None`: the event is none.
    fn clipboard(&mut self, event: &Event) -> Option<Option<String>> {
        let text = self.reading.as_mut()?;
        match event {
            Event::Data { data, last, .. } => {
                let room = MAX_CLIPBOARD.saturating_sub(text.len());
                text.extend_from_slice(&data[..data.len().min(room)]);
                if !*last {
                    return Some(None);
                }
            }
            Event::TransferCancelled { .. } => text.clear(),
            _ => return None,
        }
        let text = self.reading.take().unwrap_or_default();
        Some(Some(String::from_utf8_lossy(&text).into_owned()))
    }

    /// Milliseconds since the host started (the trees' clock).
    pub fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Waits up to `timeout` for one compositor event and handles it; advances the trees'
    /// clocks and draws.
    pub fn dispatch(&mut self, timeout: Option<Duration>) -> Result<Vec<HostEvent>, ClientError> {
        let now = self.now_ms();
        let due = |at: u64| Duration::from_millis(at.saturating_sub(now));
        let wakes = self.surfaces.values().flat_map(|s| {
            let ui = s.view.ui().next_wake().map(due);
            [ui, s.teller.wake()]
        });
        let wait = wakes.chain([timeout]).flatten().min();
        let mut out = Vec::new();
        if let Some(event) = self.client.next_event(wait)? {
            // the clocks first: a finger that comes down now has not rested since the last event
            let now = self.now_ms();
            let trees = self.surfaces.values_mut().map(|s| s.view.ui_mut());
            trees.for_each(|ui| ui.advance_to(now));
            self.handle(&event, &mut out)?;
        }
        let now = self.now_ms();
        for (id, s) in self.surfaces.iter_mut() {
            s.view.ui_mut().advance_to(now);
            out.extend(
                s.view
                    .ui_mut()
                    .take_actions()
                    .into_iter()
                    .map(|a| HostEvent::Action(*id, a)),
            );
        }
        self.announce_text_fields()?;
        for s in self.surfaces.values_mut() {
            s.tell_tree(&mut self.client)?;
        }
        self.draw()?;
        Ok(out)
    }

    /// Tells the compositor when a surface's focus enters or leaves a text field (the
    /// on-screen keyboard follows it: the search field, the lock screen's password).
    fn announce_text_fields(&mut self) -> Result<(), ClientError> {
        use ultar_surface::ui::text_input;
        for (id, s) in &self.surfaces {
            let now = text_input::focused(s.view.ui());
            if self.text_fields.get(id).copied() == now {
                continue;
            }
            match now {
                Some(kind) => self.text_fields.insert(*id, kind),
                None => self.text_fields.remove(id),
            };
            self.client.send(&Request::TextInput {
                surface: *id,
                enabled: now.is_some(),
                purpose: now.unwrap_or(text_input::TEXT),
            })?;
        }
        self.text_fields
            .retain(|id, _| self.surfaces.contains_key(id));
        Ok(())
    }

    /// Paints every surface that changed.
    pub fn draw(&mut self) -> Result<(), ClientError> {
        for s in self.surfaces.values_mut() {
            s.draw(&mut self.client)?;
        }
        Ok(())
    }

    /// Remembers the serial of the user's last press, touch or key (activation tokens) and
    /// whether Caps Lock was on at it.
    fn note_press(&mut self, event: &Event) {
        if let Event::Key { modifiers, .. } = event {
            self.caps_lock = modifiers.has(ultar_surface::proto::Modifiers::CAPS_LOCK);
        }
        if let Event::PointerButton {
            serial,
            pressed: true,
            ..
        }
        | Event::Key {
            serial, state: 1, ..
        }
        | Event::TouchDown { serial, .. }
        | Event::ShellKey { serial, .. } = event
        {
            self.serial = Some(*serial);
        }
    }

    /// A buffer came back (`true`: the event was that): its window has it again.
    fn released(&mut self, event: &Event) -> bool {
        let released = matches!(event, Event::BufferReleased { .. });
        released && {
            let _ = self.surfaces.values_mut().any(|s| s.window.handle(event));
            true
        }
    }

    fn handle(&mut self, event: &Event, out: &mut Vec<HostEvent>) -> Result<(), ClientError> {
        if self.released(event) || self.handed_on(event) {
            return Ok(());
        }
        let target = surface_of(event);
        self.note_press(event);
        if let Some(read) = self.clipboard(event) {
            out.extend(read.map(HostEvent::Clipboard));
            return Ok(());
        }
        let Some(id) = target.filter(|id| self.surfaces.contains_key(id)) else {
            out.push(HostEvent::Compositor(event.clone()));
            return Ok(());
        };
        let Some(s) = self.surfaces.get_mut(&id) else {
            return Ok(());
        };
        if let Event::Text { text, .. } = event {
            // Typed on the on-screen keyboard: into the focused field, like a paste.
            let actions = s.view.ui_mut().paste(text);
            out.extend(actions.into_iter().map(|a| HostEvent::Action(id, a)));
            return Ok(());
        }
        if let Event::Tree(event) = event {
            self.serial = s.teller.handle(event, s.view.ui_mut()).or(self.serial);
            return Ok(());
        }
        if s.window.handle(event) {
            if let Event::Configure(c) = event {
                let before = s.view.ui().size();
                s.configure(c)?;
                let after = s.view.ui().size();
                if before != after {
                    out.push(HostEvent::Resized(id, after));
                }
            }
            if let Event::CloseRequested { .. } = event {
                out.push(HostEvent::Compositor(event.clone()));
            }
            return Ok(());
        }
        let Some((ui_event, response)) = s.input(event) else {
            out.push(HostEvent::Compositor(event.clone()));
            return Ok(());
        };
        out.extend(
            response
                .actions
                .into_iter()
                .map(|a| HostEvent::Action(id, a)),
        );
        let taken = response.consumed || s.fingers() > 1;
        let swipe = track_swipe(&mut self.press, id, &ui_event, taken);
        out.extend(swipe);
        if !response.consumed || matches!(ui_event, UiEvent::PointerDown { .. }) {
            unconsumed(id, s, ui_event, response.consumed, out);
        }
        Ok(())
    }
}

/// A primary press that no node took.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    surface: SurfaceId,
    /// The finger; `None`: the pointer.
    finger: Option<u64>,
    /// Where it began.
    start: ultar_ui::geom::Point,
}

/// Remembers where a primary press began that no node took, and reports the distance
/// when the same finger (or the button) goes up at least [`SWIPE_MIN`] away on the same
/// surface. `taken`: a node took it, or it is not the only finger (two are no swipe).
fn track_swipe(
    press: &mut Option<Press>,
    surface: SurfaceId,
    event: &UiEvent,
    taken: bool,
) -> Option<HostEvent> {
    let (finger, end) = match *event {
        UiEvent::PointerDown {
            pos,
            button: PointerButton::Primary,
        } => {
            *press = (!taken).then_some(Press {
                surface,
                finger: None,
                start: pos,
            });
            return None;
        }
        UiEvent::TouchDown { id, pos } => {
            *press = (!taken).then_some(Press {
                surface,
                finger: Some(id),
                start: pos,
            });
            return None;
        }
        UiEvent::PointerUp { pos, .. } => (None, pos),
        UiEvent::TouchUp { id, pos } => (Some(id), pos),
        UiEvent::TouchCancel { .. } => {
            *press = None;
            return None;
        }
        _ => return None,
    };
    let began = press.take_if(|p| p.finger == finger)?;
    let delta = ultar_ui::geom::Point::new(end.x - began.start.x, end.y - began.start.y);
    (began.surface == surface && delta.x.abs().max(delta.y.abs()) >= SWIPE_MIN)
        .then_some(HostEvent::Swipe(surface, delta))
}

/// The surface an event is for.
fn surface_of(event: &Event) -> Option<SurfaceId> {
    Some(match event {
        Event::Configure(c) => c.surface,
        Event::FrameDone { surface, .. }
        | Event::PointerEnter { surface, .. }
        | Event::PointerLeave { surface }
        | Event::PointerMotion { surface, .. }
        | Event::PointerButton { surface, .. }
        | Event::PointerAxis { surface, .. }
        | Event::KeyboardFocus { surface, .. }
        | Event::Key { surface, .. }
        | Event::TouchDown { surface, .. }
        | Event::TouchMove { surface, .. }
        | Event::TouchUp { surface, .. }
        | Event::TouchCancel { surface }
        | Event::Text { surface, .. }
        | Event::Tree(TreeEvent::Wanted { surface, .. } | TreeEvent::Act { surface, .. })
        | Event::CloseRequested { surface } => *surface,
        _ => return None,
    })
}

/// Keys the surface did not use go to the app; the menu key and a secondary press ask for
/// the context menu of the focused or pressed node.
fn unconsumed<T: Tree>(
    id: SurfaceId,
    s: &HostSurface<T>,
    ui_event: UiEvent,
    consumed: bool,
    out: &mut Vec<HostEvent>,
) {
    match ui_event {
        UiEvent::Key { key, modifiers } if !consumed => {
            if key == Key::Menu {
                if let Some(node) = s.view.ui().focused() {
                    let at = s
                        .view
                        .ui()
                        .rect(node)
                        .map_or(ultar_ui::geom::Point::new(0.0, 0.0), |r| {
                            ultar_ui::geom::Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
                        });
                    out.push(HostEvent::Menu(id, node, at));
                }
            }
            out.push(HostEvent::Key(id, key, modifiers));
        }
        UiEvent::PointerDown {
            pos,
            button: PointerButton::Secondary,
        } => {
            if let Some(node) = s.view.ui().node_at(pos) {
                out.push(HostEvent::Menu(id, node, pos));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_ui::geom::Point;

    const HOME: SurfaceId = SurfaceId(3);

    fn down(id: u64, x: f32, y: f32) -> UiEvent {
        UiEvent::TouchDown {
            id,
            pos: Point::new(x, y),
        }
    }

    fn up(id: u64, x: f32, y: f32) -> UiEvent {
        UiEvent::TouchUp {
            id,
            pos: Point::new(x, y),
        }
    }

    /// The swipes of `events`, each with whether it is taken.
    fn swipes(events: &[(UiEvent, bool)]) -> Vec<(f32, f32)> {
        let mut press = None;
        let mut found = Vec::new();
        for (event, taken) in events {
            match track_swipe(&mut press, HOME, event, *taken) {
                Some(HostEvent::Swipe(id, delta)) => {
                    assert_eq!(id, HOME);
                    found.push((delta.x, delta.y));
                }
                Some(other) => panic!("{other:?}"),
                None => {}
            }
        }
        found
    }

    #[test]
    fn a_finger_swipes_as_the_pointer_does() {
        let up_the_screen = [(down(4, 100.0, 500.0), false), (up(4, 104.0, 300.0), false)];
        assert_eq!(swipes(&up_the_screen), [(4.0, -200.0)]);
        let a_tap = [(down(4, 100.0, 500.0), false), (up(4, 104.0, 495.0), false)];
        assert_eq!(swipes(&a_tap), []);
        let on_a_button = [(down(4, 100.0, 500.0), true), (up(4, 100.0, 300.0), false)];
        assert_eq!(swipes(&on_a_button), []);
    }

    #[test]
    fn two_fingers_and_a_cancelled_touch_are_no_swipe() {
        let two = [
            (down(1, 100.0, 500.0), false),
            (down(2, 200.0, 500.0), true),
            (up(1, 100.0, 300.0), true),
            (up(2, 200.0, 300.0), false),
        ];
        assert_eq!(swipes(&two), []);
        let cancelled = [
            (down(1, 100.0, 500.0), false),
            (UiEvent::TouchCancel { id: 1 }, false),
            (up(1, 100.0, 300.0), false),
        ];
        assert_eq!(swipes(&cancelled), []);
    }
}
