//! The browser window on the compositor: one toplevel surface (`ultar-surface`), the
//! window tree painted by `ultar-ui` (page pixels included, as the page picture) into a
//! BGRX canvas and presented through the compositor's shared buffers. One thread waits on
//! the compositor socket and the engine socket together.

use crate::app::{AppError, Browser};
use crate::engine::{KeyInput, WebEngine};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::fmt;
use std::os::fd::BorrowedFd;
use std::time::{Duration, Instant};
use ultar_surface::client::{Client, ClientError, Window, WindowConfig};
use ultar_surface::proto::{Configure, Event, Modifiers as WireModifiers, Request};
use ultar_surface::ui::{device_size, Contacts};
use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::Size;

/// Addresses other apps open with this browser while it runs.
pub trait Addresses {
    /// Readable when one arrived.
    fn fd(&self) -> BorrowedFd<'_>;
    /// The next one, with the compositor's token of the action that opened it.
    fn take(&mut self) -> Option<(String, Option<u64>)>;
}

/// Default compositor socket.
pub const DEFAULT_SOCKET: &str = "/run/ultar/ui/compositor.sock";
/// The application identifier at the compositor: the desktop shell's name of the browser, so the
/// window belongs to the browser's bar button (found in VMware: a second, nameless button appeared).
pub const APP_ID: &str = "org.ultar.browser";
/// Longest wait without any event (the clock of the window is advanced at least this often
/// while something animates; idle it waits for events only).
const IDLE: Duration = Duration::from_secs(60);
/// How often the window looks for the system dialog's answer while a site's request is asked.
const ASKING: Duration = Duration::from_millis(100);

/// Why the window ended.
#[derive(Debug)]
pub enum WindowError {
    /// The compositor connection failed.
    Client(ClientError),
    /// The browser failed.
    App(AppError),
    /// Waiting for events failed.
    Poll(std::io::Error),
}

impl fmt::Display for WindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WindowError::Client(e) => write!(f, "compositor: {e}"),
            WindowError::App(e) => write!(f, "browser: {e}"),
            WindowError::Poll(e) => write!(f, "poll: {e}"),
        }
    }
}

impl std::error::Error for WindowError {}

impl From<ClientError> for WindowError {
    fn from(e: ClientError) -> WindowError {
        WindowError::Client(e)
    }
}

impl From<AppError> for WindowError {
    fn from(e: AppError) -> WindowError {
        WindowError::App(e)
    }
}

/// Modifier bits of the engine from the compositor's modifiers.
pub fn modifier_bits(m: WireModifiers) -> u8 {
    let mut bits = 0;
    for (wire, bit) in [
        (WireModifiers::SHIFT, 1),
        (WireModifiers::CTRL, 2),
        (WireModifiers::ALT, 4),
        (WireModifiers::SUPER, 8),
    ] {
        if m.has(wire) {
            bits |= bit;
        }
    }
    bits
}

struct Surface {
    client: Client,
    window: Window,
    canvas: Option<Canvas>,
    contacts: Contacts,
    started: Instant,
    /// The kind of the text field the compositor was told is typed in.
    text_input: Option<u8>,
    /// The window's side of the system's clipboard.
    clip: Clip,
    /// Answers for the operating tree of the window: its own controls, not the page.
    tree: ultar_surface::ui::tree::TreeTeller,
    /// The compositor was told that a film plays.
    film: bool,
}

/// How long ago a press may be for an offer on the clipboard: the compositor takes an offer
/// only with a press of the last 10 s while the window has the keyboard, and ends a client
/// that offers without one.
const OFFER_AFTER_PRESS: Duration = Duration::from_secs(8);

/// Longest clipboard text taken (bytes), as in every window of the toolkit.
const MAX_PASTE: usize = ultar_surface::ui::MAX_PASTE;

