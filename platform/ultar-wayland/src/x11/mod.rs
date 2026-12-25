//! Programs that know only X11 (OFFEN-PLAN 3.21, `docs/archiv/integration/ultar-wayland.md` "X11 programs").
//!
//! The bridge listens as an X display of the cell ([`display`]); the first program that connects
//! starts `Xwayland` of the Linux area, for this cell alone. The server is one more Wayland client
//! of the bridge: every window of an X11 program is a `wl_surface` of it and becomes a native window
//! here like any other ([`shell`]). Which surface belongs to which window, its title and its wishes come
//! from a small window manager on a thread of its own ([`wm`]), the clipboard goes through it as
//! well ([`clip`]).
//!
//! It is no way out of the cell: the server runs as the app's own user, sees the bridge and nothing
//! else of the device, and only the cell reaches its sockets.

mod about;
mod clip;
mod display;
pub mod shell;
mod wm;

use crate::state::State;
use about::About;
use display::Display;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::Child;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use wayland_server::backend::{ClientData, ClientId, DisconnectReason, ObjectId};
use wm::{Order, Speaker, Told};

/// Marks what a program here copied among the types of the compositor's clipboard, so that its
/// own copy is not offered to it as somebody else's.
pub const OWN_COPY: &str = "application/x-ultar-x11";

/// What the bridge knows of the X11 programs.
#[derive(Default)]
pub struct X11 {
    display: Option<Display>,
    server: Option<Server>,
    windows: HashMap<u32, Window>,
    /// The surface that says it has this serial.
    surfaces: HashMap<u64, ObjectId>,
    /// Types of what a program copied last, while nobody else copied.
    pub copied: Option<Vec<String>>,
}

/// A window of a program, as far as it is known.
#[derive(Default)]
struct Window {
    /// What the program says of it (`None`: not on the X screen).
    about: Option<About>,
    /// The serial of its surface.
    serial: Option<u64>,
}

/// The running server and its window manager.
struct Server {
    child: Child,
    orders: Sender<Order>,
    ring: Arc<UnixStream>,
    told: Receiver<Told>,
    bell: UnixStream,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The server's connection to the bridge: only it may say which surface is an X window.
pub struct ServerConn;

impl ClientData for ServerConn {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

impl X11 {
    /// Listens for X11 programs; the value of `DISPLAY` for the app. `None`: the area has no
    /// server, such programs do not start (as before).
    pub fn listen(&mut self) -> Option<String> {
        self.display = Display::listen();
        self.display.as_ref().map(|d| format!(":{}", d.number))
    }

    /// Descriptors the loop waits on.
    pub fn poll_fds(&self) -> Vec<BorrowedFd<'_>> {
        match (&self.server, &self.display) {
            (Some(server), _) => vec![server.bell.as_fd()],
            (None, Some(display)) => display.fds().collect(),
            (None, None) => Vec::new(),
        }
    }

    fn order(&self, order: Order) {
        if let Some(server) = &self.server {
            let _ = server.orders.send(order);
            let _ = (&*server.ring).write(&[1]);
        }
    }

    /// Another app reads what an X11 program copied: it writes `name` into `to`.
    pub fn give(&self, name: String, to: OwnedFd) {
        self.order(Order::Give(name, to));
    }

    /// The compositor's clipboard offers `mimes`.
    pub fn offered(&mut self, mimes: &[String]) {
        if mimes.iter().any(|m| m == OWN_COPY) {
            return;
        }
        self.copied = None;
        self.order(Order::Offer(crate::types::for_app(mimes)));
    }
}

/// Starts the server for the first program that came.
fn start(state: &mut State) -> std::io::Result<Server> {
    let display = state.x11.display.as_ref();
    let display = display.ok_or(std::io::ErrorKind::NotFound)?;
    let (ours, wayland) = UnixStream::pair()?;
    let (stream, manager) = UnixStream::pair()?;
    let (ring, heard) = UnixStream::pair()?;
    let (rings, bell) = UnixStream::pair()?;
    for end in [&ring, &rings, &bell] {
        end.set_nonblocking(true)?;
    }
    let child = display.serve(wayland, manager)?;
    let client = state.dh.clone().insert_client(ours, Arc::new(ServerConn))?;
    state.objects.connections.push(client.id());
    let ((orders, todo), (tells, told)) = (channel(), channel());
    let ring = Arc::new(ring);
    let back = (orders.clone(), Arc::clone(&ring));
    let speaker = Speaker::new(tells, rings);
    std::thread::Builder::new()
        .name("ultar-wayland-x11".into())
        .spawn(move || wm::run(stream, (todo, heard), back, speaker))?;
    Ok(Server {
        child,
        orders,
        ring,
        told,
        bell,
    })
}

/// One round of the bridge's loop.
pub fn pump(state: &mut State) {
    if state.x11.server.is_none() {
        if state.x11.display.as_ref().is_some_and(came) {
            match start(state) {
                Ok(server) => state.x11.server = Some(server),
                Err(e) => {
                    eprintln!("ultar-wayland: no X server for this app: {e}");
                    state.x11.display = None;
                }
            }
        }
        return;
    }
    let mut told = Vec::new();
    if let Some(server) = &mut state.x11.server {
        while matches!(server.bell.read(&mut [0; 64]), Ok(n) if n > 0) {}
        told.extend(server.told.try_iter());
        if !matches!(server.child.try_wait(), Ok(None)) {
            // it ended with every program that used it; the next one starts another
            state.x11.server = None;
            state.x11.windows.clear();
        }
    }
    told.into_iter().for_each(|told| hear(state, told));
}

/// Whether a program waits at the display.
fn came(display: &Display) -> bool {
    use rustix::event::{poll, PollFd, PollFlags, Timespec};
    let mut fds: Vec<PollFd<'_>> = (display.fds())
        .map(|fd| PollFd::from_borrowed_fd(fd, PollFlags::IN))
        .collect();
    let now = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    poll(&mut fds, Some(&now)).is_ok_and(|n| n > 0)
}

fn hear(state: &mut State, told: Told) {
    match told {
        Told::Window(window, about) => {
            let known = state.x11.windows.entry(window).or_default();
            let before = known.about.replace(*about);
            shell::changed(state, window, before);
        }
        Told::Gone(window) => {
            if let Some(known) = state.x11.windows.get_mut(&window) {
                known.about = None;
            }
            shell::hide(state, window);
        }
        Told::Surface(window, serial) => {
            state.x11.windows.entry(window).or_default().serial = Some(serial);
            shell::show(state, window);
        }
        Told::Wish(window, wish) => shell::wish(state, window, wish),
        Told::Copied(types) => crate::data::x11_copied(state, types),
        Told::Paste(name, to) => crate::data::receive(state, &name, to),
    }
}
