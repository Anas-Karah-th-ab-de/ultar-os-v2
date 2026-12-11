//! IPv4 set-up of a network interface through the classic socket ioctls (`SIOCSIFADDR`,
//! `SIOCSIFNETMASK`, `SIOCSIFFLAGS`, `SIOCADDRT`/`SIOCDELRT`) – the way the A30's Wi-Fi and
//! mobile data services configure a link without rtnetlink.
//!
//! `struct ifreq` is a local 40-byte buffer (64-bit layout); `struct rtentry` is `libc`'s, its
//! only pointer `rt_dev` points to a local NUL-terminated copy of the interface name that
//! outlives the call.
#![allow(unsafe_code)]

use rustix::io::Errno;
use rustix::ioctl::{ioctl, Opcode, Updater};
use rustix::net::{AddressFamily, SocketFlags, SocketType};
use std::ffi::CString;
use std::io;
use std::net::Ipv4Addr;
use std::os::fd::{AsRawFd, OwnedFd};

#[cfg(target_pointer_width = "64")]
const IFREQ_SIZE: usize = 40;
/// `struct ifreq` on 32-bit targets: the name and a 16-byte union.
#[cfg(target_pointer_width = "32")]
const IFREQ_SIZE: usize = 32;
const IFNAMSIZ: usize = 16;
const SIOCGIFFLAGS: Opcode = 0x8913;
const SIOCSIFFLAGS: Opcode = 0x8914;
const SIOCSIFADDR: Opcode = 0x8916;
const SIOCSIFNETMASK: Opcode = 0x891c;

/// `IFF_UP`.
pub const IFF_UP: u16 = 0x1;
/// `IFF_RUNNING`.
pub const IFF_RUNNING: u16 = 0x40;

fn socket() -> io::Result<OwnedFd> {
    Ok(rustix::net::socket_with(
        AddressFamily::INET,
        SocketType::DGRAM,
        SocketFlags::CLOEXEC,
        None,
    )?)
}

fn ifreq(name: &str) -> io::Result<[u8; IFREQ_SIZE]> {
    if name.is_empty() || name.len() >= IFNAMSIZ || name.contains('\0') {
        return Err(io::Error::from(Errno::INVAL));
    }
    let mut req = [0u8; IFREQ_SIZE];
    req[..name.len()].copy_from_slice(name.as_bytes());
    Ok(req)
}

/// A `struct sockaddr_in` for `ip` (port 0) as 16 bytes.
fn sockaddr_in(ip: Ipv4Addr) -> [u8; 16] {
    let mut sa = [0u8; 16];
    sa[..2].copy_from_slice(&(libc::AF_INET as u16).to_ne_bytes());
    sa[4..8].copy_from_slice(&ip.octets());
    sa
}

fn ifreq_call<const OP: Opcode>(sock: &OwnedFd, req: &mut [u8; IFREQ_SIZE]) -> io::Result<()> {
    // SAFETY: every request of this module takes a `struct ifreq` (40 bytes on 64-bit targets)
    // by pointer; `req` is a local buffer of exactly that size, borrowed for the call, and the
    // members used (flags, address) hold no pointer.
    unsafe { ioctl(sock, Updater::<OP, [u8; IFREQ_SIZE]>::new(req)) }?;
    Ok(())
}

/// Sets the flags in `set` and clears those in `clear` on interface `name`, keeping the others.
pub fn change_flags(name: &str, set: u16, clear: u16) -> io::Result<()> {
    let sock = socket()?;
    let mut req = ifreq(name)?;
    ifreq_call::<SIOCGIFFLAGS>(&sock, &mut req)?;
    let now = u16::from_ne_bytes([req[IFNAMSIZ], req[IFNAMSIZ + 1]]);
    let new = (now | set) & !clear;
    req[IFNAMSIZ..IFNAMSIZ + 2].copy_from_slice(&new.to_ne_bytes());
    ifreq_call::<SIOCSIFFLAGS>(&sock, &mut req)
}

/// Gives interface `name` the IPv4 address `ip` (`SIOCSIFADDR`).
pub fn set_address(name: &str, ip: Ipv4Addr) -> io::Result<()> {
    let mut req = ifreq(name)?;
    req[IFNAMSIZ..IFNAMSIZ + 16].copy_from_slice(&sockaddr_in(ip));
    ifreq_call::<SIOCSIFADDR>(&socket()?, &mut req)
}

/// Sets the IPv4 netmask of interface `name` (`SIOCSIFNETMASK`).
pub fn set_netmask(name: &str, mask: Ipv4Addr) -> io::Result<()> {
    let mut req = ifreq(name)?;
    req[IFNAMSIZ..IFNAMSIZ + 16].copy_from_slice(&sockaddr_in(mask));
    ifreq_call::<SIOCSIFNETMASK>(&socket()?, &mut req)
}

