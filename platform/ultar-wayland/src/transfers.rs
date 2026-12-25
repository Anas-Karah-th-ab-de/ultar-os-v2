//! Data on its way between the app and other apps (clipboard, drag and drop): the pipes the app
//! reads and writes on one side, the compositor's transfers on the other. The event loop moves
//! it in chunks and never waits for the app.
//!
//! The compositor lets a client read one thing at a time and ends the connection of one that
//! asks for a second: the app's reads wait here in a line.

use crate::limits::{MAX_CLIPBOARD, MAX_READS};
use crate::state::State;
use std::collections::{HashMap, VecDeque};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use ultar_surface::proto::{Request, TransferId, MAX_CHUNK};
use wayland_server::protocol::wl_data_source::WlDataSource;
use wayland_server::Resource;

/// App → compositor: one transfer.
struct Outgoing {
    /// Read end of the pipe the app writes into.
    pipe: Option<OwnedFd>,
    /// Read and not yet sent.
    buf: Vec<u8>,
    /// The compositor asked for the next chunk.
    wanted: bool,
    /// Bytes sent so far.
    total: usize,
}

/// What the app reads.
pub enum Want {
    /// The clipboard; the native serial of the press that asked for it.
    Selection(u32),
    /// What was dropped on it.
    Drop,
}

/// Compositor → app: one read.
struct Incoming {
    want: Want,
    /// The compositor's name of the type.
    mime: String,
    /// The compositor was asked.
    asked: bool,
    /// The compositor's transfer, once known.
    transfer: Option<u32>,
    /// Write end of the app's pipe.
    fd: OwnedFd,
    /// Received and not yet written.
    buf: Vec<u8>,
    /// The last chunk arrived.
    last: bool,
    /// Bytes received.
    total: usize,
}

impl Incoming {
    fn under_way(&self) -> bool {
        self.asked && !self.last
    }
}

/// All transfers.
#[derive(Default)]
pub struct Transfers {
    /// To the compositor, by its number.
    outgoing: HashMap<u32, Outgoing>,
    /// From the compositor, in the order the app asked.
    incoming: VecDeque<Incoming>,
}

/// The app reads `mime` (the compositor's name) into `fd`. `false`: it reads too much at once.
pub fn read(state: &mut State, want: Want, mime: &str, fd: OwnedFd) -> bool {
    if state.transfers.incoming.len() >= MAX_READS {
        return false;
    }
    let _ = rustix::fs::fcntl_setfl(&fd, rustix::fs::OFlags::NONBLOCK);
    state.transfers.incoming.push_back(Incoming {
        want,
        mime: mime.to_owned(),
        asked: false,
        transfer: None,
        fd,
        buf: Vec::new(),
        last: false,
        total: 0,
    });
    ask_next(state);
    true
}

/// Asks the compositor for the next read when none is under way.
fn ask_next(state: &mut State) {
    let line = &mut state.transfers.incoming;
    if line.iter().any(Incoming::under_way) {
        return;
    }
    let Some(next) = line.iter_mut().find(|i| !i.asked) else {
        return;
    };
    next.asked = true;
    let mime = next.mime.clone();
    let request = match next.want {
        Want::Selection(serial) => Request::ReadSelection { serial, mime },
        Want::Drop => Request::ReadDrop { mime },
    };
    let r = state.native.client.send(&request);
    state.native_result(r);
}

/// The compositor wants (the next chunk of) `mime` of the clipboard or of what was dragged.
pub fn send_request(state: &mut State, transfer: TransferId, mime: &str) {
    if let Some(o) = state.transfers.outgoing.get_mut(&transfer.0) {
        o.wanted = true;
        return;
    }
    let dragged = crate::drag::read_by(state, transfer);
    let pipe = match (&dragged, &state.x11.copied) {
        (None, Some(types)) => from_x11(state, types, mime),
        _ => dragged
            .unwrap_or_else(|| state.clipboard.selection.clone())
            .filter(Resource::is_alive)
            .and_then(|s| open(state, &s, mime)),
    };
    // without a source or the type: an empty answer, so nobody waits for it
    state.transfers.outgoing.insert(
        transfer.0,
        Outgoing {
            pipe,
            buf: Vec::new(),
            wanted: true,
            total: 0,
        },
    );
}

/// Asks the app's `source` to write what the compositor calls `mime`; the pipe's reading end.
fn open(state: &State, source: &WlDataSource, mime: &str) -> Option<OwnedFd> {
    let types = state.clipboard.sources.get(&source.id())?;
    let name = crate::types::of_app(types, mime)?;
    let flags = rustix::pipe::PipeFlags::CLOEXEC | rustix::pipe::PipeFlags::NONBLOCK;
    let (read, write) = rustix::pipe::pipe_with(flags).ok()?;
    source.send(name, write.as_fd());
    Some(read)
}

