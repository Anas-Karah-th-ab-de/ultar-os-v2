//! The session bus of one cell: so that programs which know no other way reach the file chooser
//! portal (`super::portal`). It lies in the app's own runtime directory, only the app's processes
//! reach it, and nothing leads from it to the system's bus. Names, matches and messages between
//! the app's own processes work as they expect (single instance, activation of a second start).

use super::wire::{field, Msg, Reader, Writer, CALL, NO_REPLY, SIGNAL};
use rustix::event::{PollFd, PollFlags};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

/// Name of the bus and of its own object.
const BUS: &str = "org.freedesktop.DBus";
/// The portal's well-known name.
pub const PORTAL: &str = "org.freedesktop.portal.Desktop";
/// The portal's own name on the bus.
pub const PORTAL_UNIQUE: &str = ":1.0";
const MAX_CONNECTIONS: usize = 16;
const MAX_NAMES: usize = 128;
const MAX_MATCHES: usize = 1024;
/// Most bytes kept for a program that does not read.
const MAX_WAITING: usize = 4 << 20;

#[derive(Default)]
struct Conn {
    stream: Option<UnixStream>,
    input: Vec<u8>,
    output: Vec<u8>,
    /// The handshake is over.
    open: bool,
    /// It said hello: its messages are taken.
    hello: bool,
    matches: Vec<String>,
}

/// The bus.
pub struct Bus {
    listener: UnixListener,
    conns: BTreeMap<u32, Conn>,
    names: BTreeMap<String, u32>,
    last: u32,
    serial: u32,
    guid: String,
}

fn unique(id: u32) -> String {
    format!(":1.{id}")
}

/// Whether the match `rule` asks for the signal `msg`. Keys not known here count as fulfilled:
/// a program filters what it gets itself.
fn wants(rule: &str, msg: &Msg) -> bool {
    rule.split(',').all(|part| {
        let Some((key, value)) = part.split_once('=') else {
            return true;
        };
        let value = value.trim().trim_matches('\'');
        match key.trim() {
            "type" => value == "signal",
            "interface" => value == msg.get(field::INTERFACE),
            "member" => value == msg.get(field::MEMBER),
            "path" => value == msg.get(field::PATH),
            _ => true,
        }
    })
}

