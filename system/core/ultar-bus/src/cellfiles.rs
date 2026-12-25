//! The files channel of a cell without a bus (apps from other systems, OFFEN-PLAN 9.6d): one
//! connected socket between the launcher and the bridge in the cell (`ultar-wayland`), made by the
//! launcher for exactly this start. Over it the bridge asks for what a native app asks the launcher
//! on the bus – `launcher.pick`, `save_begin`, `save_end` – and says when work of the person lies
//! in the app's own folder ([`UNSAVED`]); nothing else.
//!
//! Every message is one frame of [`FRAME`] bytes, a line of text filled up with zeros; a descriptor
//! travels with the first byte of its frame. The peer in the cell is the app itself: whatever is
//! malformed ends the channel, nothing is guessed.

use crate::messages::filepick::Purpose;
use crate::messages::launcher::file_name_ok;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use ultar_sys::fdpass::{recv_with_fds, send_with_fds};

/// Name of the variable that tells the bridge where the channel is: `0`, the standard input is it,
/// or [`ARRIVES`].
pub const CHANNEL_ENV: &str = "ULTAR_FILES_FD";
/// The standard input is for something else (the lines the runtime of an Android app reads); the
/// channel comes as a descriptor with its first byte ([`send_ahead`], [`arrived`]).
pub const ARRIVES: &str = "arrives";
/// Bytes of every message.
pub const FRAME: usize = 384;
/// The folder in the app's data where the bridge keeps what it could not bring back into the
/// person's file.
pub const UNSAVED: &str = "Ultar-unsaved";
/// The list beside it: the name of every file that was put there, a line each, until the launcher
/// told the person ([`Ask::Kept`], the end of the cell, the next sign-in).
pub const UNSAVED_LIST: &str = ".ultar-unsaved";

/// What the bridge asks. `id` comes back with the answer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ask {
    /// The person shall choose a file (`File`, `Edit`, or `Save` with a suggested name), or
    /// several (`Several`: one [`Answer::Chosen`] each, then [`Answer::Cancelled`]).
    Pick {
        /// Number of the question.
        id: u32,
        /// What the file is for; never a folder.
        purpose: Purpose,
        /// The name suggested for a new file (empty: none).
        name: String,
    },
    /// Begin to save into the file whose descriptor comes along.
    Begin {
        /// Number of the question.
        id: u32,
    },
    /// End the save `ticket`: `keep` puts the copy in the file's place.
    End {
        /// Number of the question.
        id: u32,
        /// The save.
        ticket: u64,
        /// Whether the copy is whole.
        keep: bool,
    },
    /// Something an earlier run left lies in [`UNSAVED`] now: the person is told what
    /// [`UNSAVED_LIST`] names.
    Kept {
        /// Number of the question.
        id: u32,
    },
}

/// What the launcher answers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Answer {
    /// The chosen file's name; its descriptor comes along.
    Chosen {
        /// Its name, never its place.
        name: String,
    },
    /// The person chose nothing, or nothing more.
    Cancelled,
    /// The copy to write into; its descriptor comes along.
    Copy {
        /// The save.
        ticket: u64,
    },
    /// The save ended; whether the file has the new content. (To [`Ask::Kept`]: it was heard.)
    Saved(bool),
    /// Not given.
    Refused,
}

impl Ask {
    /// The number of the question.
    pub fn id(&self) -> u32 {
        match self {
            Self::Pick { id, .. } | Self::Begin { id } => *id,
            Self::End { id, .. } | Self::Kept { id } => *id,
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Pick { id, purpose, name } => format!("{id} pick {} {name}", purpose.word()),
            Self::Begin { id } => format!("{id} begin"),
            Self::End { id, ticket, keep } => format!("{id} end {ticket} {}", u8::from(*keep)),
            Self::Kept { id } => format!("{id} kept"),
        }
    }

    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.splitn(4, ' ');
        let id = parts.next()?.parse().ok()?;
        let (word, a, b) = (parts.next()?, parts.next(), parts.next());
        match (word, a, b) {
            ("pick", Some(purpose), Some(name)) => {
                let purpose = Purpose::parse(purpose).filter(|p| *p != Purpose::Folder)?;
                let suggested = purpose == Purpose::Save && file_name_ok(name);
                (name.is_empty() || suggested).then(|| Self::Pick {
                    id,
                    purpose,
                    name: name.to_owned(),
                })
            }
            ("begin", None, None) => Some(Self::Begin { id }),
            ("kept", None, None) => Some(Self::Kept { id }),
            ("end", Some(ticket), Some(keep @ ("0" | "1"))) => Some(Self::End {
                id,
                ticket: ticket.parse().ok()?,
                keep: keep == "1",
            }),
            _ => None,
        }
    }
}

