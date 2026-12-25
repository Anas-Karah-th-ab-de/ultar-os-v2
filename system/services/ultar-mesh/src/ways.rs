//! The ways to a device – the local network, the relay –: which of two channels stays, whose turn
//! it is to open one, when a device moves back from the relay into the local network, and how a way
//! that went without a word is noticed.

use crate::net::ANNOUNCE_EVERY;
use crate::node::Node;
use crate::secure::Sender;
use std::collections::BTreeMap;
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// A channel younger than this may be the twin of a new one: both devices dialed at once, or one
/// met the other in the local network and at the relay at once. One that has stood longer stands at
/// this end only when the other device opens a new one: it restarted, or its network went.
const TWIN: Duration = Duration::from_secs(3);
/// How long the device with the larger id leaves the dial to the other one.
pub const OVERDUE: Duration = Duration::from_secs(8);
/// How often a device that is met through the relay is tried in the local network it is heard in.
const CLOSER_EVERY: Duration = Duration::from_secs(30);
/// Devices remembered at most: anybody in the local network can announce ids.
const MANY: usize = 256;
/// After this long without a word the kernel asks the other end of a channel whether it is there –
/// and this device sends a word of its own (`Runtime::tick`),
pub const QUIET: Duration = Duration::from_secs(15);
/// so often,
const ASK_EVERY: Duration = Duration::from_secs(5);
/// and gives the channel up when nothing answered for this long in all.
pub const GONE: Duration = Duration::from_secs(30);
/// Longest that nothing at all of what is sent over a channel is taken; then it ends. The one
/// thread that serves every device waits for it.
const STUCK: Duration = Duration::from_secs(5);
/// Devices this one is not paired with that have a channel at most: each takes a thread here, and
/// anybody in the local network can be as many devices as it likes.
pub const STRANGERS: usize = 32;
/// Frames such a device may send within [`STRANGE_TIME`]; pairing takes four. The one thread that
/// serves every device answers each of them.
pub const STRANGE_FRAMES: u32 = 64;
const STRANGE_TIME: Duration = Duration::from_secs(10);

/// An open channel to a device.
pub(crate) struct Open {
    /// Its number.
    pub(crate) link: u64,
    /// Sends frames.
    pub(crate) sender: Sender,
    /// What decides between it and another one.
    pub(crate) facts: Facts,
    /// How much arrived over it lately.
    pub(crate) heard: Heard,
}

/// How many frames arrived over a channel lately.
#[derive(Default)]
pub(crate) struct Heard {
    since: Option<Instant>,
    frames: u32,
}

impl Heard {
    /// One more at `now`; whether these are more than a device may send this one is not paired
    /// with.
    pub(crate) fn too_many(&mut self, now: Instant) -> bool {
        let over = |since: Instant| now.saturating_duration_since(since) >= STRANGE_TIME;
        if self.since.is_none_or(over) {
            (self.since, self.frames) = (Some(now), 0);
        }
        self.frames += 1;
        self.frames > STRANGE_FRAMES
    }
}

/// What decides which of two channels to the same device stays.
#[derive(Clone, Copy)]
pub(crate) struct Facts {
    /// This device opened it.
    pub(crate) mine: bool,
    /// It runs through the relay.
    pub(crate) relayed: bool,
    /// Its handshake hash, the same at both ends.
    pub(crate) hash: [u8; 32],
    /// Since when it stands.
    pub(crate) since: Instant,
}

impl Facts {
    /// Whether this channel stays although `new` to the same device opened (`smaller`: this device
    /// has the smaller id). Both devices come to the same answer, whichever they saw first – else
    /// each might close another one and none is left.
    pub(crate) fn stays(&self, new: &Facts, smaller: bool) -> bool {
        let twins = new.since.saturating_duration_since(self.since) < TWIN;
        if !twins || self.relayed != new.relayed {
            // the local network goes before the relay
            return twins && new.relayed;
        }
        if self.mine == new.mine {
            return self.hash < new.hash;
        }
        self.mine == smaller
    }
}

/// Whose turn it is to dial.
#[derive(Default)]
pub(crate) struct Turns {
    /// The devices that are there without a channel, by way (`true`: the relay) and id: since when
    /// this device waits for their dial, and when they were there last.
    waiting: BTreeMap<(bool, String), (Instant, Instant)>,
    /// When a device met through the relay was tried in the local network last.
    closer: BTreeMap<String, Instant>,
}

