//! Kernel device events (`NETLINK_KOBJECT_UEVENT`, Linux and the Ultar
//! kernel): the compositor rescans its input devices when an input or USB
//! device comes or goes, and its displays when a display device (`graphics`,
//! `drm`) comes, goes or changes.

use crate::GfxError;
use rustix::net::netlink::{self, SocketAddrNetlink};
use rustix::net::{bind, recv, socket_with, AddressFamily, RecvFlags, SocketFlags, SocketType};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

/// Largest uevent message read (the rest of a longer one is dropped).
const MESSAGE: usize = 8192;

/// A subscription to kernel device events.
#[derive(Debug)]
pub struct UeventSocket {
    fd: OwnedFd,
}

/// What one event says, as far as input is concerned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uevent {
    /// `add`, `remove`, `bind`, `unbind`, `change`.
    pub action: String,
    /// `SUBSYSTEM=` value.
    pub subsystem: String,
}

impl Uevent {
    /// Parses `ACTION@DEVPATH\0KEY=VALUE\0…`; `None` for anything else
    /// (libudev messages start with `libudev\0` and are ignored).
    pub fn parse(message: &[u8]) -> Option<Uevent> {
        let mut parts = message.split(|&b| b == 0).filter(|p| !p.is_empty());
        let head = std::str::from_utf8(parts.next()?).ok()?;
        let (action, _) = head.split_once('@')?;
        let mut subsystem = String::new();
        for part in parts {
            if let Some(v) = part.strip_prefix(b"SUBSYSTEM=") {
                subsystem = String::from_utf8_lossy(v).into_owned();
            }
        }
        Some(Uevent {
            action: action.to_owned(),
            subsystem,
        })
    }

    /// True if input devices may have changed (input nodes, USB devices).
    /// `change` of an input node: `ultar-devd-seat` gave it to the seat after
    /// its `add` (an earlier open may have been refused), so it is tried again.
    pub fn concerns_input(&self) -> bool {
        let action = self.action.as_str();
        matches!(self.subsystem.as_str(), "input" | "usb" | "hid")
            && (matches!(action, "add" | "remove" | "bind" | "unbind")
                || (action == "change" && self.subsystem == "input"))
    }
}

impl Uevent {
    /// True for display devices: a framebuffer (`graphics`, e.g. the Ultar
    /// kernel's `fb1` of a monitor plugged in) or a DRM connector.
    pub fn concerns_display(&self) -> bool {
        matches!(self.subsystem.as_str(), "graphics" | "drm")
    }
}

/// What the events read at once concerned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Input devices (or events were lost).
    pub input: bool,
    /// Displays (or events were lost).
    pub display: bool,
}

impl UeventSocket {
    /// Subscribes (non-blocking). Fails where the kernel has no uevents.
    pub fn open() -> Result<UeventSocket, GfxError> {
        let flags = SocketFlags::CLOEXEC | SocketFlags::NONBLOCK;
        let fd = socket_with(
            AddressFamily::NETLINK,
            SocketType::DGRAM,
            flags,
            Some(netlink::KOBJECT_UEVENT),
        )?;
        bind(&fd, &SocketAddrNetlink::new(0, 1))?;
        Ok(UeventSocket { fd })
    }

    /// The descriptor for the caller's `poll` loop.
    pub fn fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }

    /// Reads every pending event; true if any concerned input devices or
    /// events were lost (`ENOBUFS`). Display events are dropped: callers
    /// that care use [`UeventSocket::changes`].
    pub fn input_changed(&self) -> bool {
        self.changes().input
    }

    /// Reads every pending event and says what they concerned (both when
    /// events were lost, `ENOBUFS`: the caller rescans everything).
    pub fn changes(&self) -> Changes {
        let mut buf = vec![0u8; MESSAGE];
        let mut c = Changes::default();
        for _ in 0..256 {
            match recv(&self.fd, &mut buf, RecvFlags::DONTWAIT) {
                Ok((n, _)) if n > 0 => {
                    let n = n.min(buf.len());
                    if let Some(e) = Uevent::parse(&buf[..n]) {
                        c.input |= e.concerns_input();
                        c.display |= e.concerns_display();
                    }
                }
                Err(rustix::io::Errno::NOBUFS) => {
                    return Changes {
                        input: true,
                        display: true,
                    };
                }
                _ => break,
            }
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_parsed() {
        let m = b"add@/devices/pci0000:00/usb1/1-1\0ACTION=add\0DEVPATH=/devices/x\0SUBSYSTEM=usb\0SEQNUM=4\0";
        let e = Uevent::parse(m).unwrap();
        assert_eq!(e.action, "add");
        assert_eq!(e.subsystem, "usb");
        assert!(e.concerns_input());
        let pci = Uevent::parse(b"change@/devices/p\0SUBSYSTEM=pci\0").unwrap();
        assert!(!pci.concerns_input());
        assert!(Uevent::parse(b"libudev\0\xfe\xed").is_none());
        assert!(Uevent::parse(b"").is_none());
        let input =
            Uevent::parse(b"remove@/devices/virtual/input/input9/event5\0SUBSYSTEM=input\0")
                .unwrap();
        assert!(input.concerns_input());
        let seat =
            Uevent::parse(b"change@/devices/x/input/input3/event2\0SUBSYSTEM=input\0").unwrap();
        assert!(
            seat.concerns_input(),
            "a node given to the seat is tried again"
        );
        let usb = Uevent::parse(b"change@/devices/x/usb1\0SUBSYSTEM=usb\0").unwrap();
        assert!(!usb.concerns_input());
        assert!(!usb.concerns_display());
        let fb =
            Uevent::parse(b"add@/devices/virtual/graphics/fb1\0SUBSYSTEM=graphics\0").unwrap();
        assert!(fb.concerns_display());
        assert!(!fb.concerns_input());
        // Opening may be refused in a sandbox; when it works nothing is pending.
        if let Ok(s) = UeventSocket::open() {
            let _ = s.fd();
            let _ = s.input_changed();
        }
    }
}
