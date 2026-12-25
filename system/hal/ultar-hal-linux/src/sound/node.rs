//! The sound node of the Ultar kernel (`/dev/ultar/pcm`, `pcm-usb<N>`): where its running streams
//! are. The samples themselves go through `read(2)` and `write(2)` on the same descriptor.
#![allow(unsafe_code)]

use rustix::ioctl::{ioctl, Getter, Opcode};
use std::os::fd::AsFd;

/// Where the Ultar kernel says what the monitor calls itself (line `ton-bild=<name>`).
pub const DISPLAY_STATE: &str = "/proc/ultar/anzeige";

/// `PCM_POSITION` of the kernel's `svcdev/pcm.rs`: four `u64`.
pub const POSITION: Opcode = 0x5550_5001;

/// Where the sound of an open node is, in frames since it was opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    /// The place the next frame written gets; silence the driver put in between counts.
    pub written: u64,
    /// Played by the card, which goes on with silence while nobody writes.
    pub played: u64,
    /// Recorded by the card.
    pub recorded: u64,
    /// Taken by reads, and lost because they came too late.
    pub read: u64,
}

/// Asks the node. `ENOTTY`: not such a node (or an older kernel); `EAGAIN`: the card's driver
/// process has not said it yet; `ENODEV`: the card left.
pub fn position(fd: impl AsFd) -> rustix::io::Result<Position> {
    // SAFETY: the kernel writes exactly four `u64` for this request; the output is that array.
    let [written, played, recorded, read] =
        unsafe { ioctl(&fd, Getter::<POSITION, [u64; 4]>::new()) }?;
    Ok(Position {
        written,
        played,
        recorded,
        read,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_regular_file_has_no_position() {
        let path = std::env::temp_dir().join(format!("hal-pcmnode-{}", std::process::id()));
        std::fs::write(&path, b"").unwrap();
        let file = std::fs::File::open(&path).unwrap();
        assert_eq!(position(&file), Err(rustix::io::Errno::NOTTY));
        let _ = std::fs::remove_file(&path);
    }
}
