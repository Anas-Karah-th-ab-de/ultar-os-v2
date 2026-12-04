//! Open descriptors that travel with a frame (`SCM_RIGHTS`).
//!
//! The descriptors of a frame leave with its first byte and arrive with the
//! read that takes that byte. Frames are read header first and never beyond
//! their own end, so whatever arrives while one frame is read belongs to
//! that frame. Every received descriptor is close-on-exec and owned: what
//! nobody takes is closed when it is dropped – after a refusal, an error or
//! a frame that was only read in part.

use crate::error::BusError;
use crate::wire::{read_envelope, Envelope, MAX_FDS};
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use ultar_sys::fdpass::{recv_with_fds, send_with_fds};

/// The descriptors of one envelope (at most [`MAX_FDS`]).
pub(crate) type Fds = Vec<OwnedFd>;

/// Reads the bytes of one frame and keeps the descriptors that come along.
struct FrameReader<'a> {
    stream: &'a UnixStream,
    fds: Fds,
    /// More descriptors arrived than one envelope may carry.
    excess: bool,
}

impl Read for FrameReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let room = MAX_FDS.saturating_sub(self.fds.len());
        let got = recv_with_fds(self.stream.as_fd(), buf, room)?;
        self.excess |= got.truncated;
        self.fds.extend(got.fds);
        Ok(got.bytes)
    }
}

/// Reads one envelope and the descriptors that came with it. Their number
/// must be the one the envelope announces ([`Envelope::fd_count`]);
/// otherwise all of them are closed and the read fails.
pub(crate) fn read_envelope_fds(
    stream: &UnixStream,
    max_frame: u32,
) -> Result<(Envelope, Fds), BusError> {
    let mut reader = FrameReader {
        stream,
        fds: Fds::new(),
        excess: false,
    };
    let envelope = read_envelope(&mut reader, max_frame)?;
    if reader.excess || envelope.fd_count() > MAX_FDS {
        return Err(BusError::TooManyDescriptors);
    }
    if envelope.fd_count() != reader.fds.len() {
        return Err(BusError::Malformed);
    }
    Ok((envelope, reader.fds))
}

/// Starts a frame: sends as much of it as the kernel takes at once, with
/// `fds` beside its first byte, and returns that number of bytes. After an
/// error nothing of the frame is on the wire – the kernel refuses some
/// descriptors (the Ultar kernel: listening sockets), and that must not
/// cost the sender its connection.
pub(crate) fn send_frame_head(
    stream: &UnixStream,
    frame: &[u8],
    fds: &[BorrowedFd<'_>],
) -> io::Result<usize> {
    loop {
        match send_with_fds(stream.as_fd(), frame, fds) {
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            outcome => return outcome,
        }
    }
}

/// Writes one complete frame; `fds` leave with its first byte and stay open
/// in the caller.
pub(crate) fn write_frame_fds(
    mut stream: &UnixStream,
    frame: &[u8],
    fds: &[BorrowedFd<'_>],
) -> io::Result<()> {
    let sent = match fds {
        [] => 0,
        fds => send_frame_head(stream, frame, fds)?,
    };
    stream.write_all(&frame[sent..])
}

/// Borrows owned descriptors for [`write_frame_fds`].
pub(crate) fn borrowed(fds: &[OwnedFd]) -> Vec<BorrowedFd<'_>> {
    fds.iter().map(AsFd::as_fd).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{Kind, DEFAULT_MAX_FRAME};
    use std::fs::File;

    fn request(count: usize) -> Vec<u8> {
        let mut envelope = Envelope::new(Kind::Request, 1).with_target("files");
        envelope.set_fd_count(count);
        envelope.to_frame(DEFAULT_MAX_FRAME).unwrap()
    }

    fn null() -> File {
        File::open("/dev/null").unwrap()
    }

    #[test]
    fn descriptors_arrive_with_their_frame_only() {
        let (a, b) = UnixStream::pair().unwrap();
        let file = null();
        write_frame_fds(&a, &request(0), &[]).unwrap();
        write_frame_fds(&a, &request(2), &[file.as_fd(), file.as_fd()]).unwrap();
        write_frame_fds(&a, &request(0), &[]).unwrap();
        for expected in [0, 2, 0] {
            let (envelope, fds) = read_envelope_fds(&b, DEFAULT_MAX_FRAME).unwrap();
            assert_eq!((envelope.fd_count(), fds.len()), (expected, expected));
        }
    }

    #[test]
    fn a_wrong_announcement_fails_and_too_many_are_refused() {
        let (a, b) = UnixStream::pair().unwrap();
        let file = null();
        write_frame_fds(&a, &request(1), &[]).unwrap();
        assert!(matches!(
            read_envelope_fds(&b, DEFAULT_MAX_FRAME),
            Err(BusError::Malformed)
        ));
        write_frame_fds(&a, &request(0), &[file.as_fd()]).unwrap();
        assert!(matches!(
            read_envelope_fds(&b, DEFAULT_MAX_FRAME),
            Err(BusError::Malformed)
        ));
        write_frame_fds(&a, &request(5), &[file.as_fd(); 5]).unwrap();
        assert!(matches!(
            read_envelope_fds(&b, DEFAULT_MAX_FRAME),
            Err(BusError::TooManyDescriptors)
        ));
    }
}