/// The window's side of the system's clipboard: what the browser offers ("Copy link address",
/// what a page copied) goes to the compositor tied to the last press, and is sent when somebody
/// pastes. Without the keyboard or without a recent press the text is dropped (a page that
/// copies on a timer never puts anything on the clipboard).
#[derive(Debug, Default)]
struct Clip {
    /// Serial and time of the last key or button press.
    press: Option<(u32, Instant)>,
    /// The window has the keyboard.
    focused: bool,
    /// The offered text.
    offered: Option<String>,
    /// The clipboard's text as it arrives (`None`: nobody pastes).
    pasting: Option<Vec<u8>>,
}

/// A piece of the clipboard's text.
#[derive(Debug, PartialEq, Eq)]
enum Arrived {
    /// More comes.
    Piece,
    /// The whole text; `None`: the clipboard has none.
    All(Option<String>),
}

impl Clip {
    /// Notes a press or the keyboard focus; the answer to the compositor's request for the
    /// offered text (`Some`: the event was that request).
    fn note(&mut self, event: &Event, now: Instant) -> Option<Request> {
        match event {
            Event::PointerButton {
                serial,
                pressed: true,
                ..
            } => self.press = Some((*serial, now)),
            Event::Key { serial, state, .. } if *state != 0 => self.press = Some((*serial, now)),
            Event::KeyboardFocus { focused, .. } => self.focused = *focused,
            Event::SendRequest { transfer, mime } => {
                let data = match (&self.offered, mime.as_str()) {
                    (Some(text), ultar_surface::ui::TEXT_MIME) => text.as_bytes().to_vec(),
                    _ => Vec::new(),
                };
                return Some(Request::SendData {
                    transfer: *transfer,
                    data,
                    last: true,
                });
            }
            _ => {}
        }
        None
    }

    /// Asks for the clipboard's text, or `None` when the compositor would refuse it (it ends a
    /// client that reads without the keyboard or a recent press).
    fn read(&mut self, now: Instant) -> Option<Request> {
        let (serial, at) = self.press.filter(|_| self.focused)?;
        if now.saturating_duration_since(at) > OFFER_AFTER_PRESS {
            return None;
        }
        self.pasting = Some(Vec::new());
        Some(Request::ReadSelection {
            serial,
            mime: ultar_surface::ui::TEXT_MIME.to_owned(),
        })
    }

    /// What `event` brings of the text that was asked for; `None`: it is something else.
    fn arrived(&mut self, event: &Event) -> Option<Arrived> {
        match event {
            Event::Data { data, last, .. } => {
                let buffer = self.pasting.as_mut()?;
                let room = MAX_PASTE.saturating_sub(buffer.len());
                buffer.extend_from_slice(&data[..data.len().min(room)]);
                if !*last {
                    return Some(Arrived::Piece);
                }
                let bytes = self.pasting.take().unwrap_or_default();
                let text = String::from_utf8_lossy(&bytes).into_owned();
                Some(Arrived::All(Some(text).filter(|t| !t.is_empty())))
            }
            Event::TransferCancelled { .. } if self.pasting.take().is_some() => {
                Some(Arrived::All(None))
            }
            _ => None,
        }
    }

    /// The offer of `text`, or `None` when the compositor would refuse it.
    fn offer(&mut self, text: String, now: Instant) -> Option<Request> {
        let (serial, at) = self.press.filter(|_| self.focused)?;
        if now.saturating_duration_since(at) > OFFER_AFTER_PRESS {
            return None;
        }
        self.offered = Some(text);
        Some(Request::SetSelection {
            serial,
            mimes: vec![ultar_surface::ui::TEXT_MIME.to_owned()],
        })
    }
}

impl Surface {
    /// While a film plays in the page the screen stays lit and nothing is locked.
    fn keep_awake(&mut self, film: bool) -> Result<(), WindowError> {
        if self.film != film {
            self.film = film;
            let surface = self.window.surface();
            let on = film;
            self.client.send(&Request::KeepAwake { surface, on })?;
        }
        Ok(())
    }

