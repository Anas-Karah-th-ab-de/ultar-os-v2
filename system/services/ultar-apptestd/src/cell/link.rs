//! The cell's only way out: the socket to the service. A connection is a [`Wire`] – bytes go
//! into and come out of [`Ask::Send`] and [`Ask::Read`] –, so HTTP and TLS above it do not know
//! that they hold no socket.

use crate::wire::{self, Ask, Found, Reply, MAX_CHUNK};
use std::io::{ErrorKind, Read, Write};

/// The test has ended (or the service is gone): the cell stops where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Over;

/// How a connection came about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// It is open.
    Open,
    /// Nothing listens there.
    Closed,
    /// No answer in time.
    Silent,
    /// Not confirmed.
    Refused,
}

/// What a wait for bytes brought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Came {
    /// Bytes.
    Bytes(Vec<u8>),
    /// Nothing in time.
    Nothing,
    /// The other side ended the connection.
    End,
}

/// The way to the service.
pub struct Link<S> {
    socket: S,
}

impl<S: Read + Write> Link<S> {
    /// The talk over `socket`.
    pub fn new(socket: S) -> Self {
        Self { socket }
    }

    /// The next frame of the service.
    pub fn hear(&mut self) -> Result<Reply, Over> {
        match wire::read(&mut self.socket) {
            Ok(Reply::Over) | Err(_) => Err(Over),
            Ok(reply) => Ok(reply),
        }
    }

    /// Says something that has no answer.
    pub fn say(&mut self, ask: &Ask) -> Result<(), Over> {
        wire::write(&mut self.socket, ask).map_err(|_| Over)
    }

    /// Asks and waits for the answer.
    pub fn ask(&mut self, ask: &Ask) -> Result<Reply, Over> {
        self.say(ask)?;
        self.hear()
    }

    /// Connects to `host` at `port`.
    pub fn open(&mut self, host: &str, port: u16) -> Result<Answer, Over> {
        let host = host.to_owned();
        Ok(match self.ask(&Ask::Open { host, port })? {
            Reply::Ok => Answer::Open,
            Reply::Closed => Answer::Closed,
            Reply::Refused => Answer::Refused,
            _ => Answer::Silent,
        })
    }

    /// Sends `bytes`; `false`: the connection is gone.
    pub fn send(&mut self, bytes: &[u8]) -> Result<bool, Over> {
        for chunk in bytes.chunks(MAX_CHUNK) {
            if self.ask(&Ask::Send(chunk.to_vec()))? != Reply::Ok {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// What comes within `wait_ms`.
    pub fn read(&mut self, wait_ms: u32) -> Result<Came, Over> {
        Ok(match self.ask(&Ask::Read(wait_ms))? {
            Reply::Bytes(bytes) if !bytes.is_empty() => Came::Bytes(bytes),
            Reply::Silent => Came::Nothing,
            _ => Came::End,
        })
    }

    /// Reports something.
    pub fn found(&mut self, found: Found) -> Result<(), Over> {
        self.say(&Ask::Found(found))
    }
}

/// The open connection as a stream; a wait of `wait_ms` without bytes is an error of the kind
/// `TimedOut`; the end of the test is an error too and stands in [`Wire::over`].
pub struct Wire<'a, S> {
    link: &'a mut Link<S>,
    wait_ms: u32,
    rest: Vec<u8>,
    /// The test ended while the stream was used.
    pub over: bool,
}

impl<'a, S: Read + Write> Wire<'a, S> {
    /// The connection open now.
    pub fn new(link: &'a mut Link<S>, wait_ms: u32) -> Self {
        Self {
            link,
            wait_ms,
            rest: Vec::new(),
            over: false,
        }
    }

    /// The connection with bytes that were read from it already.
    pub fn with(link: &'a mut Link<S>, wait_ms: u32, rest: Vec<u8>) -> Self {
        Self {
            rest,
            ..Self::new(link, wait_ms)
        }
    }

    fn ended<T>(&mut self) -> std::io::Result<T> {
        self.over = true;
        Err(std::io::Error::other("the test is over"))
    }
}

impl<S: Read + Write> Read for Wire<'_, S> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        if self.rest.is_empty() && !into.is_empty() {
            match self.link.read(self.wait_ms) {
                Ok(Came::Bytes(bytes)) => self.rest = bytes,
                Ok(Came::Nothing) => return Err(ErrorKind::TimedOut.into()),
                Ok(Came::End) => return Ok(0),
                Err(Over) => return self.ended(),
            }
        }
        let n = self.rest.len().min(into.len());
        into[..n].copy_from_slice(&self.rest[..n]);
        self.rest.drain(..n);
        Ok(n)
    }
}

impl<S: Read + Write> Write for Wire<'_, S> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        match self.link.send(bytes) {
            Ok(true) => Ok(bytes.len()),
            Ok(false) => Err(ErrorKind::BrokenPipe.into()),
            Err(Over) => self.ended(),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