impl Turns {
    /// Whether the device `own` dials `other` now, which is there (`relayed`: at the relay) and has
    /// no channel with it. The one with the smaller id does, so that two devices open one channel.
    /// When that one has not for [`OVERDUE`] – it takes a channel for open that is none any more –
    /// the other one does.
    pub(crate) fn mine(&mut self, own: &str, other: &str, relayed: bool, now: Instant) -> bool {
        if own <= other {
            return own != other;
        }
        let gone = |seen: Instant| now.saturating_duration_since(seen) > 3 * ANNOUNCE_EVERY;
        let key = (relayed, other.to_owned());
        if self.waiting.len() >= MANY && !self.waiting.contains_key(&key) {
            self.waiting.retain(|_, (_, seen)| !gone(*seen));
            if self.waiting.len() >= MANY {
                return false;
            }
        }
        let (since, seen) = self.waiting.entry(key).or_insert((now, now));
        if gone(*seen) {
            *since = now;
        }
        *seen = now;
        let due = now.saturating_duration_since(*since) >= OVERDUE;
        if due {
            *since = now;
        }
        due
    }

    /// Whether `other`, met through the relay and heard in the local network, is tried there now.
    pub(crate) fn closer(&mut self, other: &str, now: Instant) -> bool {
        let last = self.closer.get(other);
        if last.is_some_and(|at| now.saturating_duration_since(*at) < CLOSER_EVERY) {
            return false;
        }
        if self.closer.len() >= MANY {
            self.closer.clear();
        }
        self.closer.insert(other.to_owned(), now);
        true
    }

    /// A channel to `other` opened: nobody is waited for.
    pub(crate) fn linked(&mut self, other: &str) {
        self.waiting.retain(|(_, id), _| id != other);
    }
}

/// A device whose power or network goes says no goodbye, and a connection nobody writes to would
/// stand for ever: the kernel asks for itself and ends the connection after [`GONE`]. Ultar's own
/// kernel takes these wishes and does nothing (`ultar-kern/src/sockopt.rs`); there the word this
/// device sends every [`QUIET`] stays unanswered, and the kernel gives up a good minute later.
pub(crate) fn notice_loss(stream: &TcpStream) {
    use rustix::net::sockopt;
    let _ = sockopt::set_socket_keepalive(stream, true);
    let _ = sockopt::set_tcp_keepidle(stream, QUIET);
    let _ = sockopt::set_tcp_keepintvl(stream, ASK_EVERY);
    let _ = sockopt::set_tcp_keepcnt(stream, 3);
    let _ = sockopt::set_tcp_user_timeout(stream, 30_000);
    // (this one Ultar's kernel acts on as well)
    let _ = stream.set_write_timeout(Some(STUCK));
}

impl Node {
    /// Whether something runs with `peer` that ends with its channel: a file on its way or offered,
    /// a remote view (or the question for one), a call, sound played there.
    pub(crate) fn busy_with(&self, peer: &str) -> bool {
        let watches = self.views.viewing.as_ref().map(|v| v.peer.as_str());
        let watched = self.views.served.as_ref().map(|s| s.peer.as_str());
        watches == Some(peer)
            || watched == Some(peer)
            || self.offers.with(peer)
            || self.calls.with(peer)
            || self.calls.media.with(peer)
    }

    /// `peer` has a channel, and this device is not paired with it.
    pub(crate) fn is_stranger(&self, peer: &str) -> bool {
        let link = self.links.get(peer);
        link.is_some_and(|l| !self.trust.knows(peer, &l.key))
    }

