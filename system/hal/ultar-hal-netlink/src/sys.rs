//! The only `unsafe` code of the crate: two socket options rustix does not
//! offer (netlink group membership, binding to a device), the TUN ioctl and
//! the link-layer (`AF_PACKET`) socket for EAPOL on kernels before 4.17.
//! Each call passes a pointer to a local, fixed-size, initialised buffer and
//! its exact length; the kernel copies from or into it and keeps nothing.
#![allow(unsafe_code)]

use rustix::io::Errno;
use std::os::fd::{AsRawFd, BorrowedFd};

/// `SOL_NETLINK`.
const SOL_NETLINK: libc::c_int = 270;
/// `NETLINK_ADD_MEMBERSHIP`.
const NETLINK_ADD_MEMBERSHIP: libc::c_int = 1;
/// `TUNSETIFF` (`_IOW('T', 202, int)`).
const TUNSETIFF: libc::c_ulong = 0x4004_54ca;
/// Length of an interface name with its NUL.
pub const IFNAMSIZ: usize = 16;

fn last() -> Errno {
    Errno::from_raw_os_error(
        std::io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or(libc::EIO),
    )
}

/// Joins netlink multicast group `group`.
pub fn add_membership(fd: BorrowedFd<'_>, group: u32) -> Result<(), Errno> {
    let value: u32 = group;
    // SAFETY: `value` is a live local u32; the length passed is exactly its
    // size; the kernel only reads it during the call.
    let r = unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            SOL_NETLINK,
            NETLINK_ADD_MEMBERSHIP,
            (&value as *const u32).cast(),
            std::mem::size_of::<u32>() as libc::socklen_t,
        )
    };
    if r == 0 {
        Ok(())
    } else {
        Err(last())
    }
}

/// Binds a socket to one interface (`SO_BINDTODEVICE`).
pub fn bind_to_device(fd: BorrowedFd<'_>, name: &str) -> Result<(), Errno> {
    let mut buf = [0u8; IFNAMSIZ];
    if name.is_empty() || name.len() >= IFNAMSIZ || name.as_bytes().contains(&0) {
        return Err(Errno::INVAL);
    }
    buf[..name.len()].copy_from_slice(name.as_bytes());
    // SAFETY: `buf` is a live local array of IFNAMSIZ bytes, NUL-terminated
    // (checked above); the length passed is the name with its NUL.
    let r = unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_BINDTODEVICE,
            buf.as_ptr().cast(),
            (name.len() + 1) as libc::socklen_t,
        )
    };
    if r == 0 {
        Ok(())
    } else {
        Err(last())
    }
}

/// `struct ifreq` as `TUNSETIFF` reads and writes it: the name and the
/// flags, padded to the kernel's 40 bytes.
#[repr(C)]
struct IfReq {
    name: [u8; IFNAMSIZ],
    flags: libc::c_short,
    pad: [u8; 22],
}

/// Attaches an opened `/dev/net/tun` to interface `name` (empty: the kernel
/// picks one) with `flags`; returns the interface name.
pub fn tun_set_iff(fd: BorrowedFd<'_>, name: &str, flags: i16) -> Result<String, Errno> {
    if name.len() >= IFNAMSIZ || name.as_bytes().contains(&0) {
        return Err(Errno::INVAL);
    }
    let mut req = IfReq {
        name: [0; IFNAMSIZ],
        flags,
        pad: [0; 22],
    };
    req.name[..name.len()].copy_from_slice(name.as_bytes());
    // SAFETY: `req` is a live, fully initialised local of the size the
    // kernel expects for TUNSETIFF (40 bytes); the kernel reads it and
    // writes the chosen name back into it during the call only.
    let r = unsafe { libc::ioctl(fd.as_raw_fd(), TUNSETIFF as _, &mut req as *mut IfReq) };
    if r != 0 {
        return Err(last());
    }
    let end = req.name.iter().position(|b| *b == 0).unwrap_or(IFNAMSIZ);
    String::from_utf8(req.name[..end].to_vec()).map_err(|_| Errno::INVAL)
}

/// `ETH_P_PAE` in network byte order, as `AF_PACKET` wants the protocol.
fn pae_be() -> u16 {
    0x888e_u16.to_be()
}