impl Answer {
    fn text(&self, id: u32) -> String {
        match self {
            Self::Chosen { name } => format!("{id} chosen {name}"),
            Self::Cancelled => format!("{id} cancelled"),
            Self::Copy { ticket } => format!("{id} copy {ticket}"),
            Self::Saved(saved) => format!("{id} saved {}", u8::from(*saved)),
            Self::Refused => format!("{id} refused"),
        }
    }

    fn parse(text: &str) -> Option<(u32, Self)> {
        let mut parts = text.splitn(3, ' ');
        let id = parts.next()?.parse().ok()?;
        let answer = match (parts.next()?, parts.next()) {
            ("chosen", Some(name)) => Self::Chosen {
                name: name.to_owned(),
            },
            ("cancelled", None) => Self::Cancelled,
            ("copy", Some(ticket)) => Self::Copy {
                ticket: ticket.parse().ok()?,
            },
            ("saved", Some(saved)) => Self::Saved(saved == "1"),
            ("refused", None) => Self::Refused,
            _ => return None,
        };
        Some((id, answer))
    }
}

/// One end of the channel.
#[derive(Debug)]
pub struct Channel {
    stream: UnixStream,
    frame: Vec<u8>,
    fd: Option<OwnedFd>,
}

/// Sends the cell's end of a channel ahead of everything else on `input`, whose other end becomes
/// the standard input of the cell.
pub fn send_ahead(input: &UnixStream, channel: &UnixStream) -> io::Result<()> {
    send_with_fds(input.as_fd(), b"\n", &[channel.as_fd()]).map(drop)
}

/// Takes the channel that came ahead on the standard input; what follows stays there.
pub fn arrived(input: BorrowedFd<'_>) -> io::Result<UnixStream> {
    let got = recv_with_fds(input, &mut [0], 1)?;
    let channel = got.fds.into_iter().next().filter(|_| !got.truncated);
    channel.map(UnixStream::from).ok_or_else(malformed)
}

fn malformed() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

/// Sends one frame on `stream`. On a stream that does not block a peer that reads nothing costs
/// an error, never a wait.
fn send(stream: &UnixStream, text: &str, fd: Option<BorrowedFd<'_>>) -> io::Result<()> {
    let mut frame = [0u8; FRAME];
    let bytes = text.as_bytes();
    if bytes.len() > FRAME || bytes.contains(&0) {
        return Err(malformed());
    }
    frame[..bytes.len()].copy_from_slice(bytes);
    let mut sent = send_with_fds(stream.as_fd(), &frame, fd.as_slice())?;
    while sent < FRAME {
        match send_with_fds(stream.as_fd(), &frame[sent..], &[])? {
            0 => return Err(io::ErrorKind::WriteZero.into()),
            n => sent += n,
        }
    }
    Ok(())
}

impl Channel {
    /// The channel on `stream`.
    pub fn new(stream: UnixStream) -> Self {
        Self {
            stream,
            frame: Vec::with_capacity(FRAME),
            fd: None,
        }
    }

    /// The socket (to wait on, or to answer from another thread with [`answer`]).
    pub fn stream(&self) -> &UnixStream {
        &self.stream
    }

    /// Takes what is there. `Ok(None)`: no whole frame yet; an error: the channel is over.
    fn take(&mut self) -> io::Result<Option<(String, Option<OwnedFd>)>> {
        let mut buffer = [0u8; FRAME];
        let room = FRAME - self.frame.len();
        let got = match recv_with_fds(self.stream.as_fd(), &mut buffer[..room], 1) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Ok(None),
            got => got?,
        };
        if got.bytes == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        // a descriptor comes with the first byte of its frame, one at most
        let late = !self.frame.is_empty() && !got.fds.is_empty();
        if got.truncated || late {
            return Err(malformed());
        }
        self.frame.extend_from_slice(&buffer[..got.bytes]);
        self.fd = self.fd.take().or(got.fds.into_iter().next());
        if self.frame.len() < FRAME {
            return Ok(None);
        }
        let end = self.frame.iter().position(|b| *b == 0).unwrap_or(FRAME);
        let clean = self.frame[end..].iter().all(|b| *b == 0);
        let text = String::from_utf8(self.frame[..end].to_vec()).map_err(|_| malformed())?;
        self.frame.clear();
        if !clean || text.chars().any(char::is_control) {
            return Err(malformed());
        }
        Ok(Some((text, self.fd.take())))
    }

    /// The bridge's side: asks.
    pub fn ask(&self, ask: &Ask, fd: Option<BorrowedFd<'_>>) -> io::Result<()> {
        send(&self.stream, &ask.text(), fd)
    }

    /// The launcher's side: the next question, if a whole one is there.
    pub fn next_ask(&mut self) -> io::Result<Option<(Ask, Option<OwnedFd>)>> {
        let Some((text, fd)) = self.take()? else {
            return Ok(None);
        };
        let ask = Ask::parse(&text).ok_or_else(malformed)?;
        // only a save shows a descriptor, and always one
        if fd.is_some() != matches!(ask, Ask::Begin { .. }) {
            return Err(malformed());
        }
        Ok(Some((ask, fd)))
    }

    /// The bridge's side: the next answer, if a whole one is there.
    pub fn next_answer(&mut self) -> io::Result<Option<(u32, Answer, Option<OwnedFd>)>> {
        let Some((text, fd)) = self.take()? else {
            return Ok(None);
        };
        let (id, answer) = Answer::parse(&text).ok_or_else(malformed)?;
        Ok(Some((id, answer, fd)))
    }
}

