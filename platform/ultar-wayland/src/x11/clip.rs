//! The clipboard between X11 programs and everybody else (the X selection `CLIPBOARD`). What a
//! program copies is offered to other apps by its types and read from it when one pastes; what
//! others offer the window manager owns in the programs' eyes and fetches when one asks. Content
//! passes through the same pipes as that of Wayland programs (`crate::transfers`).

use super::wm::{answered, Did, Manager, Order, Told};
use crate::limits::MAX_CLIPBOARD;
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};
use x11rb::connection::RequestConnection as _;
use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask as Mask};
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

/// Most types of one copy that are looked at.
const MAX_TYPES: usize = 64;
/// Longest wait for a program that was asked for its content.
const PATIENCE: Duration = Duration::from_secs(10);
/// Most pastes of programs that wait at once.
const MAX_ASKED: usize = 8;
/// The text type of old programs: Latin-1 (ICCCM 2.6.2).
const OLD_TEXT: &str = "STRING";

/// Content that is read from a program for another app.
struct Reading {
    /// The program's name of the type.
    name: String,
    to: OwnedFd,
    data: Vec<u8>,
    /// It comes in pieces (ICCCM 2.7.2).
    pieces: bool,
    /// When it is given up.
    until: Option<Instant>,
}

/// The clipboard's state on the window manager's thread.
pub struct Clip {
    /// Types other apps offer (empty: none, or a program here copied last).
    offered: Vec<String>,
    /// Programs that wait for content, by number.
    asked: HashMap<u32, SelectionRequestEvent>,
    last: u32,
    /// Reads from programs, one after the other; the first is under way.
    reading: VecDeque<Reading>,
    back: Back,
}

/// Orders to the window manager's thread from one that read a pipe, and its bell.
pub type Back = (Sender<Order>, Arc<UnixStream>);

/// The names of the types `atoms`.
fn names(wm: &Manager, atoms: &[Atom]) -> Did<Vec<String>> {
    let cookies: Vec<_> = (atoms.iter().take(MAX_TYPES))
        .map(|atom| wm.conn.get_atom_name(*atom))
        .collect::<Result<_, _>>()?;
    let mut names = Vec::new();
    for cookie in cookies {
        let name = answered(cookie.reply())?.map(|r| r.name);
        names.extend(name.and_then(|n| String::from_utf8(n).ok()));
    }
    Ok(names)
}

impl Clip {
    /// Watches the clipboard of `wm`'s server; what is read from pipes comes back by `back`.
    pub fn new(wm: &Manager, back: Back) -> Result<Self, Box<dyn std::error::Error>> {
        wm.conn.xfixes_query_version(5, 0)?.reply()?;
        let mask = Mask::SET_SELECTION_OWNER
            | Mask::SELECTION_WINDOW_DESTROY
            | Mask::SELECTION_CLIENT_CLOSE;
        wm.conn
            .xfixes_select_selection_input(wm.own, wm.atoms.CLIPBOARD, mask)?;
        Ok(Self {
            offered: Vec::new(),
            asked: HashMap::new(),
            last: 0,
            reading: VecDeque::new(),
            back,
        })
    }

    /// Whether a program is awaited (then `tick` counts).
    pub fn waits(&self) -> bool {
        !self.reading.is_empty()
    }

    /// Gives up a program that does not answer.
    pub fn tick(&mut self) {
        let late = |r: &Reading| r.until.is_some_and(|until| Instant::now() > until);
        if self.reading.front().is_some_and(late) {
            // its pipe closes: whoever pastes reads the end
            self.reading.pop_front();
        }
    }

    /// Handles an event about the clipboard; `false`: it is not about it.
    pub fn event(&mut self, wm: &mut Manager, event: &Event) -> Did<bool> {
        match event {
            Event::XfixesSelectionNotify(e) if e.selection == wm.atoms.CLIPBOARD => {
                if e.owner != wm.own {
                    self.offered.clear();
                    self.copied(wm, e.owner)?;
                }
            }
            Event::SelectionNotify(e) if e.requestor == wm.own => self.told(wm, e)?,
            Event::SelectionRequest(e) if e.owner == wm.own => self.asks(wm, e)?,
            Event::PropertyNotify(e) if e.window == wm.own => {
                let mine = e.atom == wm.atoms.ULTAR_CLIP && e.state == Property::NEW_VALUE;
                if mine && self.reading.front().is_some_and(|r| r.pieces) {
                    self.piece(wm)?;
                }
            }
            _ => return Ok(false),
        }
        self.next(wm)?;
        Ok(true)
    }

