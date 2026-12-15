//! The engine host's end of the browser socket: commands in, events out, the frame buffer
//! descriptors out with `SCM_RIGHTS`. Reading never blocks; writing waits only for room in the
//! socket. Used by the WPE WebKit host (`external/wpe-host`); the Servo host carries the same
//! code as its `link` module.

use super::{Command, DecodeError, Decoder, HostEvent, MAX_MESSAGE};
use rustix::event::{poll, PollFd, PollFlags};
use rustix::io::Errno;
use rustix::net::{sendmsg, SendAncillaryBuffer, SendAncillaryMessage, SendFlags};
use std::io::{self, IoSlice, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;

/// Why the link to the browser ended.
#[derive(Debug)]
pub enum LinkError {
    /// The browser closed its end.
    Closed,
    /// The browser sent something outside the protocol.
    Protocol(DecodeError),
    /// The socket failed.
    Io(io::Error),
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LinkError::Closed => f.write_str("browser closed the link"),
            LinkError::Protocol(e) => write!(f, "browser protocol: {e}"),
            LinkError::Io(e) => write!(f, "link i/o: {e}"),
        }
    }
}

impl std::error::Error for LinkError {}

impl From<io::Error> for LinkError {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset => LinkError::Closed,
            _ => LinkError::Io(e),
        }
    }
}

impl From<Errno> for LinkError {
    fn from(e: Errno) -> Self {
        LinkError::from(io::Error::from(e))
    }
}

/// The socket to the browser.
#[derive(Debug)]
pub struct HostLink {
    socket: UnixStream,
    decoder: Decoder,
    /// The browser closed its end; what it sent before is still handed out.
    closed: bool,
}

impl HostLink {
    /// The link over standard input (how the browser starts a host).
    pub fn from_stdin() -> io::Result<HostLink> {
        let fd: OwnedFd = io::stdin().as_fd().try_clone_to_owned()?;
        HostLink::from_socket(UnixStream::from(fd))
    }

    /// The link over a connected socket.
    pub fn from_socket(socket: UnixStream) -> io::Result<HostLink> {
        socket.set_nonblocking(true)?;
        Ok(HostLink {
            socket,
            decoder: Decoder::default(),
            closed: false,
        })
    }

    /// The socket, to wait on.
    pub fn fd(&self) -> BorrowedFd<'_> {
        self.socket.as_fd()
    }

    /// Every whole command that has arrived (empty when none). A browser that closed its end
    /// is reported only when its last commands are handed out: a `Quit` right before the
    /// close is never lost.
    pub fn receive(&mut self) -> Result<Vec<Command>, LinkError> {
        let mut data = [0u8; 16 * 1024];
        while !self.closed {
            match (&self.socket).read(&mut data) {
                Ok(0) => self.closed = true,
                Ok(n) => {
                    if self.decoder.pending() + n > 4 * MAX_MESSAGE {
                        return Err(LinkError::Protocol(DecodeError::BadLength));
                    }
                    self.decoder.push(&data[..n]);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.into()),
            }
        }
        let mut commands = Vec::new();
        while let Some((kind, payload)) =
            self.decoder.next_message().map_err(LinkError::Protocol)?
        {
            commands.push(Command::decode(kind, &payload).map_err(LinkError::Protocol)?);
        }
        if self.closed && commands.is_empty() {
            return Err(LinkError::Closed);
        }
        Ok(commands)
    }

    /// Sends an event.
    pub fn send(&self, event: &HostEvent) -> Result<(), LinkError> {
        self.send_rest(&event.encode())
    }

    /// Sends an event with one descriptor (the buffer of [`HostEvent::Buffer`]).
    pub fn send_with_fd(&self, event: &HostEvent, fd: BorrowedFd<'_>) -> Result<(), LinkError> {
        let bytes = event.encode();
        let fds = [fd];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        if !control.push(SendAncillaryMessage::ScmRights(&fds)) {
            return Err(LinkError::Io(io::Error::other("ancillary buffer")));
        }
        loop {
            self.wait_writable()?;
            match sendmsg(
                &self.socket,
                &[IoSlice::new(&bytes)],
                &mut control,
                SendFlags::NOSIGNAL,
            ) {
                Ok(n) => return self.send_rest(&bytes[n..]),
                Err(Errno::AGAIN | Errno::INTR) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn send_rest(&self, mut bytes: &[u8]) -> Result<(), LinkError> {
        while !bytes.is_empty() {
            match (&self.socket).write(bytes) {
                Ok(0) => return Err(LinkError::Closed),
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.wait_writable()?,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    fn wait_writable(&self) -> Result<(), LinkError> {
        let mut fds = [PollFd::new(&self.socket, PollFlags::OUT)];
        match poll(&mut fds, None) {
            Ok(_) | Err(Errno::INTR) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::remote::RemoteEngine;
    use crate::engine::{EngineEvent, TabId, WebEngine};

    /// A host end and the browser's engine over one socket pair.
    fn pair() -> (HostLink, RemoteEngine) {
        let (host, browser) = UnixStream::pair().unwrap();
        (
            HostLink::from_socket(host).unwrap(),
            RemoteEngine::with_socket(OwnedFd::from(browser)),
        )
    }

    #[test]
    fn commands_of_the_browser_arrive_whole_and_in_order() {
        let (mut link, mut engine) = pair();
        assert!(link.receive().unwrap().is_empty(), "nothing sent yet");
        let tab = engine.create_tab(false).unwrap();
        engine.load(tab, "https://ultar.example/").unwrap();
        let commands = link.receive().unwrap();
        assert_eq!(
            commands,
            vec![
                Command::CreateTab(tab, false),
                Command::Load(tab, "https://ultar.example/".into())
            ]
        );
    }

    #[test]
    fn what_the_browser_said_before_it_closed_still_arrives() {
        let (mut link, mut engine) = pair();
        let tab = engine.create_tab(false).unwrap();
        drop(engine); // says Quit and closes
        assert_eq!(
            link.receive().unwrap(),
            vec![Command::CreateTab(tab, false), Command::Quit]
        );
        assert!(matches!(link.receive(), Err(LinkError::Closed)));
        assert!(
            matches!(link.receive(), Err(LinkError::Closed)),
            "and stays closed"
        );
    }

    #[test]
    fn an_event_reaches_the_browser_and_a_closed_browser_is_noticed() {
        let (mut link, mut engine) = pair();
        let tab = engine.create_tab(false).unwrap();
        assert_eq!(tab, TabId(1));
        link.send(&HostEvent::Engine(EngineEvent::Title {
            tab,
            title: "عنوان".into(),
        }))
        .unwrap();
        let events = engine
            .poll(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        assert!(matches!(&events[..], [EngineEvent::Title { title, .. }] if title == "عنوان"));
        drop(engine);
        // what it said last is handed out first, then the end of the stream
        assert_eq!(link.receive().unwrap().last(), Some(&Command::Quit));
        assert!(matches!(link.receive(), Err(LinkError::Closed)));
    }
}
