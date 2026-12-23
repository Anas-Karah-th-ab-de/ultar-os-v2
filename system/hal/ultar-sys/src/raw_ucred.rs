//! The answer to `SO_PEERCRED` (part of `raw.rs`, without `unsafe`).

use crate::Errno;

/// Credentials of the process on the other end of a Unix socket.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ucred {
    /// Process id.
    pub pid: u32,
    /// Effective user id at `connect` time.
    pub uid: u32,
    /// Effective group id at `connect` time.
    pub gid: u32,
}

/// Judges the kernel's answer to `SO_PEERCRED`: twelve bytes, and a user id that is not the
/// "nobody" of a socket that is not connected. A process id of 0 is a real answer (the peer
/// lives in another pid namespace), not a sign of a missing option.
pub(super) fn parse_ucred(cred: [u32; 3], len: u32) -> Result<Ucred, Errno> {
    if len != 12 || cred[1] == u32::MAX {
        return Err(Errno::ENOPROTOOPT);
    }
    Ok(Ucred {
        pid: cred[0],
        uid: cred[1],
        gid: cred[2],
    })
}