    /// Another program owns the clipboard: it is asked for its types.
    fn copied(&mut self, wm: &Manager, owner: Window) -> Did {
        if owner == NONE {
            wm.speaker.say(Told::Copied(Vec::new()));
            return Ok(());
        }
        let (own, a) = (wm.own, &wm.atoms);
        wm.conn
            .convert_selection(own, a.CLIPBOARD, a.TARGETS, a.TARGETS, CURRENT_TIME)?;
        Ok(())
    }

    /// The answer of a program that owns the clipboard.
    fn told(&mut self, wm: &Manager, e: &SelectionNotifyEvent) -> Did {
        let a = &wm.atoms;
        if e.target == a.TARGETS {
            let types = match e.property {
                NONE => Vec::new(),
                property => {
                    let kind = AtomEnum::ATOM;
                    let cookie = (wm.conn).get_property(true, wm.own, property, kind, 0, 1024)?;
                    let answer = answered(cookie.reply())?;
                    answer
                        .and_then(|r| Some(r.value32()?.collect()))
                        .unwrap_or_default()
                }
            };
            let types = names(wm, &types)?;
            wm.speaker.say(Told::Copied(types));
            return Ok(());
        }
        if e.property == NONE {
            self.reading.pop_front();
            return Ok(());
        }
        self.piece(wm)
    }

    /// Takes the property the program wrote.
    fn piece(&mut self, wm: &Manager) -> Did {
        let (own, property) = (wm.own, wm.atoms.ULTAR_CLIP);
        let all = u32::MAX / 4;
        let cookie = (wm.conn).get_property(true, own, property, AtomEnum::ANY, 0, all)?;
        let answer = answered(cookie.reply())?;
        let Some(reading) = self.reading.front_mut() else {
            return Ok(());
        };
        let Some(answer) = answer else {
            self.reading.pop_front();
            return Ok(());
        };
        reading.until = Some(Instant::now() + PATIENCE);
        if answer.type_ == wm.atoms.INCR {
            // deleting the property (done by reading it) asks for the first piece
            reading.pieces = true;
            return Ok(());
        }
        let last = answer.value.is_empty() || !reading.pieces;
        reading.data.extend_from_slice(&answer.value);
        if last || reading.data.len() > MAX_CLIPBOARD {
            if let Some(done) = self.reading.pop_front() {
                let old = done.name == OLD_TEXT;
                write(done.to, if old { from_old(done.data) } else { done.data });
            }
        }
        Ok(())
    }

    /// Another app reads `name` of what a program copied into `to`.
    pub fn give(&mut self, wm: &Manager, name: String, to: OwnedFd) -> Did {
        self.reading.push_back(Reading {
            name,
            to,
            data: Vec::new(),
            pieces: false,
            until: None,
        });
        self.next(wm)
    }

    /// Asks for the first read that was not asked for yet.
    fn next(&mut self, wm: &Manager) -> Did {
        let Some(reading) = self.reading.front_mut().filter(|r| r.until.is_none()) else {
            return Ok(());
        };
        reading.until = Some(Instant::now() + PATIENCE);
        let name = reading.name.as_bytes();
        let Some(target) = answered(wm.conn.intern_atom(false, name)?.reply())? else {
            return Ok(());
        };
        let (own, a) = (wm.own, &wm.atoms);
        wm.conn
            .convert_selection(own, a.CLIPBOARD, target.atom, a.ULTAR_CLIP, CURRENT_TIME)?;
        Ok(())
    }

    /// Other apps offer `types` (as the programs name them); none: nothing to paste.
    pub fn offer(&mut self, wm: &Manager, types: Vec<String>) -> Did {
        let had = !self.offered.is_empty();
        self.offered = types;
        let owner = match (self.offered.is_empty(), had) {
            (false, _) => wm.own,
            (true, true) => NONE,
            // a program's own copy stays
            (true, false) => return Ok(()),
        };
        let clipboard = wm.atoms.CLIPBOARD;
        wm.conn
            .set_selection_owner(owner, clipboard, CURRENT_TIME)?;
        Ok(())
    }