/// The same from the X11 program that copied something of these `types`.
fn from_x11(state: &State, types: &[String], mime: &str) -> Option<OwnedFd> {
    let name = crate::types::of_app(types, mime)?;
    let (read, write) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC).ok()?;
    rustix::fs::fcntl_setfl(&read, rustix::fs::OFlags::NONBLOCK).ok()?;
    state.x11.give(name, write);
    Some(read)
}

/// A chunk from the compositor for the read under way.
pub fn data(state: &mut State, transfer: TransferId, bytes: Vec<u8>, last: bool) {
    let mut line = state.transfers.incoming.iter_mut();
    let Some(i) = line.find(|i| i.under_way() && i.transfer.is_none_or(|t| t == transfer.0)) else {
        return;
    };
    i.transfer = Some(transfer.0);
    i.total += bytes.len();
    if i.total > MAX_CLIPBOARD {
        i.last = true;
    } else {
        i.buf.extend_from_slice(&bytes);
        i.last |= last;
    }
    ask_next(state);
}

/// A transfer ended without (all its) data.
pub fn cancelled(state: &mut State, transfer: TransferId) {
    if state.transfers.outgoing.remove(&transfer.0).is_some() {
        crate::drag::read_done(state, transfer, false);
        return;
    }
    // the number is not known when there was nothing to read at all
    let mine = |i: &Incoming| i.under_way() && i.transfer.is_none_or(|t| t == transfer.0);
    let line = &mut state.transfers.incoming;
    if let Some(at) = line.iter().position(mine) {
        // its pipe closes: the app reads the end
        line.remove(at);
    }
    ask_next(state);
}

/// Moves data along (called by the event loop when pipes are ready).
pub fn pump(state: &mut State) {
    let mut sends = Vec::new();
    for (t, o) in state.transfers.outgoing.iter_mut() {
        fill(o);
        let eof = o.pipe.is_none();
        if o.wanted && (o.buf.len() >= MAX_CHUNK || eof) {
            let n = o.buf.len().min(MAX_CHUNK);
            let chunk: Vec<u8> = o.buf.drain(..n).collect();
            o.total += n;
            let last = (eof && o.buf.is_empty()) || o.total >= MAX_CLIPBOARD;
            o.wanted = false;
            sends.push((*t, chunk, last));
        }
    }
    for (t, data, last) in sends {
        let transfer = TransferId(t);
        if last {
            state.transfers.outgoing.remove(&t);
        }
        let r = state.native.client.send(&Request::SendData {
            transfer,
            data,
            last,
        });
        state.native_result(r);
        if last {
            crate::drag::read_done(state, transfer, true);
        }
    }
    drain(state);
}

fn fill(o: &mut Outgoing) {
    let Some(pipe) = &o.pipe else {
        return;
    };
    let mut chunk = [0u8; 65536];
    while o.buf.len() < MAX_CHUNK {
        match rustix::io::read(pipe, &mut chunk) {
            Ok(0) => {
                o.pipe = None;
                return;
            }
            Ok(n) => o.buf.extend_from_slice(&chunk[..n]),
            Err(rustix::io::Errno::AGAIN) | Err(rustix::io::Errno::INTR) => return,
            Err(_) => {
                o.pipe = None;
                return;
            }
        }
    }
}

fn drain(state: &mut State) {
    for i in state.transfers.incoming.iter_mut() {
        while !i.buf.is_empty() {
            match rustix::io::write(&i.fd, &i.buf) {
                Ok(n) => {
                    i.buf.drain(..n);
                }
                Err(rustix::io::Errno::AGAIN) | Err(rustix::io::Errno::INTR) => break,
                // the app reads no further: what still comes goes nowhere
                Err(_) => i.buf.clear(),
            }
        }
    }
    state
        .transfers
        .incoming
        .retain(|i| !(i.last && i.buf.is_empty()));
}

/// Descriptors the loop should wait on: (fd, want-write).
pub fn poll_fds(state: &State) -> Vec<(BorrowedFd<'_>, bool)> {
    let mut out = Vec::new();
    for o in state.transfers.outgoing.values() {
        if let Some(p) = &o.pipe {
            if o.buf.len() < MAX_CHUNK {
                out.push((p.as_fd(), false));
            }
        }
    }
    for i in &state.transfers.incoming {
        if !i.buf.is_empty() {
            out.push((i.fd.as_fd(), true));
        }
    }
    out
}
