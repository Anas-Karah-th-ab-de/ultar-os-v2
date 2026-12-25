//! Room for what arrived and waits for the service. One thread serves every device and may be busy
//! for seconds; what arrives meanwhile is kept in memory, and anybody in the local network can
//! send faster than that.

use std::sync::{Arc, Condvar, Mutex, PoisonError};

/// Bytes that wait at most, of all channels together (the service has 48 MiB, `mesh.toml`).
/// Behind them nothing more is read: the rest waits in the network, at the device that sends it.
pub const ROOM: usize = 16 << 20;
/// What a waiting frame takes besides its bytes.
const EACH: usize = 1024;

/// The room of all channels.
#[derive(Clone, Default)]
pub(crate) struct Room(Arc<(Mutex<usize>, Condvar)>);

/// The seat of one waiting frame; free again when it is dropped.
pub struct Seat {
    room: Room,
    size: usize,
}

impl Room {
    /// A seat for a frame of `bytes`, as soon as there is room for it.
    pub(crate) fn seat(&self, bytes: usize) -> Seat {
        let (room, size) = (self.clone(), bytes + EACH);
        let (taken, freed) = &*self.0;
        let guard = taken.lock().unwrap_or_else(PoisonError::into_inner);
        let fits = freed.wait_while(guard, |taken| *taken + size > ROOM);
        *fits.unwrap_or_else(PoisonError::into_inner) += size;
        Seat { room, size }
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let (taken, freed) = &*self.room.0;
        *taken.lock().unwrap_or_else(PoisonError::into_inner) -= self.size;
        freed.notify_all();
    }
}