    /// Tells the compositor when a text field begins or ends to be typed in – the address
    /// field, a field of the page – so that its on-screen keyboard shows for it and goes
    /// with it. Without this a device without keys could type nowhere in the browser.
    fn announce<E: WebEngine>(&mut self, browser: &mut Browser<E>) -> Result<(), WindowError> {
        let now = browser.text_input();
        if now == self.text_input {
            return Ok(());
        }
        self.text_input = now;
        self.client.send(&Request::TextInput {
            surface: self.window.surface(),
            enabled: now.is_some(),
            purpose: now.unwrap_or(0),
        })?;
        Ok(())
    }

    fn configure<E: WebEngine>(
        &mut self,
        browser: &mut Browser<E>,
        c: &Configure,
    ) -> Result<(), WindowError> {
        let ui = browser.ui_mut();
        let scale = c.scale_milli as f32 / 1000.0;
        let bad = |_| WindowError::Client(ClientError::InvalidSize);
        ui.set_scale(scale).map_err(bad)?;
        ui.set_size(Size::new(c.width as f32, c.height as f32))
            .map_err(bad)?;
        // the language's the window speaks (as `UiWindow::configure`)
        ui.set_direction(ui.env().lang.direction());
        let (w, h) = device_size(c);
        if self
            .canvas
            .as_ref()
            .is_none_or(|k| k.width() != w || k.height() != h)
        {
            self.canvas =
                Some(Canvas::new(w, h, PixelFormat::Bgrx8).map_err(|_| ClientError::InvalidSize)?);
            ui.invalidate_layout();
        }
        browser.refresh()?;
        Ok(())
    }

    /// What was copied goes to the system's clipboard (dropped when the compositor would refuse
    /// it); what is to be pasted is asked for.
    fn clipboard<E: WebEngine>(&mut self, browser: &mut Browser<E>) -> Result<(), WindowError> {
        let copied = browser.take_copy();
        if let Some(request) = copied.and_then(|text| self.clip.offer(text, Instant::now())) {
            self.client.send(&request)?;
        }
        if browser.take_paste() {
            match self.clip.read(Instant::now()) {
                Some(request) => self.client.send(&request)?,
                // what the page copied itself is still pasted
                None => browser.pasted(None)?,
            }
        }
        Ok(())
    }

    fn event<E: WebEngine>(
        &mut self,
        browser: &mut Browser<E>,
        event: Event,
    ) -> Result<(), WindowError> {
        if let Some(answer) = self.clip.note(&event, Instant::now()) {
            self.client.send(&answer)?;
            return Ok(());
        }
        if let Some(arrived) = self.clip.arrived(&event) {
            if let Arrived::All(text) = arrived {
                browser.pasted(text.as_deref())?;
            }
            return Ok(());
        }
        if self.window.handle(&event) {
            if let Event::Configure(c) = &event {
                self.configure(browser, c)?;
            }
            return Ok(());
        }
        if let Event::Tree(event) = &event {
            // what the screen reader operates comes out of the browser's next tick
            self.tree.handle(event, browser.ui_mut());
            return Ok(());
        }
        // what the on-screen keyboard typed
        if let Event::Text { text, .. } = &event {
            browser.text(text)?;
            return Ok(());
        }
        if let Event::Key {
            code,
            state,
            modifiers,
            character,
            ..
        } = event
        {
            let key = KeyInput {
                code,
                character,
                modifiers: modifier_bits(modifiers),
                pressed: state != 0,
            };
            browser.key(key, self.contacts.translate(&event))?;
            return Ok(());
        }
        if let Some(ui_event) = self.contacts.translate(&event) {
            browser.pointer(ui_event)?;
        }
        Ok(())
    }

    /// The window's clock goes on, with what it causes.
    fn tick<E: WebEngine>(&self, browser: &mut Browser<E>) -> Result<(), WindowError> {
        let now = self.started.elapsed().as_millis() as u64;
        let r = browser.tick(now).map_err(WindowError::from);
        survive(browser, r)
    }

