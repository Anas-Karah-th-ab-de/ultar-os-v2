//! # ultar-apart – hostile input read in a process apart
//!
//! Some files ask for more work than anybody waits for (a drawing with a thousand blurs), some
//! break their reader, and in the shipped programs nothing catches that. A thread can neither be
//! stopped nor be kept apart. So the app (or a service) starts **its own program** once more as a
//! helper ([`Helper::start`]), hands it bytes and gets bytes back ([`Helper::ask`]):
//!
//! * The helper gives up its rights before it reads a byte ([`serve`]): no new privileges, no
//!   right of the Ultar kernel, the system call filter (and no program is started), a bounded
//!   address space, no new files. It has one descriptor, the socket to the app, and an empty
//!   environment. When memory runs out, it goes before the app does.
//! * A question has a time and an answer a size. What takes longer, is larger or breaks off
//!   ends the helper; the app's own memory and thread are never at risk ([`Lost`]).
//! * The person can go on at any moment: `stop` is asked ten times a second, and the helper is
//!   ended at once. It also ends itself – when the app is gone, and when a question takes
//!   longer than it may, whoever still waits for it.
//! * A photo has a hundred megabytes of pixels: file and pixels lie in memory both share, and
//!   each file gets a helper of its own ([`Readers`]). Small ones that come one after the other
//!   go to one helper that stays ([`Warm`]).
//!
//! Wire, both ways: a length (four bytes, the lowest first) and so many bytes.

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod helper;
mod once;
pub mod picture;
mod serve;
#[cfg(feature = "testkit")]
pub mod testkit;
mod warm;

pub use helper::{Helper, Lost};
pub use once::{serve_once, Reader, Readers, Rooms};
pub use serve::{serve, serve_sharing, Limits, Shared};
pub use ultar_sys::memory::{Kept, Room};
pub use warm::{Origin, Warm};

use std::io::{self, Read, Write};

/// Writes one message.
fn put(to: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    let long = u32::try_from(bytes.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
    to.write_all(&long.to_le_bytes())?;
    to.write_all(bytes)?;
    to.flush()
}

/// Reads one message of at most `most` bytes. What is announced is taken only as it arrives:
/// a length alone reserves nothing.
fn take(from: &mut impl Read, most: usize) -> io::Result<Vec<u8>> {
    let mut long = [0; 4];
    from.read_exact(&mut long)?;
    let long = u32::from_le_bytes(long) as usize;
    if long > most {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    from.take(long as u64).read_to_end(&mut bytes)?;
    if bytes.len() == long {
        Ok(bytes)
    } else {
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_goes_over_whole_and_a_wrong_one_is_refused() {
        let mut wire = Vec::new();
        put(&mut wire, b"drawing").unwrap();
        put(&mut wire, b"").unwrap();
        let mut from = wire.as_slice();
        assert_eq!(take(&mut from, 7).unwrap(), b"drawing");
        assert_eq!(take(&mut from, 7).unwrap(), b"");
        assert!(take(&mut from, 7).is_err(), "nothing more");
        // longer than allowed, and cut off
        assert!(take(&mut wire.as_slice(), 6).is_err());
        assert!(take(&mut &wire[..9], 7).is_err());
        assert!(take(&mut [255u8; 4].as_slice(), usize::MAX).is_err());
    }
}