    /// Whether the device `peer` with this key gets no channel: it is a stranger, and
    /// [`STRANGERS`] are here already.
    pub(crate) fn crowded(&self, peer: &str, key: &[u8]) -> bool {
        let here = self.links.keys().filter(|id| self.is_stranger(id)).count();
        here >= STRANGERS && !self.links.contains_key(peer) && !self.trust.knows(peer, key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A channel seen `after` milliseconds: opened by this device, through the relay, its hash.
    fn seen(at: Instant, after: u64, mine: bool, relayed: bool, hash: u8) -> Facts {
        Facts {
            mine,
            relayed,
            hash: [hash; 32],
            since: at + Duration::from_millis(after),
        }
    }

    /// The hash of the channel that is left when `first` and then `second` opened.
    fn left(first: Facts, second: Facts, smaller: bool) -> u8 {
        let stays = first.stays(&second, smaller);
        (if stays { first } else { second }).hash[0]
    }

    /// Two channels that opened at once: the devices `a` (the smaller id) and `b` see them in any
    /// order and keep the same one.
    #[test]
    fn two_channels_at_once_leave_the_same_one_at_both_ends() {
        let at = Instant::now();
        for (one_by_a, two_by_a) in [(true, true), (true, false), (false, true), (false, false)] {
            for (one_relayed, two_relayed) in
                [(false, false), (false, true), (true, false), (true, true)]
            {
                let one = |mine, after| seen(at, after, mine, one_relayed, 1);
                let two = |mine, after| seen(at, after, mine, two_relayed, 2);
                let at_a = [
                    left(one(one_by_a, 0), two(two_by_a, 400), true),
                    left(two(two_by_a, 0), one(one_by_a, 400), true),
                ];
                let at_b = [
                    left(one(!one_by_a, 0), two(!two_by_a, 400), false),
                    left(two(!two_by_a, 0), one(!one_by_a, 400), false),
                ];
                let kept = [at_a, at_b].concat();
                assert!(kept.iter().all(|k| *k == kept[0]), "{kept:?}");
                if one_relayed != two_relayed {
                    let direct = if one_relayed { 2 } else { 1 };
                    assert_eq!(kept[0], direct, "the local network goes first");
                }
            }
        }
    }

    /// The other device opens a new channel although one stands here for a minute: it has none any
    /// more, whoever opened the old one and whatever way it ran.
    #[test]
    fn a_channel_that_stands_at_this_end_only_gives_way() {
        let at = Instant::now();
        for (mine, relayed, smaller) in [
            (true, false, true),
            (true, true, true),
            (false, false, false),
            (false, true, false),
        ] {
            let old = seen(at, 0, mine, relayed, 1);
            for by_relay in [false, true] {
                let new = seen(at, 60_000, !mine, by_relay, 2);
                assert_eq!(left(old, new, smaller), 2);
            }
        }
    }

    #[test]
    fn the_larger_id_dials_when_the_smaller_one_does_not() {
        let (at, mut turns) = (Instant::now(), Turns::default());
        let after = |s: u64| at + Duration::from_secs(s);
        assert!(turns.mine("a", "b", false, at), "the smaller id at once");
        assert!(!turns.mine("a", "a", false, after(60)), "never itself");
        // heard every two seconds: after eight, and after eight more
        let dialed: Vec<u64> = (0..=18)
            .step_by(2)
            .filter(|s| turns.mine("b", "a", false, after(*s)))
            .collect();
        assert_eq!(dialed, [8, 16]);
        // the relay is waited for by itself
        assert!(!turns.mine("b", "a", true, after(18)));
        // away for a while, and back: it has its eight seconds again
        assert!(!turns.mine("b", "a", false, after(60)));
        assert!(!turns.mine("b", "a", false, after(62)));
        // a channel opened: nobody is waited for
        turns.linked("a");
        assert!(turns.waiting.is_empty());
    }

    #[test]
    fn a_flood_of_ids_is_not_remembered_for_ever() {
        let (at, mut turns) = (Instant::now(), Turns::default());
        for n in 0..2 * MANY {
            let _ = turns.mine("z", &format!("a{n}"), false, at);
            let _ = turns.closer(&format!("a{n}"), at);
        }
        assert!(turns.waiting.len() <= MANY && turns.closer.len() <= MANY);
        let later = at + Duration::from_secs(60);
        assert!(!turns.mine("z", "b", false, later));
        assert_eq!(turns.waiting.len(), 1, "who is gone makes room");
    }

    #[test]
    fn the_local_network_is_tried_every_half_minute() {
        let (at, mut turns) = (Instant::now(), Turns::default());
        assert!(turns.closer("b", at));
        assert!(!turns.closer("b", at + Duration::from_secs(29)));
        assert!(turns.closer("b", at + Duration::from_secs(30)));
    }

    #[test]
    fn the_kernel_gives_a_silent_connection_up_after_half_a_minute() {
        use rustix::net::sockopt;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        notice_loss(&stream);
        assert!(sockopt::socket_keepalive(&stream).unwrap());
        let idle = sockopt::tcp_keepidle(&stream).unwrap();
        let every = sockopt::tcp_keepintvl(&stream).unwrap();
        let times = sockopt::tcp_keepcnt(&stream).unwrap();
        assert_eq!(idle + every * times, GONE);
        let stuck = sockopt::tcp_user_timeout(&stream).unwrap();
        assert_eq!(Duration::from_millis(stuck.into()), GONE);
        assert_eq!(stream.write_timeout().unwrap(), Some(STUCK));
    }
}
