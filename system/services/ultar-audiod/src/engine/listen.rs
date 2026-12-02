//! One socket of the engine and who it lets in.

use super::{Members, Rights, Uid, NO_UID};
use std::os::unix::net::UnixListener;
use std::sync::atomic::Ordering;

/// A bound socket: the identity of whoever connects, and how the peer is recognised.
pub(super) struct Lis {
    pub(super) listener: UnixListener,
    pub(super) identity: String,
    pub(super) rights: Rights,
    pub(super) uid: Uid,
    pub(super) app: Option<String>,
    pub(super) profile: Option<(String, Members)>,
}

impl Lis {
    /// Whether the peer with user id `peer` is this socket's identity.
    pub(super) fn admits(&self, peer: u32) -> bool {
        match &self.profile {
            Some((_, members)) => members
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .contains(&peer),
            None => {
                let want = self.uid.load(Ordering::Relaxed);
                want != NO_UID && peer == want
            }
        }
    }
}