/// The launcher's side: answers question `id` on `stream`.
pub fn answer(
    stream: &UnixStream,
    id: u32,
    answer: &Answer,
    fd: Option<BorrowedFd<'_>>,
) -> io::Result<()> {
    send(stream, &answer.text(id), fd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn pair() -> (Channel, Channel) {
        let (a, b) = UnixStream::pair().unwrap();
        (Channel::new(a), Channel::new(b))
    }

    #[test]
    fn questions_and_answers_arrive_whole_with_their_descriptor() {
        let (cell, mut launcher) = pair();
        let null = std::fs::File::open("/dev/null").unwrap();
        let save = Ask::Pick {
            id: 1,
            purpose: Purpose::Save,
            name: "تقرير مالي.txt".into(),
        };
        cell.ask(&save, None).unwrap();
        cell.ask(&Ask::Begin { id: 2 }, Some(null.as_fd())).unwrap();
        let end = Ask::End {
            id: 3,
            ticket: 9,
            keep: true,
        };
        cell.ask(&end, None).unwrap();
        let kept = Ask::Kept { id: 4 };
        cell.ask(&kept, None).unwrap();
        let (got, fd) = launcher.next_ask().unwrap().unwrap();
        assert!(got == save && fd.is_none());
        let (got, fd) = launcher.next_ask().unwrap().unwrap();
        assert!(got.id() == 2 && fd.is_some());
        assert_eq!(launcher.next_ask().unwrap().unwrap().0, end);
        assert_eq!(launcher.next_ask().unwrap().unwrap().0, kept);
        let mut cell = cell;
        let chosen = Answer::Chosen {
            name: "a b.txt".into(),
        };
        answer(launcher.stream(), 1, &chosen, Some(null.as_fd())).unwrap();
        let (id, got, fd) = cell.next_answer().unwrap().unwrap();
        assert!(id == 1 && got == chosen && fd.is_some());
        drop(launcher);
        assert!(cell.next_answer().is_err(), "the end is seen");
    }

    #[test]
    fn anything_odd_ends_the_channel() {
        let null = std::fs::File::open("/dev/null").unwrap();
        for text in [
            "1 pick folder ",
            "1 pick save ../x",
            "1 pick save .hidden",
            "1 pick edit name",
            "1 end 4 2",
            "1 kept Brief.txt",
            "x begin",
            "1 install a",
            "",
        ] {
            let (cell, mut launcher) = pair();
            send(cell.stream(), text, None).unwrap();
            assert!(launcher.next_ask().is_err(), "{text}");
        }
        let (cell, mut launcher) = pair();
        // a descriptor nobody asked for, and a save without one
        send(cell.stream(), "1 pick edit ", Some(null.as_fd())).unwrap();
        assert!(launcher.next_ask().is_err());
        let (cell, mut launcher) = pair();
        cell.ask(&Ask::Begin { id: 1 }, None).unwrap();
        assert!(launcher.next_ask().is_err());
        let (cell, mut launcher) = pair();
        let mut dirty = [b'x'; FRAME];
        dirty[5] = 0;
        cell.stream().write_all(&dirty).unwrap();
        assert!(launcher.next_ask().is_err());
    }

    #[test]
    fn a_peer_that_reads_nothing_never_holds_the_launcher_up() {
        let (_cell, launcher) = pair();
        launcher.stream().set_nonblocking(true).unwrap();
        let full =
            (0..100_000).any(|n| answer(launcher.stream(), n, &Answer::Refused, None).is_err());
        assert!(full);
    }
}
