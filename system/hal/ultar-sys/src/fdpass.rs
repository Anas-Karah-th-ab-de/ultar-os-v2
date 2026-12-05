//! Open descriptors that travel with bytes over a connected Unix socket
//! (`SCM_RIGHTS`), as the system bus hands them from one program to another.
//!
//! The descriptors of one [`send_with_fds`] travel with the first byte the
//! kernel accepted. The receiver gets them as new, close-on-exec descriptors
//! from the [`recv_with_fds`] that reads that byte. Nothing stays open by
//! accident: what the caller does not keep is closed when the returned
//! `OwnedFd`s are dropped, and what does not fit is closed by the kernel
//! (`MSG_CTRUNC`) or here.

use rustix::net::{
    recvmsg, sendmsg, RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags,
    SendAncillaryBuffer, SendAncillaryMessage, SendFlags,
};
use std::io::{self, IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{BorrowedFd, OwnedFd};

/// Most descriptors one message carries here (room of the control buffers).
pub const MAX_FDS: usize = 8;

/// Result of one [`recv_with_fds`].
#[derive(Debug, Default)]
pub struct Received {
    /// Bytes placed in the buffer (0 = the peer closed the connection).
    pub bytes: usize,
    /// Descriptors that came with these bytes, close-on-exec.
    pub fds: Vec<OwnedFd>,
    /// The peer sent more descriptors than were taken; the rest is closed.
    pub truncated: bool,
}

/// Sends `bytes` on the connected Unix socket `socket` with the descriptors
/// `fds` attached (at most [`MAX_FDS`]); they stay open in the caller.
/// Returns the number of bytes the kernel accepted. The descriptors travel
/// with the first of them, so a caller that gets a short count sends the
/// rest without descriptors. Blocks like a write; never raises `SIGPIPE`.
pub fn send_with_fds(
    socket: BorrowedFd<'_>,
    bytes: &[u8],
    fds: &[BorrowedFd<'_>],
) -> io::Result<usize> {
    let mut space = [MaybeUninit::<u8>::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    let fits = fds.len() <= MAX_FDS
        && (fds.is_empty() || control.push(SendAncillaryMessage::ScmRights(fds)));
    if !fits {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let iov = [IoSlice::new(bytes)];
    Ok(sendmsg(socket, &iov, &mut control, SendFlags::NOSIGNAL)?)
}

/// Reads into `buf` like a read and takes at most `limit` of the
/// descriptors that came with the bytes; any further ones are closed and
/// reported as [`Received::truncated`].
pub fn recv_with_fds(socket: BorrowedFd<'_>, buf: &mut [u8], limit: usize) -> io::Result<Received> {
    let mut space = [MaybeUninit::<u8>::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let mut iov = [IoSliceMut::new(buf)];
    let message = recvmsg(socket, &mut iov, &mut control, RecvFlags::CMSG_CLOEXEC)?;
    let mut received = Received {
        bytes: message.bytes,
        fds: Vec::new(),
        truncated: message.flags.contains(ReturnFlags::CTRUNC),
    };
    for item in control.drain() {
        if let RecvAncillaryMessage::ScmRights(fds) = item {
            for fd in fds {
                if received.fds.len() < limit {
                    received.fds.push(fd);
                } else {
                    received.truncated = true;
                }
            }
        }
    }
    Ok(received)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::{Read, Seek, Write};
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;

    fn temp_file(tag: &str, content: &[u8]) -> File {
        let path = std::env::temp_dir().join(format!("ultar-sys-fd-{}-{tag}", std::process::id()));
        let mut file = File::options()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        file.write_all(content).unwrap();
        file.rewind().unwrap();
        file
    }

    #[test]
    fn a_file_travels_with_the_bytes() {
        let (a, b) = UnixStream::pair().unwrap();
        let file = temp_file("travel", b"content of the file");
        let sent = send_with_fds(a.as_fd(), b"hello", &[file.as_fd()]).unwrap();
        assert_eq!(sent, 5);
        let mut buf = [0u8; 16];
        let got = recv_with_fds(b.as_fd(), &mut buf, MAX_FDS).unwrap();
        assert_eq!(&buf[..got.bytes], b"hello");
        assert!(!got.truncated);
        assert_eq!(got.fds.len(), 1);
        let mut text = String::new();
        File::from(got.fds.into_iter().next().unwrap())
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "content of the file");
    }

    #[test]
    fn plain_bytes_carry_nothing_and_a_closed_peer_reads_zero() {
        let (mut a, b) = UnixStream::pair().unwrap();
        a.write_all(b"xy").unwrap();
        let mut buf = [0u8; 8];
        let got = recv_with_fds(b.as_fd(), &mut buf, MAX_FDS).unwrap();
        assert_eq!((got.bytes, got.fds.len(), got.truncated), (2, 0, false));
        assert_eq!(send_with_fds(a.as_fd(), b"z", &[]).unwrap(), 1);
        assert_eq!(recv_with_fds(b.as_fd(), &mut buf, 0).unwrap().bytes, 1);
        drop(a);
        assert_eq!(
            recv_with_fds(b.as_fd(), &mut buf, MAX_FDS).unwrap().bytes,
            0
        );
    }

    #[test]
    fn descriptors_beyond_the_limit_are_closed_and_reported() {
        let (a, b) = UnixStream::pair().unwrap();
        let file = temp_file("limit", b"x");
        let five = [file.as_fd(); 5];
        send_with_fds(a.as_fd(), b"m", &five).unwrap();
        let mut buf = [0u8; 4];
        let got = recv_with_fds(b.as_fd(), &mut buf, 4).unwrap();
        assert_eq!((got.bytes, got.fds.len(), got.truncated), (1, 4, true));
        let nine = [file.as_fd(); MAX_FDS + 1];
        let err = send_with_fds(a.as_fd(), b"m", &nine).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }
}