fn sockaddr(ip: Ipv4Addr) -> libc::sockaddr {
    let raw = sockaddr_in(ip);
    let mut sa = libc::sockaddr {
        sa_family: 0,
        sa_data: [0; 14],
    };
    sa.sa_family = libc::AF_INET as libc::sa_family_t;
    for (d, s) in sa.sa_data.iter_mut().zip(&raw[2..]) {
        *d = *s as libc::c_char;
    }
    sa
}

fn route_call(request: libc::Ioctl, name: &str, gateway: Option<Ipv4Addr>) -> io::Result<()> {
    if name.is_empty() || name.len() >= IFNAMSIZ {
        return Err(io::Error::from(Errno::INVAL));
    }
    let dev = CString::new(name).map_err(|_| io::Error::from(Errno::INVAL))?;
    let sock = socket()?;
    // SAFETY: `rtentry` is plain old data (integers, socket addresses, two pointers) for
    // which all-zero bytes are a valid value (null pointers, zero numbers).
    let mut rt: libc::rtentry = unsafe { std::mem::zeroed() };
    rt.rt_dst = sockaddr(Ipv4Addr::UNSPECIFIED);
    rt.rt_genmask = sockaddr(Ipv4Addr::UNSPECIFIED);
    rt.rt_gateway = sockaddr(gateway.unwrap_or(Ipv4Addr::UNSPECIFIED));
    let via_gateway = if gateway.is_some() {
        libc::RTF_GATEWAY
    } else {
        0
    };
    rt.rt_flags = libc::RTF_UP | via_gateway;
    rt.rt_dev = dev.as_ptr().cast_mut();
    // SAFETY: SIOCADDRT/SIOCDELRT read a `struct rtentry` (`libc`'s definition, the kernel
    // layout) from the local `rt`; the kernel follows only `rt_dev`, which points to `dev`, a
    // NUL-terminated name that lives until the end of this function.
    let r = unsafe { libc::ioctl(sock.as_raw_fd(), request, &rt) };
    if r < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Adds the default route of interface `name` through `gateway` (`SIOCADDRT`).
pub fn add_default_route(name: &str, gateway: Ipv4Addr) -> io::Result<()> {
    route_call(libc::SIOCADDRT, name, Some(gateway))
}

/// Deletes the default route of interface `name` without a gateway named (`SIOCDELRT`).
pub fn delete_default_route(name: &str) -> io::Result<()> {
    route_call(libc::SIOCDELRT, name, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_route_structure_has_the_kernel_layout() {
        // `unsigned long` and the pointers are 8 bytes on 64-bit targets, 4 on 32-bit ones.
        #[cfg(target_pointer_width = "64")]
        let (size, flags, dev) = (120, 56, 88);
        #[cfg(target_pointer_width = "32")]
        let (size, flags, dev) = (84, 52, 68);
        assert_eq!(std::mem::size_of::<libc::rtentry>(), size);
        assert_eq!(std::mem::offset_of!(libc::rtentry, rt_flags), flags);
        assert_eq!(std::mem::offset_of!(libc::rtentry, rt_dev), dev);
    }

    #[test]
    fn a_socket_address_is_family_port_and_address() {
        let sa = sockaddr_in(Ipv4Addr::new(192, 168, 1, 7));
        assert_eq!(u16::from_ne_bytes([sa[0], sa[1]]), libc::AF_INET as u16);
        assert_eq!(&sa[2..8], &[0, 0, 192, 168, 1, 7]);
        let s = sockaddr(Ipv4Addr::new(10, 0, 0, 1));
        assert_eq!(s.sa_data[2..6], [10, 0, 0, 1]);
    }

    #[test]
    fn bad_names_and_missing_interfaces_fail() {
        assert!(set_address("", Ipv4Addr::LOCALHOST).is_err());
        assert!(set_netmask("x".repeat(16).as_str(), Ipv4Addr::LOCALHOST).is_err());
        assert!(change_flags("nonexistent-if0", IFF_UP, 0).is_err());
        assert!(add_default_route("bad\0name", Ipv4Addr::LOCALHOST).is_err());
        assert!(add_default_route("", Ipv4Addr::LOCALHOST).is_err());
        // without the network right (or without the interface) the kernel refuses
        assert!(add_default_route("nonexistent-if0", Ipv4Addr::new(10, 9, 8, 7)).is_err());
        assert!(delete_default_route("nonexistent-if0").is_err());
    }
}
