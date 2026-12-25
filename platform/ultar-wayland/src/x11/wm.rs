//! The window manager of the cell's X server, on a thread of its own: it lets windows appear, keeps
//! them in the corner of the X screen (where they are on the real one no program is told), hands the
//! keyboard on and tells the bridge what programs say of their windows. The bridge's own thread never
//! waits for the X server, which itself waits for the bridge.

use super::about::{self, About, Manners};
use super::clip::{Back, Clip};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use ultar_surface::proto::WindowState;
use x11rb::connection::Connection;
use x11rb::errors::{ConnectionError, ReplyError};
use x11rb::protocol::composite::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::{DefaultStream, RustConnection};
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE};

x11rb::atom_manager! {
    /// The names this window manager uses.
    pub Atoms: AtomsCookie {
        CLIPBOARD,
        INCR,
        TARGETS,
        ULTAR_CLIP,
        UTF8_STRING,
        WL_SURFACE_SERIAL,
        WM_CHANGE_STATE,
        WM_DELETE_WINDOW,
        WM_PROTOCOLS,
        WM_S0,
        WM_STATE,
        WM_TAKE_FOCUS,
        _MOTIF_WM_HINTS,
        _NET_ACTIVE_WINDOW,
        _NET_SUPPORTED,
        _NET_SUPPORTING_WM_CHECK,
        _NET_WM_CM_S0,
        _NET_WM_MOVERESIZE,
        _NET_WM_NAME,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
    }
}

/// `Err`: the connection to the server is over.
pub type Did<T = ()> = Result<T, ConnectionError>;

/// The server's answer; `None`: it refused – the window is gone – or says nothing sensible.
pub fn answered<T>(reply: Result<T, ReplyError>) -> Did<Option<T>> {
    match reply {
        Ok(answer) => Ok(Some(answer)),
        Err(ReplyError::X11Error(_)) => Ok(None),
        Err(ReplyError::ConnectionError(ConnectionError::ParseError(_))) => Ok(None),
        Err(ReplyError::ConnectionError(e)) => Err(e),
    }
}

/// What a program wants of one of its windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// To be shown so.
    State(WindowState),
    /// The person drags it.
    Move,
    /// The person drags its edges (bits as `ResizeEdges`).
    Resize(u8),
}

/// What the window manager tells the bridge.
pub enum Told {
    /// The window is on the X screen and said this of itself.
    Window(Window, Box<About>),
    /// It is no longer there.
    Gone(Window),
    /// Its picture is the surface with this serial.
    Surface(Window, u64),
    /// A program's wish.
    Wish(Window, Wish),
    /// A program copied something of these types (none: the clipboard is empty).
    Copied(Vec<String>),
    /// A program pastes: the content of this type goes into the pipe.
    Paste(String, OwnedFd),
}

/// What the bridge tells the window manager.
pub enum Order {
    /// The person made the window this large.
    Size(Window, (u32, u32)),
    /// How the window is shown.
    State(Window, WindowState),
    /// The keyboard goes to this window, or to none here.
    Focus(Option<Window>),
    /// The person closes the window.
    Close(Window),
    /// Other apps offer these types.
    Offer(Vec<String>),
    /// Another app reads what a program copied, by the program's name of the type.
    Give(String, OwnedFd),
    /// What a program pastes is there, by the number of its question.
    Arrived(u32, Vec<u8>),
}

/// The way back to the bridge's thread.
#[derive(Clone)]
pub struct Speaker {
    told: Sender<Told>,
    bell: Arc<UnixStream>,
}

impl Speaker {
    /// Messages go to `told`; `bell` becomes readable at the other end.
    pub fn new(told: Sender<Told>, bell: UnixStream) -> Self {
        let bell = bell.into();
        Self { told, bell }
    }

    /// Tells the bridge.
    pub fn say(&self, told: Told) {
        let _ = self.told.send(told);
        let _ = (&*self.bell).write(&[1]);
    }
}

/// One window of a program.
#[derive(Default)]
struct Known {
    about: About,
    manners: Manners,
    shown: bool,
}

pub(super) struct Manager {
    pub conn: RustConnection,
    root: Window,
    pub atoms: Atoms,
    /// The window manager's own window: it owns selections, and content passes through it.
    pub own: Window,
    windows: HashMap<Window, Known>,
    focus: Option<Window>,
    pub speaker: Speaker,
}

