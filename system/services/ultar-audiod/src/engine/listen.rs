//! One socket of the engine and who it lets in.

use super::{Engine, Holder, Members, Rights, Uid, MAX_CONNS, NO_UID};
use crate::conn::{Conn, Phase};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_service::peercred::peer_credentials;

/// How often the engine looks at its sockets although nobody knocked ([`Engine::knock`]).
const DOORS: Duration = Duration::from_millis(50);

/// A bound socket: the identity of whoever connects, and how the peer is recognised.
pub(super) struct Lis {
    pub(super) listener: UnixListener,
    pub(super) identity: String,
    pub(super) rights: Rights,
    pub(super) uid: Uid,
    pub(super) app: Option<String>,
    pub(super) profile: Option<(String, Members)>,
    pub(super) mic: Option<Members>,
}

fn holds(members: &Members, uid: u32) -> bool {
    members
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains(&uid)
}

impl Lis {
    /// Whether the peer with user id `peer` is this socket's identity.
    pub(super) fn admits(&self, peer: u32) -> bool {
        match &self.profile {
            Some((_, members)) => holds(members, peer),
            None => {
                let want = self.uid.load(Ordering::Relaxed);
                want != NO_UID && peer == want
            }
        }
    }

    /// The connection of the admitted peer `peer`. On a profile's socket the microphone is
    /// a matter of the one app: it records only while the person allows exactly this app.
    pub(super) fn conn(&self, id: u64, peer: u32, sock: UnixStream, now: Instant) -> Conn {
        let mut rights = self.rights;
        let mic = self.mic.clone().map(|m| (peer, m));
        if let Some((peer, members)) = &mic {
            rights.capture = holds(members, *peer);
        }
        let mut conn = Conn::new(id, self.identity.clone(), rights, sock, now);
        conn.mic = mic;
        // the app behind it: the socket's own app, or on a profile's socket the peer's user
        conn.holder = match (&self.app, &self.profile) {
            (Some(app), _) => Some(Holder::App(app.clone())),
            (None, Some(_)) => Some(Holder::Uid(peer)),
            (None, None) => None,
        };
        conn
    }
}

impl Engine {
    /// A program is at one of the sockets: the next step lets it in.
    pub fn knock(&mut self) {
        self.doors = None;
    }

    /// Lets in who is at a socket. Not at every step: that was half of all the engine asked the
    /// kernel for, and the threads of a program take turns there (N-166).
    pub(super) fn accept(&mut self, now: Instant) {
        if self.doors.is_some_and(|t| now < t) {
            return;
        }
        self.doors = Some(now + DOORS);
        for l in &self.listeners {
            while let Ok((sock, _)) = l.listener.accept() {
                // who is on the other end is what the kernel recorded at connect; a
                // kernel that does not say refuses everybody (fail closed)
                let peer = peer_credentials(&sock).ok().map(|c| c.uid);
                let Some(peer) = peer.filter(|u| l.admits(*u)) else {
                    self.stats.wrong_peer += 1;
                    continue;
                };
                if self.conns.len() >= MAX_CONNS || sock.set_nonblocking(true).is_err() {
                    continue;
                }
                let id = self.next_id;
                self.next_id += 1;
                self.conns.push(l.conn(id, peer, sock, now));
            }
        }
    }

    /// The sockets once more, to be watched for programs that want in.
    pub fn doors(&self) -> Vec<UnixListener> {
        let doors = self.listeners.iter().map(|l| l.listener.try_clone());
        doors.filter_map(Result::ok).collect()
    }

    /// The profiles whose apps record only with the person's word; the service keeps the
    /// members (the user ids of the allowed apps) current.
    pub fn mic_slots(&self) -> Vec<(String, Members)> {
        let with = |l: &Lis| Some((l.profile.as_ref()?.0.clone(), l.mic.clone()?));
        self.listeners.iter().filter_map(with).collect()
    }

    /// The system apps that record only with the person's word (`app.<id>.mic` in the bus
    /// policy, `audio.prepare_mic`): their id, their user id and who of them may record now.
    pub fn app_mic_slots(&self) -> Vec<(String, Uid, Members)> {
        let with = |l: &Lis| {
            if l.profile.is_some() {
                return None;
            }
            Some((l.app.clone()?, l.uid.clone(), l.mic.clone()?))
        };
        self.listeners.iter().filter_map(with).collect()
    }

    /// Ends the recording of every app whose microphone the person took back, and with the
    /// master switch off of everybody who only records.
    pub(super) fn end_revoked(&mut self) {
        let off = self.echo.mic_off;
        for c in &mut self.conns {
            let revoked = matches!(&c.mic, Some((peer, m)) if !holds(m, *peer));
            let revoked = revoked || (off && !c.voice);
            if revoked && c.records() {
                if c.voice {
                    self.outs.mix_of(&mut self.mix, c.id).end(c.id);
                }
                c.phase = Phase::Closing;
            }
        }
    }
}