/// A `sockaddr_ll` for interface `ifindex`, EAPOL, to `mac` (zero: any).
fn link_addr(ifindex: u32, mac: [u8; 6]) -> libc::sockaddr_ll {
    let mut addr = libc::sockaddr_ll {
        sll_family: libc::AF_PACKET as u16,
        sll_protocol: pae_be(),
        sll_ifindex: ifindex as i32,
        sll_hatype: 0,
        sll_pkttype: 0,
        sll_halen: 6,
        sll_addr: [0; 8],
    };
    addr.sll_addr[..6].copy_from_slice(&mac);
    addr
}

/// A non-blocking `AF_PACKET` datagram socket for EAPOL (`ETH_P_PAE`) bound to `ifindex`:
/// the kernel adds and removes the Ethernet header.
pub fn pae_socket(ifindex: u32) -> Result<std::os::fd::OwnedFd, Errno> {
    use std::os::fd::FromRawFd;
    // SAFETY: plain system call with integer arguments; a new descriptor is owned below.
    let fd = unsafe {
        libc::socket(
            libc::AF_PACKET,
            libc::SOCK_DGRAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
            i32::from(pae_be()),
        )
    };
    if fd < 0 {
        return Err(last());
    }
    // SAFETY: `fd` was just returned by socket() and is owned by nothing else.
    let owned = unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) };
    let addr = link_addr(ifindex, [0; 6]);
    // SAFETY: `addr` is a live, initialised sockaddr_ll; its exact size is passed.
    let r = unsafe {
        libc::bind(
            owned.as_raw_fd(),
            &addr as *const libc::sockaddr_ll as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t,
        )
    };
    if r != 0 {
        return Err(last());
    }
    Ok(owned)
}

/// Sends `frame` (the EAPOL body, without Ethernet header) to `to` on `ifindex`.
pub fn pae_send(fd: BorrowedFd<'_>, ifindex: u32, to: [u8; 6], frame: &[u8]) -> Result<(), Errno> {
    let addr = link_addr(ifindex, to);
    // SAFETY: `frame` and `addr` are live for the call; their exact lengths are passed.
    let r = unsafe {
        libc::sendto(
            fd.as_raw_fd(),
            frame.as_ptr().cast(),
            frame.len(),
            0,
            &addr as *const libc::sockaddr_ll as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t,
        )
    };
    if r < 0 {
        return Err(last());
    }
    Ok(())
}

/// Receives one waiting EAPOL frame into `buf`: its length and the sender's address
/// (`None`: nothing waiting).
pub fn pae_recv(fd: BorrowedFd<'_>, buf: &mut [u8]) -> Result<Option<(usize, [u8; 6])>, Errno> {
    let mut addr = link_addr(0, [0; 6]);
    let mut len = std::mem::size_of::<libc::sockaddr_ll>() as libc::socklen_t;
    // SAFETY: `buf` and `addr` are live, writable locals; their exact sizes are passed and
    // the kernel writes at most that much.
    let r = unsafe {
        libc::recvfrom(
            fd.as_raw_fd(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            0,
            &mut addr as *mut libc::sockaddr_ll as *mut libc::sockaddr,
            &mut len,
        )
    };
    if r < 0 {
        let e = last();
        return if e == Errno::AGAIN { Ok(None) } else { Err(e) };
    }
    let mut from = [0u8; 6];
    from.copy_from_slice(&addr.sll_addr[..6]);
    Ok(Some((r as usize, from)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eapol_link_address_names_interface_protocol_and_peer() {
        let a = link_addr(7, [1, 2, 3, 4, 5, 6]);
        assert_eq!(a.sll_family, libc::AF_PACKET as u16);
        assert_eq!(a.sll_protocol.to_ne_bytes(), [0x88, 0x8e]);
        assert_eq!((a.sll_ifindex, a.sll_halen), (7, 6));
        assert_eq!(a.sll_addr, [1, 2, 3, 4, 5, 6, 0, 0]);
    }
    use std::os::fd::AsFd;

    #[test]
    fn sizes_and_refusals() {
        assert_eq!(std::mem::size_of::<IfReq>(), 40);
        let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        assert_eq!(bind_to_device(s.as_fd(), ""), Err(Errno::INVAL));
        assert_eq!(
            bind_to_device(s.as_fd(), &"x".repeat(16)),
            Err(Errno::INVAL)
        );
        assert_eq!(
            tun_set_iff(s.as_fd(), &"x".repeat(16), 1),
            Err(Errno::INVAL)
        );
        // Not a TUN device: the kernel refuses.
        assert!(tun_set_iff(s.as_fd(), "t0", 1).is_err());
        // Not a netlink socket.
        assert!(add_membership(s.as_fd(), 1).is_err());
    }
}