    /// A program pastes what others offer.
    fn asks(&mut self, wm: &Manager, e: &SelectionRequestEvent) -> Did {
        let a = &wm.atoms;
        // an old program names no property: the target's name is meant
        let property = if e.property == NONE {
            e.target
        } else {
            e.property
        };
        let e = SelectionRequestEvent { property, ..*e };
        if e.selection != a.CLIPBOARD || self.offered.is_empty() {
            return answer(wm, &e, false);
        }
        if e.target == a.TARGETS {
            let mut atoms = vec![a.TARGETS];
            for name in &self.offered {
                let cookie = wm.conn.intern_atom(false, name.as_bytes())?;
                atoms.extend(answered(cookie.reply())?.map(|r| r.atom));
            }
            let (to, kind) = (e.requestor, AtomEnum::ATOM);
            let replace = PropMode::REPLACE;
            wm.conn
                .change_property32(replace, to, property, kind, &atoms)?;
            return answer(wm, &e, true);
        }
        let name = names(wm, &[e.target])?.pop().unwrap_or_default();
        let known = self.offered.contains(&name) && self.asked.len() < MAX_ASKED;
        if !known {
            return answer(wm, &e, false);
        }
        let (orders, bell) = self.back.clone();
        self.last = self.last.wrapping_add(1);
        let number = self.last;
        self.asked.insert(number, e);
        let Ok((from, to)) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC) else {
            return self.arrived(wm, number, &[]);
        };
        wm.speaker.say(Told::Paste(name, to));
        // the pipe ends when the content is over, or at once when there is none
        std::thread::spawn(move || {
            let mut data = Vec::new();
            let from = std::fs::File::from(from).take(MAX_CLIPBOARD as u64);
            let _ = { from }.read_to_end(&mut data);
            let _ = orders.send(Order::Arrived(number, data));
            let _ = (&*bell).write(&[1]);
        });
        Ok(())
    }

    /// The content for the program's question `number` is there.
    pub fn arrived(&mut self, wm: &Manager, number: u32, data: &[u8]) -> Did {
        let Some(e) = self.asked.remove(&number) else {
            return Ok(());
        };
        let old = (e.target == u32::from(AtomEnum::STRING)).then(|| to_old(data));
        let data = old.as_deref().unwrap_or(data);
        // what the server does not take in one piece is not given (16 MiB, the clipboard's limit)
        let fits = data.len() + 64 < wm.conn.maximum_request_bytes();
        if data.is_empty() || !fits {
            return answer(wm, &e, false);
        }
        let (to, replace) = (e.requestor, PropMode::REPLACE);
        wm.conn
            .change_property8(replace, to, e.property, e.target, data)?;
        answer(wm, &e, true)
    }
}

/// A program's old text for everybody else; many programs give UTF-8 there against the rules.
fn from_old(text: Vec<u8>) -> Vec<u8> {
    match std::str::from_utf8(&text) {
        Ok(_) => text,
        Err(_) => text
            .iter()
            .map(|b| char::from(*b))
            .collect::<String>()
            .into(),
    }
}

/// Text for a program that asks for the old type: what that does not know is a question mark.
fn to_old(text: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(text);
    text.chars()
        .map(|c| u8::try_from(c).unwrap_or(b'?'))
        .collect()
}

/// Tells the program that asked with `e` whether the content is in its property.
fn answer(wm: &Manager, e: &SelectionRequestEvent, there: bool) -> Did {
    let event = SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: e.time,
        requestor: e.requestor,
        selection: e.selection,
        target: e.target,
        property: if there { e.property } else { NONE },
    };
    let mask = EventMask::NO_EVENT;
    wm.conn.send_event(false, e.requestor, mask, event)?;
    Ok(())
}

/// Writes `data` into the pipe on a thread of its own: the other app reads as fast as it likes.
fn write(to: OwnedFd, data: Vec<u8>) {
    let _ = std::thread::Builder::new()
        .name("ultar-wayland-x11-clip".into())
        .spawn(move || {
            let _ = std::fs::File::from(to).write_all(&data);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_programs_speak_latin_1() {
        assert_eq!(from_old(b"Gr\xfc\xdfe".to_vec()), "Grüße".as_bytes());
        assert_eq!(from_old("Grüße".into()), "Grüße".as_bytes());
        assert_eq!(to_old("Grüße سلام".as_bytes()), b"Gr\xfc\xdfe ????");
    }
}