/// Runs on the connection `stream` until the server is gone. `bell` is readable when an order
/// came; `back` leads to both.
pub fn run(
    stream: UnixStream,
    (orders, mut bell): (Receiver<Order>, UnixStream),
    back: Back,
    speaker: Speaker,
) {
    let started = Manager::start(stream, speaker);
    let Ok((mut wm, mut clip)) = started.and_then(|wm| {
        let clip = Clip::new(&wm, back)?;
        Ok((wm, clip))
    }) else {
        return;
    };
    let _ = bell.set_nonblocking(true);
    loop {
        for order in orders.try_iter() {
            if wm.order(&mut clip, order).is_err() {
                return;
            }
        }
        // last before waiting: an answer awaited above may have brought events along
        if serve(&mut wm, &mut clip).is_err() {
            return;
        }
        let limit = clip.waits().then_some(Timespec {
            tv_sec: 1,
            tv_nsec: 0,
        });
        let mut fds = [
            PollFd::new(wm.conn.stream(), PollFlags::IN),
            PollFd::new(&bell, PollFlags::IN),
        ];
        let _ = poll(&mut fds, limit.as_ref());
        let _ = bell.read(&mut [0; 64]);
    }
}

/// Handles what the server sent, until nothing is left and everything is on its way to it.
fn serve(wm: &mut Manager, clip: &mut Clip) -> Did {
    let mut flushed = false;
    loop {
        match wm.conn.poll_for_event()? {
            Some(event) => {
                flushed = false;
                if !clip.event(wm, &event)? {
                    wm.event(event)?;
                }
            }
            None if flushed => break,
            None => {
                clip.tick();
                wm.conn.flush()?;
                flushed = true;
            }
        }
    }
    Ok(())
}

impl Manager {
    fn start(stream: UnixStream, speaker: Speaker) -> Result<Self, Box<dyn std::error::Error>> {
        let (stream, _) = DefaultStream::from_unix_stream(stream)?;
        let conn = RustConnection::connect_to_stream(stream, 0)?;
        let screen = conn.setup().roots.first().ok_or("no screen")?;
        let (root, visual) = (screen.root, screen.root_visual);
        let atoms = Atoms::new(&conn)?.reply()?;
        conn.composite_query_version(0, 4)?.reply()?;
        let events = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let wanted = ChangeWindowAttributesAux::new().event_mask(events);
        conn.change_window_attributes(root, &wanted)?.check()?;
        // each window has a picture of its own; the server makes surfaces of them
        conn.composite_redirect_subwindows(root, composite::Redirect::MANUAL)?
            .check()?;
        let own = conn.generate_id()?;
        let aux = CreateWindowAux::new()
            .override_redirect(1)
            .event_mask(EventMask::PROPERTY_CHANGE);
        let class = WindowClass::INPUT_OUTPUT;
        let depth = COPY_DEPTH_FROM_PARENT;
        conn.create_window(depth, own, root, -10, -10, 1, 1, 0, class, visual, &aux)?;
        let wm = Self {
            conn,
            root,
            atoms,
            own,
            windows: HashMap::new(),
            focus: None,
            speaker,
        };
        wm.introduce()?;
        Ok(wm)
    }

    /// Says that a window manager runs and what it knows; toolkits ask before they use it.
    fn introduce(&self) -> Did {
        let a = &self.atoms;
        for name in [a.WM_S0, a._NET_WM_CM_S0] {
            self.conn
                .set_selection_owner(self.own, name, CURRENT_TIME)?;
        }
        let (check, window) = (a._NET_SUPPORTING_WM_CHECK, AtomEnum::WINDOW);
        for at in [self.root, self.own] {
            self.put32(at, check, window.into(), &[self.own])?;
        }
        let name = b"Ultar";
        self.conn.change_property8(
            PropMode::REPLACE,
            self.own,
            a._NET_WM_NAME,
            a.UTF8_STRING,
            name,
        )?;
        let known = [
            a._NET_ACTIVE_WINDOW,
            a._NET_WM_MOVERESIZE,
            a._NET_WM_NAME,
            a._NET_WM_STATE,
            a._NET_WM_STATE_FULLSCREEN,
            a._NET_WM_STATE_MAXIMIZED_HORZ,
            a._NET_WM_STATE_MAXIMIZED_VERT,
            check,
        ];
        self.put32(self.root, a._NET_SUPPORTED, AtomEnum::ATOM.into(), &known)
    }

    fn put32(&self, window: Window, name: Atom, kind: Atom, values: &[u32]) -> Did {
        let replace = PropMode::REPLACE;
        self.conn
            .change_property32(replace, window, name, kind, values)
            .map(drop)
    }