impl Bus {
    /// The bus at `path`.
    pub fn new(path: &Path) -> std::io::Result<Self> {
        let _ = std::fs::remove_file(path);
        let listener = UnixListener::bind(path)?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            conns: BTreeMap::new(),
            names: BTreeMap::new(),
            last: 0,
            serial: 0,
            guid: format!(
                "{:032x}",
                u128::from(std::process::id()) << 64 | 0x756c_7461
            ),
        })
    }

    /// What to wait for.
    pub fn poll_fds(&self) -> Vec<PollFd<'_>> {
        let mut fds = vec![PollFd::from_borrowed_fd(
            self.listener.as_fd(),
            PollFlags::IN,
        )];
        for conn in self.conns.values() {
            let Some(stream) = &conn.stream else { continue };
            let write = if conn.output.is_empty() {
                PollFlags::empty()
            } else {
                PollFlags::OUT
            };
            fds.push(PollFd::from_borrowed_fd(
                stream.as_fd(),
                PollFlags::IN | write,
            ));
        }
        fds
    }

    /// Reads, answers and passes on what is there; the calls for the portal come back, each with
    /// the caller's name in its sender field.
    pub fn step(&mut self) -> Vec<Msg> {
        while let Ok((stream, _)) = self.listener.accept() {
            if self.conns.len() < MAX_CONNECTIONS && stream.set_nonblocking(true).is_ok() {
                self.last += 1;
                let stream = Some(stream);
                let conn = Conn {
                    stream,
                    ..Conn::default()
                };
                self.conns.insert(self.last, conn);
            }
        }
        let mut calls = Vec::new();
        for id in self.conns.keys().copied().collect::<Vec<_>>() {
            if self.read(id, &mut calls).is_none() {
                self.leave(id);
            }
        }
        self.flush();
        calls
    }

    /// Sends what waits.
    pub fn flush(&mut self) {
        let mut gone = Vec::new();
        for (id, conn) in &mut self.conns {
            let Some(stream) = &mut conn.stream else {
                continue;
            };
            while !conn.output.is_empty() {
                match stream.write(&conn.output) {
                    Ok(n) if n > 0 => drop(conn.output.drain(..n)),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == ErrorKind::Interrupted => {}
                    _ => {
                        gone.push(*id);
                        break;
                    }
                }
            }
            if conn.output.len() > MAX_WAITING {
                gone.push(*id);
            }
        }
        gone.into_iter().for_each(|id| self.leave(id));
    }

    /// `None`: the connection is over.
    fn read(&mut self, id: u32, calls: &mut Vec<Msg>) -> Option<()> {
        let conn = self.conns.get_mut(&id)?;
        let mut buffer = [0u8; 16 * 1024];
        // bounded: a program that writes without end does not hold the others up
        for _ in 0..16 {
            match conn.stream.as_mut()?.read(&mut buffer) {
                Ok(0) => return None,
                Ok(n) => conn.input.extend_from_slice(&buffer[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return None,
            }
        }
        if !conn.open {
            self.handshake(id)?;
        }
        loop {
            let conn = self.conns.get_mut(&id)?;
            if !conn.open {
                return Some(());
            }
            let Some((msg, used)) = Msg::parse(&conn.input).ok()? else {
                return Some(());
            };
            conn.input.drain(..used);
            self.message(id, msg, calls)?;
        }
    }

    /// The text part before the first message. Who reaches the socket is the app itself (the
    /// directory is its own, 0700), so its word for who it is suffices.
    fn handshake(&mut self, id: u32) -> Option<()> {
        let conn = self.conns.get_mut(&id)?;
        while let Some(end) = conn.input.windows(2).position(|w| w == b"\r\n") {
            let line: Vec<u8> = conn.input.drain(..end + 2).collect();
            let line = String::from_utf8_lossy(&line[..end]).into_owned();
            let mut words = line.trim_start_matches('\0').split_ascii_whitespace();
            let say = match (words.next(), words.next(), words.next()) {
                (Some("AUTH"), Some("EXTERNAL"), None) => "DATA".to_owned(),
                (Some("AUTH"), Some("EXTERNAL"), Some(_)) | (Some("DATA"), ..) => {
                    format!("OK {}", self.guid)
                }
                (Some("AUTH"), ..) => "REJECTED EXTERNAL".to_owned(),
                (Some("BEGIN"), ..) => {
                    conn.open = true;
                    return Some(());
                }
                _ => "ERROR".to_owned(),
            };
            conn.output.extend_from_slice(say.as_bytes());
            conn.output.extend_from_slice(b"\r\n");
        }
        (conn.input.len() < 4096).then_some(())
    }

    fn leave(&mut self, id: u32) {
        let hello = self.conns.remove(&id).is_some_and(|c| c.hello);
        let owned: Vec<String> = (self.names.iter())
            .filter(|(_, owner)| **owner == id)
            .map(|(name, _)| name.clone())
            .collect();
        for name in owned {
            self.names.remove(&name);
            self.owner_changed(&name, &unique(id), "");
        }
        if hello {
            self.owner_changed(&unique(id), &unique(id), "");
        }
    }

    fn owner_changed(&mut self, name: &str, old: &str, new: &str) {
        let path = "/org/freedesktop/DBus";
        let body = Writer::default().text(name).text(old).text(new);
        let msg = Msg::signal(BUS, "", path, BUS, "NameOwnerChanged").body("sss", body);
        self.broadcast(msg);
    }

    fn owner(&self, name: &str) -> Option<String> {
        match name {
            BUS => Some(BUS.to_owned()),
            PORTAL | PORTAL_UNIQUE => Some(PORTAL_UNIQUE.to_owned()),
            name => self.connection(name).map(unique),
        }
    }

    /// The connection with the name `name`, its own or a well-known one.
    fn connection(&self, name: &str) -> Option<u32> {
        let own = name.strip_prefix(":1.").and_then(|n| n.parse().ok());
        own.or_else(|| self.names.get(name).copied())
            .filter(|id| self.conns.get(id).is_some_and(|c| c.hello))
    }

    /// Whether the program the signal `msg` is for asked for such signals.
    pub fn hears(&self, msg: &Msg) -> bool {
        let conn = self.connection(msg.get(field::DESTINATION));
        conn.and_then(|id| self.conns.get(&id))
            .is_some_and(|c| c.matches.iter().any(|rule| wants(rule, msg)))
    }

    fn put(&mut self, id: u32, msg: &Msg) {
        if let Some(conn) = self.conns.get_mut(&id) {
            conn.output.extend_from_slice(&msg.bytes());
        }
    }

    /// Sends a message of the bus or the portal to the one it names.
    pub fn send(&mut self, mut msg: Msg) {
        self.serial = self.serial.wrapping_add(1).max(1);
        msg.serial = self.serial;
        if let Some(id) = self.connection(msg.get(field::DESTINATION)) {
            self.put(id, &msg);
        }
    }

    fn broadcast(&mut self, mut msg: Msg) {
        if msg.serial == 0 {
            self.serial = self.serial.wrapping_add(1).max(1);
            msg.serial = self.serial;
        }
        let who: Vec<u32> = (self.conns.iter())
            .filter(|(_, c)| c.matches.iter().any(|rule| wants(rule, &msg)))
            .map(|(id, _)| *id)
            .collect();
        who.into_iter().for_each(|id| self.put(id, &msg));
    }

    fn message(&mut self, id: u32, mut msg: Msg, calls: &mut Vec<Msg>) -> Option<()> {
        msg.fields[field::SENDER] = unique(id);
        let hello = self.conns.get(&id)?.hello;
        let to = msg.get(field::DESTINATION).to_owned();
        if msg.kind == CALL && to == BUS {
            if !hello && msg.get(field::MEMBER) != "Hello" {
                return None;
            }
            self.own_call(id, &msg);
            return Some(());
        }
        // the first message is always the greeting
        hello.then_some(())?;
        if to.is_empty() {
            if msg.kind == SIGNAL {
                self.broadcast(msg);
            }
        } else if to == PORTAL || to == PORTAL_UNIQUE {
            if msg.kind == CALL {
                calls.push(msg);
            }
        } else if let Some(other) = self.connection(&to) {
            self.put(other, &msg);
        } else if msg.kind == CALL && msg.flags & NO_REPLY == 0 {
            let name = "org.freedesktop.DBus.Error.ServiceUnknown";
            self.send(msg.error(BUS, name, "no such name in this app's cell"));
        }
        Some(())
    }

    /// A call to the bus itself.
    fn own_call(&mut self, id: u32, msg: &Msg) {
        let member = msg.get(field::MEMBER);
        let text = Reader::new(&msg.body).text().unwrap_or("").to_owned();
        let answer = msg.answer(BUS);
        let w = Writer::default;
        let answer = match member {
            "Hello" => return self.greet(id, answer),
            "RequestName" => return self.request_name(id, &text, answer),
            "ReleaseName" => answer.body("u", w().u32(self.release_name(id, &text))),
            "AddMatch" => {
                let conn = self.conns.get_mut(&id);
                if let Some(conn) = conn.filter(|c| c.matches.len() < MAX_MATCHES) {
                    conn.matches.push(text);
                }
                answer
            }
            "RemoveMatch" => {
                if let Some(conn) = self.conns.get_mut(&id) {
                    if let Some(at) = conn.matches.iter().position(|m| *m == text) {
                        conn.matches.swap_remove(at);
                    }
                }
                answer
            }
            "GetNameOwner" => match self.owner(&text) {
                Some(owner) => answer.body("s", w().text(&owner)),
                None => {
                    let name = "org.freedesktop.DBus.Error.NameHasNoOwner";
                    msg.error(BUS, name, "no such name in this app's cell")
                }
            },
            "NameHasOwner" => {
                let there = u32::from(self.owner(&text).is_some());
                answer.body("b", w().u32(there))
            }
            "StartServiceByName" if self.owner(&text).is_some() => answer.body("u", w().u32(2)),
            "ListNames" | "ListActivatableNames" => {
                let names = self.known_names(member == "ListNames");
                answer.body("as", w().texts(names.iter().map(String::as_str)))
            }
            "GetId" => answer.body("s", w().text(&self.guid)),
            "GetConnectionUnixUser" if self.owner(&text).is_some() => {
                let uid = rustix::process::getuid().as_raw();
                answer.body("u", w().u32(uid))
            }
            _ => {
                let name = "org.freedesktop.DBus.Error.UnknownMethod";
                msg.error(BUS, name, "not offered in this app's cell")
            }
        };
        self.send(answer);
    }

    fn greet(&mut self, id: u32, answer: Msg) {
        let me = unique(id);
        if let Some(conn) = self.conns.get_mut(&id) {
            conn.hello = true;
        }
        let name = || Writer::default().text(&me);
        self.send(answer.body("s", name()));
        let acquired = Msg::signal(BUS, &me, "/org/freedesktop/DBus", BUS, "NameAcquired");
        self.send(acquired.body("s", name()));
        self.owner_changed(&me, "", &me);
    }

    /// The bus and the portal, and with `all` whoever is there now.
    fn known_names(&self, all: bool) -> Vec<String> {
        let mut names = vec![BUS.to_owned(), PORTAL.to_owned()];
        if all {
            names.extend(self.names.keys().cloned());
            names.extend(self.conns.keys().map(|id| unique(*id)));
        }
        names
    }

    /// 1: released, 2: nobody has it, 3: another one has it.
    fn release_name(&mut self, id: u32, name: &str) -> u32 {
        match self.names.get(name) {
            None => 2,
            Some(owner) if *owner != id => 3,
            Some(_) => {
                self.names.remove(name);
                self.owner_changed(name, &unique(id), "");
                1
            }
        }
    }

    fn request_name(&mut self, id: u32, name: &str, answer: Msg) {
        let owner = self.names.get(name).copied();
        let usable = name.contains('.') && !name.starts_with(':') && name.len() <= 255;
        let taken = !usable || self.owner(name).is_some() || self.names.len() >= MAX_NAMES;
        let code = match owner {
            Some(owner) if owner == id => 4,
            _ if taken => 3,
            _ => {
                self.names.insert(name.to_owned(), id);
                self.owner_changed(name, "", &unique(id));
                1
            }
        };
        self.send(answer.body("u", Writer::default().u32(code)));
    }
}