    fn draw<E: WebEngine>(&mut self, browser: &mut Browser<E>) -> Result<(), WindowError> {
        let Some(canvas) = self.canvas.as_mut() else {
            return Ok(());
        };
        let ui = browser.ui_mut();
        if !self.window.can_draw() || !ui.needs_paint() {
            return Ok(());
        }
        ui.paint(canvas);
        let rects: Vec<ultar_surface::proto::Rect> = canvas
            .take_damage()
            .rects()
            .iter()
            .filter(|r| r.x1 > r.x0 && r.y1 > r.y0)
            .map(|r| {
                ultar_surface::proto::Rect::new(
                    r.x0,
                    r.y0,
                    (r.x1 - r.x0) as u32,
                    (r.y1 - r.y0) as u32,
                )
            })
            .collect();
        let size = (canvas.width(), canvas.height());
        self.window
            .present(&mut self.client, canvas.data(), size, &rects)?;
        Ok(())
    }

    /// Opens what arrived; with the action's token the window comes to the front.
    fn open_arrived<E: WebEngine>(
        &mut self,
        browser: &mut Browser<E>,
        addresses: &mut dyn Addresses,
    ) -> Result<(), WindowError> {
        while let Some((address, token)) = addresses.take() {
            if let Some(token) = token {
                let surface = self.window.surface();
                self.client.send(&Request::Activate { surface, token })?;
            }
            browser.arrived(&address)?;
        }
        Ok(())
    }

    fn wait<E: WebEngine>(
        &self,
        browser: &Browser<E>,
        addresses: Option<&dyn Addresses>,
    ) -> Result<(), WindowError> {
        let now = self.started.elapsed().as_millis() as u64;
        let wake = browser
            .ui()
            .next_wake()
            .map(|w| Duration::from_millis(w.saturating_sub(now)));
        let wakes = [wake, self.tree.wake()].into_iter().flatten();
        let mut timeout = wakes.min().map_or(IDLE, |w| w.min(IDLE));
        // the system dialog's answer comes on a thread of its own: look for it often while the
        // person is asked (OFFEN-PLAN 7.11)
        if browser.asking().is_some() {
            timeout = timeout.min(ASKING);
        }
        let spec = Timespec {
            tv_sec: timeout.as_secs() as i64,
            tv_nsec: i64::from(timeout.subsec_nanos()),
        };
        let client_fd = self.client.fd();
        let mut fds = vec![PollFd::new(&client_fd, PollFlags::IN)];
        let engine_fd = browser.engine().wake_fd();
        if let Some(fd) = &engine_fd {
            fds.push(PollFd::new(fd, PollFlags::IN));
        }
        if let Some(a) = addresses {
            fds.push(PollFd::from_borrowed_fd(a.fd(), PollFlags::IN));
        }
        match poll(&mut fds, Some(&spec)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => Ok(()),
            Err(e) => Err(WindowError::Poll(e.into())),
        }
    }
}

/// An error of the engine host (gone, out of protocol, its socket broken) does not end the
/// window: the browser says so once and stays ([`Browser::engine_lost`]); every other error ends it.
fn survive<E: WebEngine>(
    browser: &mut Browser<E>,
    r: Result<(), WindowError>,
) -> Result<(), WindowError> {
    use crate::engine::EngineError;
    match r {
        Err(WindowError::App(AppError::Engine(
            EngineError::Disconnected | EngineError::Io(_) | EngineError::Protocol(_),
        ))) => {
            browser.engine_lost();
            Ok(())
        }
        other => other,
    }
}