    fn event(&mut self, event: Event) -> Did {
        match event {
            Event::CreateNotify(e) if e.window != self.own => self.made(&e)?,
            Event::DestroyNotify(e) => {
                self.hidden(e.window);
                self.windows.remove(&e.window);
            }
            Event::MapRequest(e) => {
                let corner = ConfigureWindowAux::new().x(0).y(0).border_width(0);
                self.conn.configure_window(e.window, &corner)?;
                self.state(e.window, WindowState::Normal)?;
                self.conn.map_window(e.window)?;
            }
            Event::MapNotify(e) => self.mapped(e.window)?,
            Event::UnmapNotify(e) => self.hidden(e.window),
            Event::ReparentNotify(e) if e.parent != self.root => self.hidden(e.window),
            Event::ConfigureRequest(e) => self.wishes_size(&e)?,
            Event::ConfigureNotify(e) => {
                let at = (i32::from(e.x), i32::from(e.y));
                let size = (u32::from(e.width), u32::from(e.height));
                self.change(e.window, |about| (about.at, about.size) = (at, size));
            }
            Event::PropertyNotify(e) if e.window != self.own => self.read(e.window)?,
            Event::ClientMessage(e) => self.message(&e),
            _ => {}
        }
        Ok(())
    }

    fn made(&mut self, e: &CreateNotifyEvent) -> Did {
        let about = About {
            over: e.override_redirect,
            at: (i32::from(e.x), i32::from(e.y)),
            size: (u32::from(e.width), u32::from(e.height)),
            ..About::default()
        };
        let known = Known {
            about,
            ..Known::default()
        };
        self.windows.insert(e.window, known);
        let wanted = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        self.conn.change_window_attributes(e.window, &wanted)?;
        Ok(())
    }

    /// Changes what is known of a window; the bridge hears it while the window is shown.
    fn change(&mut self, window: Window, change: impl FnOnce(&mut About)) {
        let Some(known) = self.windows.get_mut(&window) else {
            return;
        };
        let before = known.about.clone();
        change(&mut known.about);
        if known.shown && known.about != before {
            let about = Box::new(known.about.clone());
            self.speaker.say(Told::Window(window, about));
        }
    }

    /// Reads the window's properties again.
    fn read(&mut self, window: Window) -> Did {
        let Some(known) = self.windows.get(&window).filter(|k| k.shown) else {
            return Ok(());
        };
        let mut about = known.about.clone();
        let manners = about::read(&self.conn, &self.atoms, window, &mut about)?;
        self.change(window, |old| *old = about);
        if let Some(known) = self.windows.get_mut(&window) {
            known.manners = manners;
        }
        Ok(())
    }

    fn mapped(&mut self, window: Window) -> Did {
        let Some(known) = self.windows.get_mut(&window).filter(|k| !k.shown) else {
            return Ok(());
        };
        let mut about = known.about.clone();
        known.manners = about::read(&self.conn, &self.atoms, window, &mut about)?;
        known.shown = true;
        known.about = about.clone();
        self.speaker.say(Told::Window(window, Box::new(about)));
        Ok(())
    }

    fn hidden(&mut self, window: Window) {
        if let Some(known) = self.windows.get_mut(&window).filter(|k| k.shown) {
            known.shown = false;
            self.speaker.say(Told::Gone(window));
        }
        if self.focus == Some(window) {
            self.focus = None;
        }
    }

    /// A program wants another size or place: the size it gets, the place it only does for its
    /// menus. A window that stays as it is hears so (ICCCM 4.1.5).
    fn wishes_size(&mut self, e: &ConfigureRequestEvent) -> Did {
        let mut aux = ConfigureWindowAux::from_configure_request(e).border_width(0);
        let known = self.windows.get(&e.window);
        if known.is_some_and(|k| !k.about.over) {
            (aux.x, aux.y, aux.sibling, aux.stack_mode) = (Some(0), Some(0), None, None);
        }
        self.conn.configure_window(e.window, &aux)?;
        let Some(about) = known.map(|k| &k.about) else {
            return Ok(());
        };
        let wish = (aux.width, aux.height);
        let (w, h) = (
            wish.0.unwrap_or(about.size.0),
            wish.1.unwrap_or(about.size.1),
        );
        if about.over || (w, h) != about.size {
            return Ok(());
        }
        self.say_place(e.window, (w, h))
    }

    fn say_place(&self, window: Window, (w, h): (u32, u32)) -> Did {
        let event = ConfigureNotifyEvent {
            response_type: CONFIGURE_NOTIFY_EVENT,
            sequence: 0,
            event: window,
            window,
            above_sibling: NONE,
            x: 0,
            y: 0,
            width: w as u16,
            height: h as u16,
            border_width: 0,
            override_redirect: false,
        };
        let mask = EventMask::STRUCTURE_NOTIFY;
        self.conn.send_event(false, window, mask, event)?;
        Ok(())
    }

