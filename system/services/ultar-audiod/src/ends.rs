//! The two ends of the built-in card where it has a socket beside its speakers and its microphone
//! (OFFEN-PLAN 4.25): `card0` and `card0-buchse`, each with a volume of its own. The card's driver
//! follows what is plugged in; it uses the other end when somebody chooses that
//! (`/dev/ultar/pcm-weg`), until something is plugged in or pulled out. What was chosen before that
//! is over then, here as well. Calls and apps are given the card, whichever end is in use.
//!
//! [`Follower`]: what decides where the sound goes is looked at more often while something plays –
//! what is plugged in, and whether a monitor plays, which comes and goes with its picture.

use crate::cards::{NodeCard, Nodes, BUILT_IN_NODE, DISPLAY_NODE};
use crate::nodecards::BUILT_IN;
use crate::service::{AudioService, TICK};
use std::fs::OpenOptions;
use std::io::Write;
use std::time::{Duration, Instant};
use ultar_bus::messages::audio::{card_of, AudioOutcome};
use ultar_hal_linux::sound::node::{Described, Ends};
use ultar_svckit::Bus;

/// The kernel's switch between the ends, beside the card's node: two letters, for what plays and
/// for what hears.
const SWITCH: &str = "pcm-weg";
/// Longest time the card's driver may take to follow a choice, and how often it is looked at.
const PATIENCE: Duration = Duration::from_millis(500);
const LOOK: Duration = Duration::from_millis(5);
/// How often the sound server looks where the sound goes while there is something to play: a volume
/// that was right for the speakers is not for the ears, and music goes on where somebody hears it.
const FOLLOW: Duration = Duration::from_millis(100);

/// What is to play and what to hear: ids; empty: what is plugged in decides, `None`: as it is.
type Wish<'a> = [Option<&'a str>; 2];

/// Whether the side `ends` is as `id` wants it. A side without a socket has no choice.
fn follows(ends: &Ends, id: Option<&str>) -> bool {
    let wanted = match id {
        _ if ends.fixed.is_empty() => return true,
        None => return true,
        Some("") => ends.plugged.map_or((true, true), |p| (!p, p)),
        Some(id) => (card_of(id) == id, card_of(id) != id),
    };
    ends.used == wanted
}

/// The ends of the built-in card, out and in.
fn ends(said: &[Described]) -> [Ends; 2] {
    let card = said.iter().find(|d| d.node == BUILT_IN_NODE);
    card.map(|d| d.ends.clone()).unwrap_or_default()
}

impl Nodes {
    /// Tells the card's driver; `false`: there is no such switch.
    fn tell(&self, wish: Wish<'_>) -> bool {
        let letters = wish.map(|id| match id {
            None => b'-',
            Some("") => b'0',
            Some(id) if card_of(id) == id => b'1',
            Some(_) => b'2',
        });
        let switch = self.default_node().with_file_name(SWITCH);
        let open = OpenOptions::new().write(true).open(switch);
        open.and_then(|mut f| f.write_all(&letters)).is_ok()
    }

    /// The built-in card plays and hears as `wish` says from now on. `false`: it does not.
    fn turn(&self, wish: Wish<'_>) -> bool {
        let done = || {
            let ends = ends(&self.described());
            ends.iter().zip(wish).all(|(e, id)| follows(e, id))
        };
        if done() {
            return true;
        }
        let until = Instant::now() + PATIENCE;
        self.tell(wish)
            && loop {
                match done() {
                    true => break true,
                    false if Instant::now() >= until => break false,
                    false => std::thread::sleep(LOOK),
                }
            }
    }
}

/// The end of the same card that is in use instead of the one `id` names (`side`: 0 plays, 1
/// hears).
pub(crate) fn in_use(cards: &[NodeCard], id: &str, side: usize) -> String {
    let same = |c: &&NodeCard| card_of(&c.id) == card_of(id) && c.used[side];
    cards.iter().find(same).map_or(id, |c| &c.id).to_owned()
}

/// Looks on the sound server's own thread whether the sound belongs elsewhere than before.
pub(crate) struct Follower {
    nodes: Nodes,
    /// The ends of the built-in card, and whether a monitor plays.
    seen: Option<([Ends; 2], bool)>,
    next: Instant,
}

impl Follower {
    pub(crate) fn new(nodes: Nodes) -> Self {
        Self {
            nodes,
            seen: None,
            next: Instant::now(),
        }
    }

    /// Something was plugged in or pulled out since the last look, or a monitor came or went.
    pub(crate) fn moved(&mut self, now: Instant) -> bool {
        if now < self.next {
            return false;
        }
        let said = self.nodes.described();
        let monitor = said.iter().any(|d| d.node == DISPLAY_NODE);
        let seen = (ends(&said), monitor);
        // (what can tell nothing of all that is asked again in case something else took its place)
        let tells = |e: &Ends| !e.fixed.is_empty() || e.empty.is_some();
        let soon = monitor || seen.0.iter().any(tells);
        self.next = now + if soon { FOLLOW } else { TICK };
        let before = self.seen.replace(seen.clone());
        before.is_some_and(|b| b != seen)
    }
}

impl AudioService {
    /// The built-in card uses the ends somebody chose, if these are its own.
    pub(crate) fn turn(&self, wish: Wish<'_>) -> bool {
        let own = |id: &&str| id.is_empty() || card_of(id) == BUILT_IN;
        let wish = wish.map(|id| id.filter(own));
        self.followed.as_ref().is_none_or(|f| {
            let done = f.nodes.turn(wish);
            f.look(Instant::now());
            done
        })
    }

    /// Uses another output; one the card does not switch to is not kept. Empty: nobody chooses any
    /// more, of the built-in card what is plugged in decides.
    pub(crate) fn set_output(&mut self, id: &str) -> AudioOutcome {
        if id.is_empty() {
            if !self.turn([Some(""), None]) {
                return AudioOutcome::Failed;
            }
            self.mixer.forget_output();
            return AudioOutcome::Done;
        }
        let known = self.output_list().iter().any(|o| o.id == id);
        if known && !self.turn([Some(id), None]) {
            return AudioOutcome::Failed;
        }
        self.mixer.set_output(id)
    }

    /// A choice between the ends holds until something is plugged in or pulled out: then the card
    /// uses another one than the chosen. A card that is `new` here knows nothing of the choice yet
    /// and is told.
    pub(crate) fn keep_ends(&mut self, now: &[NodeCard], new: bool, bus: &Bus<'_, Self>) {
        let saved = self.mixer.saved();
        let other = |id: &Option<String>, side: usize| {
            let id = id.as_ref().filter(|id| card_of(id) == BUILT_IN)?;
            let end = now.iter().find(|c| &c.id == id)?;
            (!end.used[side]).then(|| id.clone())
        };
        let [out, inn] = [other(&saved.output, 0), other(&saved.input, 1)];
        if out.is_none() && inn.is_none() {
            return;
        }
        if new && self.turn([out.as_deref(), inn.as_deref()]) {
            return;
        }
        let Some(f) = &self.followed else { return };
        // (the kernel forgets it too: it would tell a driver process that starts again)
        f.nodes
            .tell([out.as_ref().map(|_| ""), inn.as_ref().map(|_| "")]);
        f.look(Instant::now());
        if out.is_some() {
            self.mixer.forget_output();
        }
        if inn.is_some() {
            f.choice.set(None);
            self.mixer.set_input(None);
        }
        self.save(bus);
    }
}

#[cfg(test)]
#[path = "ends_tests.rs"]
mod tests;
