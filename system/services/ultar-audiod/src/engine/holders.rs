//! Which apps hold a stream: the engine's part of `audio.streams` (the launcher does not
//! hold an app that plays or records).

use super::{Engine, Event};
use crate::conn::Phase;

/// The app behind a connection, as far as the engine knows it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Holder {
    /// The app with this launcher id (its socket is the one app's own).
    App(String),
    /// The app that runs as this user (a profile's socket, shared by the apps from other
    /// systems: the kernel's peer credentials tell them apart, the service knows the names).
    Uid(u32),
}

impl Engine {
    /// Tells the service which apps have an open stream, when that set changed. A program
    /// that is no app (a system service) is not named.
    pub(super) fn publish_streams(&mut self) {
        let open = |phase: &Phase| matches!(phase, Phase::Open(_));
        let mut holders: Vec<Holder> = self
            .conns
            .iter()
            .filter(|c| open(&c.phase))
            .filter_map(|c| c.holder.clone())
            .collect();
        holders.sort();
        holders.dedup();
        if holders != self.echo.streams_now {
            self.echo.streams_now.clone_from(&holders);
            self.events.push(Event::Streams(holders));
        }
    }
}