    fn message(&self, e: &ClientMessageEvent) {
        let (a, data) = (&self.atoms, e.data.as_data32());
        if e.format != 32 {
            return;
        }
        let told = if e.type_ == a.WL_SURFACE_SERIAL {
            Told::Surface(e.window, u64::from(data[1]) << 32 | u64::from(data[0]))
        } else if e.type_ == a._NET_WM_STATE {
            match self.state_wish(&data) {
                Some(state) => Told::Wish(e.window, Wish::State(state)),
                None => return,
            }
        } else if e.type_ == a._NET_WM_MOVERESIZE {
            // top left, top, top right, right, …: bits top 1, bottom 2, left 4, right 8
            const EDGES: [u8; 8] = [5, 1, 9, 8, 10, 2, 6, 4];
            let wish = match data[2] {
                8 => Wish::Move,
                n if n < 8 => Wish::Resize(EDGES[n as usize]),
                _ => return,
            };
            Told::Wish(e.window, wish)
        } else if e.type_ == a.WM_CHANGE_STATE && data[0] == 3 {
            Told::Wish(e.window, Wish::State(WindowState::Minimized))
        } else {
            return;
        };
        self.speaker.say(told);
    }

    /// `_NET_WM_STATE`: 0 takes a state away, 1 gives it, 2 changes it. Only full screen and
    /// both directions together are known here.
    fn state_wish(&self, data: &[u32; 5]) -> Option<WindowState> {
        let a = &self.atoms;
        let named = |atom: Atom| data[1] == atom || data[2] == atom;
        let state = if named(a._NET_WM_STATE_FULLSCREEN) {
            WindowState::Fullscreen
        } else if named(a._NET_WM_STATE_MAXIMIZED_VERT) && named(a._NET_WM_STATE_MAXIMIZED_HORZ) {
            WindowState::Maximized
        } else {
            return None;
        };
        (data[0] <= 2).then_some(if data[0] == 0 {
            WindowState::Normal
        } else {
            state
        })
    }

    /// Says in the window's properties how it is shown.
    fn state(&self, window: Window, state: WindowState) -> Did {
        let a = &self.atoms;
        let names: &[Atom] = match state {
            WindowState::Fullscreen => &[a._NET_WM_STATE_FULLSCREEN],
            WindowState::Maximized => &[
                a._NET_WM_STATE_MAXIMIZED_VERT,
                a._NET_WM_STATE_MAXIMIZED_HORZ,
            ],
            _ => &[],
        };
        self.put32(window, a._NET_WM_STATE, AtomEnum::ATOM.into(), names)?;
        // ICCCM: 1 shown, 3 as an icon
        let old = if state == WindowState::Minimized {
            3
        } else {
            1
        };
        self.put32(window, a.WM_STATE, a.WM_STATE, &[old, NONE])
    }

    fn order(&mut self, clip: &mut Clip, order: Order) -> Did {
        match order {
            Order::Size(window, (w, h)) => {
                let size = ConfigureWindowAux::new().width(w).height(h);
                self.conn.configure_window(window, &size)?;
            }
            Order::State(window, state) => self.state(window, state)?,
            Order::Focus(to) => self.focus(to)?,
            Order::Close(window) => self.close(window)?,
            Order::Offer(types) => clip.offer(self, types)?,
            Order::Give(name, to) => clip.give(self, name, to)?,
            Order::Arrived(number, data) => clip.arrived(self, number, &data)?,
        }
        Ok(())
    }

    /// A message of the window manager to a program (`WM_PROTOCOLS`).
    fn protocol(&self, window: Window, name: Atom) -> Did {
        let data = [name, CURRENT_TIME, 0, 0, 0];
        let event = ClientMessageEvent::new(32, window, self.atoms.WM_PROTOCOLS, data);
        let mask = EventMask::NO_EVENT;
        self.conn.send_event(false, window, mask, event)?;
        Ok(())
    }

    fn focus(&mut self, to: Option<Window>) -> Did {
        if self.focus == to {
            return Ok(());
        }
        self.focus = to;
        let manners = to.and_then(|w| Some(self.windows.get(&w)?.manners));
        let active = self.atoms._NET_ACTIVE_WINDOW;
        let window = to.unwrap_or(NONE);
        self.put32(self.root, active, AtomEnum::WINDOW.into(), &[window])?;
        let (parent, now) = (InputFocus::PARENT, CURRENT_TIME);
        let Some((window, manners)) = to.zip(manners) else {
            self.conn.set_input_focus(InputFocus::NONE, NONE, now)?;
            return Ok(());
        };
        let front = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        self.conn.configure_window(window, &front)?;
        if manners.input {
            self.conn.set_input_focus(parent, window, now)?;
        }
        if manners.takes {
            self.protocol(window, self.atoms.WM_TAKE_FOCUS)?;
        }
        Ok(())
    }

    /// Asks the program to close the window; one that cannot be asked loses its connection.
    fn close(&self, window: Window) -> Did {
        if self.windows.get(&window).is_some_and(|k| k.manners.closes) {
            return self.protocol(window, self.atoms.WM_DELETE_WINDOW);
        }
        self.conn.kill_client(window)?;
        Ok(())
    }
}