/// Shows `browser` in a new toplevel window of `client` until the window is closed or the
/// last tab closes. Settings, history and permissions are written at the end.
/// `addresses`: what other apps open with it meanwhile.
pub fn run<E: WebEngine>(
    browser: &mut Browser<E>,
    mut client: Client,
    mut addresses: Option<Box<dyn Addresses>>,
) -> Result<(), WindowError> {
    let title = browser.ui().translator().t("web.title").into_owned();
    client.tell_trees()?;
    let window = Window::create(&mut client, &WindowConfig::toplevel(&title))?;
    let mut s = Surface {
        client,
        window,
        canvas: None,
        contacts: Contacts::default(),
        started: Instant::now(),
        text_input: None,
        clip: Clip::default(),
        tree: Default::default(),
        film: false,
    };
    while !browser.is_closed() && !s.window.close_requested() {
        s.wait(browser, addresses.as_deref())?;
        // the clock before the events: a finger that comes down now has not rested since the last
        s.tick(browser)?;
        if let Some(addresses) = addresses.as_deref_mut() {
            let r = s.open_arrived(browser, addresses);
            survive(browser, r)?;
        }
        while let Some(event) = s.client.next_event(Some(Duration::ZERO))? {
            let r = s.event(browser, event);
            survive(browser, r)?;
            if browser.is_closed() || s.window.close_requested() {
                break;
            }
        }
        if !browser.is_engine_gone() {
            let r = browser
                .pump(Some(Duration::ZERO))
                .map_err(WindowError::from);
            survive(browser, r)?;
        }
        s.tick(browser)?;
        s.clipboard(browser)?;
        s.announce(browser)?;
        s.keep_awake(browser.film())?;
        let surface = s.window.surface();
        s.tree.tell(&mut s.client, surface, browser.ui_mut())?;
        s.draw(browser)?;
    }
    browser.save()?;
    if !browser.is_closed() {
        let _ = s.window.destroy(&mut s.client);
    }
    Ok(())
}

#[cfg(test)]
mod clip_tests {
    use super::*;
    use ultar_surface::proto::{SurfaceId, TransferId};

    fn key(serial: u32) -> Event {
        Event::Key {
            surface: SurfaceId(1),
            code: 46,
            state: 1,
            modifiers: Default::default(),
            character: 0,
            serial,
        }
    }

    #[test]
    fn an_offer_needs_the_keyboard_and_a_recent_press() {
        let (mut clip, now) = (Clip::default(), Instant::now());
        assert_eq!(clip.offer("a".into(), now), None, "no press yet");
        clip.note(&key(7), now);
        assert_eq!(clip.offer("a".into(), now), None, "no keyboard");
        let focus = Event::KeyboardFocus {
            surface: SurfaceId(1),
            focused: true,
        };
        clip.note(&focus, now);
        let offered = clip.offer("a".into(), now + Duration::from_secs(1));
        assert!(matches!(
            offered,
            Some(Request::SetSelection { serial: 7, .. })
        ));
        let late = now + OFFER_AFTER_PRESS + Duration::from_millis(1);
        assert_eq!(clip.offer("b".into(), late), None, "the press is too old");
        // the compositor asks for the offered text
        let asked = Event::SendRequest {
            transfer: TransferId(3),
            mime: ultar_surface::ui::TEXT_MIME.into(),
        };
        let Some(Request::SendData { data, last, .. }) = clip.note(&asked, now) else {
            panic!("no answer");
        };
        assert_eq!((data.as_slice(), last), (&b"a"[..], true));
    }

    #[test]
    fn the_clipboard_is_read_with_a_recent_press_and_put_together() {
        let (mut clip, now) = (Clip::default(), Instant::now());
        assert!(clip.read(now).is_none(), "no press yet");
        let focus = Event::KeyboardFocus {
            surface: SurfaceId(1),
            focused: true,
        };
        clip.note(&focus, now);
        clip.note(&key(9), now);
        let asked = clip.read(now);
        assert!(matches!(
            asked,
            Some(Request::ReadSelection { serial: 9, .. })
        ));
        let piece = |data: &[u8], last| Event::Data {
            transfer: TransferId(4),
            data: data.to_vec(),
            last,
        };
        let first = clip.arrived(&piece("gr\u{fc}".as_bytes(), false));
        assert_eq!(first, Some(Arrived::Piece));
        let whole = clip.arrived(&piece(b"n", true));
        assert_eq!(whole, Some(Arrived::All(Some("gr\u{fc}n".into()))));
        assert_eq!(clip.arrived(&piece(b"x", true)), None, "nobody pastes");
        // an empty clipboard
        assert!(clip.read(now).is_some());
        let none = Event::TransferCancelled {
            transfer: TransferId(5),
        };
        assert_eq!(clip.arrived(&none), Some(Arrived::All(None)));
        assert_eq!(clip.arrived(&none), None);
        assert!(clip.read(now + OFFER_AFTER_PRESS * 2).is_none());
    }
}
