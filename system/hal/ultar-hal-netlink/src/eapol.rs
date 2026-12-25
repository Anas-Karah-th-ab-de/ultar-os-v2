//! EAPOL frames on a cable (802.1X): a packet socket for this one type of frame, bound to one
//! interface. It needs the network right; the Ultar kernel gives out no packet socket for any other
//! type (`kernel/ultar-kern/src/socket/eapol.rs`).

use crate::{sys, NetError};
use rustix::net::{RecvFlags, SendFlags};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

/// The type of the frames.
pub const ETHERTYPE: u16 = 0x888e;
/// The group address the device of the other end of the cable listens to and no bridge passes on.
pub const NEAREST: [u8; 6] = [0x01, 0x80, 0xc2, 0, 0, 3];
/// Bytes of the Ethernet header.
const HEADER: usize = 14;

/// The socket of one interface.
#[derive(Debug)]
pub struct EapolSocket {
    socket: OwnedFd,
}

impl EapolSocket {
    /// Opens the socket on interface number `ifindex` (non-blocking).
    pub fn open(ifindex: u32) -> Result<EapolSocket, NetError> {
        let protocol = std::num::NonZeroU32::new(u32::from(ETHERTYPE.to_be()))
            .map(rustix::net::Protocol::from_raw);
        let socket = rustix::net::socket_with(
            rustix::net::AddressFamily::PACKET,
            rustix::net::SocketType::RAW,
            rustix::net::SocketFlags::CLOEXEC | rustix::net::SocketFlags::NONBLOCK,
            protocol,
        )?;
        sys::bind_to_link(socket.as_fd(), ifindex, ETHERTYPE)?;
        Ok(EapolSocket { socket })
    }

    /// Sends the EAPOL frame `eapol` to the other end of the cable (`from`: the card's address).
    pub fn send(&self, from: [u8; 6], eapol: &[u8]) -> Result<(), NetError> {
        let mut f = Vec::with_capacity(HEADER + eapol.len());
        f.extend_from_slice(&NEAREST);
        f.extend_from_slice(&from);
        f.extend_from_slice(&ETHERTYPE.to_be_bytes());
        f.extend_from_slice(eapol);
        rustix::net::send(&self.socket, &f, SendFlags::empty())?;
        Ok(())
    }

    /// Takes one waiting EAPOL frame, without its Ethernet header (`None`: none waiting). Frames of
    /// this device itself, which Linux shows too, are left out.
    pub fn recv(&self, from: [u8; 6]) -> Result<Option<Vec<u8>>, NetError> {
        let mut buf = [0u8; 1600];
        loop {
            match rustix::net::recv(&self.socket, &mut buf, RecvFlags::DONTWAIT) {
                Ok((n, _)) if n < HEADER || buf[6..12] == from => {}
                Ok((n, _)) => return Ok(Some(buf[HEADER..n].to_vec())),
                Err(rustix::io::Errno::AGAIN) => return Ok(None),
                Err(e) => return Err(e.into()),
            }
        }
    }
}

impl AsFd for EapolSocket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.socket.as_fd()
    }
}
