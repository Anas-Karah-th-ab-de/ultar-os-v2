//! Memory that one program fills and another one reads in place: a file of hostile content on its
//! way to the process that reads it, the pixels on their way back. Nothing is copied, and what
//! was once lent out never changes: before anybody looks at the bytes the memory is closed for
//! writing, for good and for everybody who holds a descriptor of it.

use crate::raw::Mapped;
use rustix::fs::{fcntl_add_seals, memfd_create, MemfdFlags, SealFlags};
use std::fs::File;
use std::io;
use std::ops::Deref;
use std::os::fd::{AsFd, BorrowedFd};

/// Memory to be filled through its descriptor. Its size stays: a program that got it cannot take
/// more than that.
#[derive(Debug)]
pub struct Room(File);

impl Room {
    /// Room for `most` bytes. Only what is written takes memory; the rest reads as zero.
    pub fn new(most: u64) -> io::Result<Room> {
        let flags = MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING;
        let file = File::from(memfd_create("ultar-room", flags)?);
        file.set_len(most)?;
        fcntl_add_seals(&file, SealFlags::SHRINK | SealFlags::GROW)?;
        Ok(Room(file))
    }

    /// The memory as a file, to be written from its beginning on.
    pub fn file(&self) -> &File {
        &self.0
    }

    /// Closes it for writing and shows its first `long` bytes.
    pub fn keep(self, long: usize) -> io::Result<Kept> {
        Kept::of(self.0.as_fd(), long)
    }
}

/// Bytes of a [`Room`] that never change any more. They are there until this is dropped, whoever
/// filled them.
#[derive(Debug)]
pub struct Kept(Option<Mapped>);

impl Kept {
    /// The first `long` bytes of the [`Room`] under the descriptor `fd`, which is closed for
    /// writing now if it was not. An error: it is none, or not so large.
    pub fn of(fd: BorrowedFd<'_>, long: usize) -> io::Result<Kept> {
        if long == 0 {
            return Ok(Kept(None));
        }
        let mapped = Mapped::seal(fd, long)?;
        Ok(Kept(Some(mapped)))
    }
}

impl Deref for Kept {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.0.as_ref().map_or(&[], Mapped::bytes)
    }
}

impl AsRef<[u8]> for Kept {
    fn as_ref(&self) -> &[u8] {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::fs::ftruncate;
    use std::io::Write;

    #[test]
    fn what_is_kept_can_be_read_by_all_and_changed_by_nobody() {
        let room = Room::new(1 << 20).unwrap();
        let mut other = room.file().try_clone().unwrap();
        room.file().write_all(b"pixels").unwrap();
        let kept = Kept::of(other.as_fd(), 8).unwrap();
        assert_eq!(&*kept, b"pixels\0\0", "what nobody wrote is zero");
        // the one who filled it holds a descriptor, but can do nothing with it any more
        assert!(other.write_all(b"other").is_err());
        for size in [0, 2 << 20] {
            assert!(ftruncate(&other, size).is_err(), "{size}");
        }
        let again = room.keep(1 << 20).unwrap();
        assert_eq!((again.len(), &again[..6]), (1 << 20, &b"pixels"[..]));
        drop(other);
        let seen = std::thread::spawn(move || kept.to_vec()).join();
        assert_eq!(seen.unwrap(), again[..8]);
    }

    #[test]
    fn a_room_neither_grows_nor_shows_more_than_it_has() {
        let room = Room::new(100).unwrap();
        assert!(room.file().write_all(&[1; 101]).is_err());
        assert!(Kept::of(room.file().as_fd(), 101).is_err());
        assert_eq!(room.keep(0).unwrap().len(), 0);
        // no memory of this kind: a file of the disk, a memory file that cannot be closed
        let null = File::open("/dev/null").unwrap();
        assert!(Kept::of(null.as_fd(), 1).is_err());
        let open = File::from(memfd_create("t", MemfdFlags::CLOEXEC).unwrap());
        open.set_len(10).unwrap();
        assert!(Kept::of(open.as_fd(), 1).is_err());
    }
}
