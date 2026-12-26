//! The outputs and microphones of the service: the lists with their names, the choice, and the
//! choice that stays with its device when that is plugged in again ([`crate::cards`]).

use crate::cards::{self, NodeCard, Nodes};
use crate::ends;
use crate::inputs::{self, Choice};
use crate::nodecards::{master_gain, BUILT_IN};
use crate::service::AudioService;
use std::cell::RefCell;
use std::time::{Duration, Instant};
use ultar_bus::messages::audio::{
    card_of, one_of_each_card, AudioOutcome, DeviceName, InputsReply, Output,
};
use ultar_service::log::{Level, Record};
use ultar_svckit::Bus;

/// How old the list of the cards may be in an answer.
const FRESH: Duration = Duration::from_millis(500);

/// The sound nodes of the Ultar kernel as the service follows them.
pub(crate) struct Followed {
    pub(crate) nodes: Nodes,
    /// The chosen microphone, shared with the card opener.
    pub(crate) choice: Choice,
    /// The cards that were there at the last look.
    seen: Vec<String>,
    /// The cards as they were found last, and when.
    list: RefCell<(Option<Instant>, Vec<NodeCard>)>,
}

impl Followed {
    fn new(nodes: Nodes, choice: Choice) -> Self {
        Self {
            nodes,
            choice,
            seen: Vec::new(),
            list: RefCell::default(),
        }
    }

    /// The cards that are there now.
    pub(crate) fn look(&self, now: Instant) -> Vec<NodeCard> {
        let cards = self.nodes.cards();
        *self.list.borrow_mut() = (Some(now), cards.clone());
        cards
    }

    /// The cards for an answer: looked for once in [`FRESH`]. The threads of a program take turns in
    /// the kernel: a service that looked for every question of an open Sound page kept the sound
    /// server waiting, and the music broke up (N-166).
    fn cards(&self, now: Instant) -> Vec<NodeCard> {
        let known = {
            let list = self.list.borrow();
            let fresh = |at: Instant| now.saturating_duration_since(at) < FRESH;
            list.0.is_some_and(fresh).then(|| list.1.clone())
        };
        known.unwrap_or_else(|| self.look(now))
    }
}

impl AudioService {
    /// The cards are `nodes`; the microphone can be chosen apart from the output (`choice` is
    /// shared with the card opener). The microphone chosen before the restart comes back; whether
    /// it is plugged in is asked each time it is used, so a missing one falls back to the default.
    pub fn with_nodes(mut self, nodes: Nodes, choice: Choice) -> Self {
        if let Some(id) = self.mixer.saved().input.clone() {
            choice.set(Some(id));
        }
        self.followed = Some(Followed::new(nodes, choice));
        self
    }

    /// The id of the output in use if it is not the default card.
    fn other_output(&self) -> Option<String> {
        let active = self.mixer.outputs().into_iter().find(|o| o.active)?;
        (card_of(&active.id) != BUILT_IN).then_some(active.id)
    }

    /// The outputs with their names, the one in use marked.
    pub(crate) fn output_list(&self) -> Vec<Output> {
        let mut all = self.mixer.outputs();
        match &self.followed {
            Some(f) => {
                let cards = f.cards(Instant::now());
                for o in &mut all {
                    let card = cards.iter().find(|c| c.id == o.id);
                    if let Some(name) = card.and_then(|c| c.plays.clone()) {
                        o.name = name;
                    }
                }
            }
            None => {
                let names: Vec<DeviceName> = all.iter().map(|o| o.name.clone()).collect();
                for (o, number) in all.iter_mut().zip(cards::numbers(&names)) {
                    o.name.number = number;
                }
            }
        }
        all
    }

    /// Volume and mute as a gain for the cards beside the one in use, where the sound server
    /// applies them: those of the output a card plays through now.
    pub(crate) fn other_gains(&self, outputs: &[Output]) -> Vec<(String, u16)> {
        let gain = |id: &str| {
            let (percent, muted) = self.mixer.level_of(id)?;
            Some((card_of(id).to_owned(), master_gain(percent, muted)))
        };
        let others = one_of_each_card(outputs).into_iter();
        let others = others.filter(|o| self.software_volume && !o.active);
        others.filter_map(|o| gain(&o.id)).collect()
    }

    /// `id` as it is in use now: of a card the end it plays through (`side` 0) or hears (1).
    pub(crate) fn in_use(&self, id: &str, side: usize) -> String {
        let cards = self.followed.as_ref().map(|f| f.cards(Instant::now()));
        ends::in_use(&cards.unwrap_or_default(), id, side)
    }

    /// The microphones with their names, the one in use marked.
    pub(crate) fn input_list(&self) -> Vec<Output> {
        self.inputs().inputs
    }

    /// The same, and whether anybody chose the one in use.
    pub(crate) fn inputs(&self) -> InputsReply {
        let Some(f) = &self.followed else {
            return InputsReply::default();
        };
        let output = self.other_output();
        let cards = f.cards(Instant::now());
        let (inputs, automatic) = inputs::list(&cards, &f.choice, output.as_deref());
        InputsReply { inputs, automatic }
    }

    pub(crate) fn set_input(&mut self, id: &str) -> AudioOutcome {
        let Some(f) = &self.followed else {
            return AudioOutcome::NoDevice;
        };
        if !id.is_empty() && f.nodes.input(id).is_none() {
            return AudioOutcome::Invalid;
        }
        if !self.turn([None, Some(id)]) {
            return AudioOutcome::Failed;
        }
        let chosen = (!id.is_empty()).then(|| id.to_owned());
        f.choice.set(chosen.clone());
        // kept in the state file by `request` (`save`) before the answer goes out
        self.mixer.set_input(chosen);
        AudioOutcome::Done
    }

    /// Looks who came: a device that is plugged in again, wherever that is, is the one that was
    /// chosen, with its volume. Before the mixer looks, which gives the new cards their volumes.
    pub(crate) fn recognise(&mut self, bus: &Bus<'_, Self>) {
        let Some(f) = &mut self.followed else {
            return;
        };
        let now = f.look(Instant::now());
        let seen = std::mem::replace(&mut f.seen, now.iter().map(|c| c.id.clone()).collect());
        let mut came: Vec<NodeCard> = now.clone();
        came.retain(|c| !seen.contains(&c.id));
        let new = came.iter().any(|c| c.id == BUILT_IN);
        // what somebody chose goes before what only has a volume
        let saved = self.mixer.saved();
        let mut kept: Vec<String> = saved.output.iter().chain(&saved.input).cloned().collect();
        kept.extend(self.routes.chosen().ids());
        kept.extend(saved.levels.keys().cloned());
        let mut moved = false;
        for old in kept {
            if now.iter().any(|c| c.id == old) {
                continue;
            }
            let Some(new) = cards::again(&old, &came).map(|c| c.id.clone()) else {
                continue;
            };
            // one device is one of the kept ones only
            came.retain(|c| c.id != new);
            self.mixer.rename(&old, &new);
            self.routes.rename(&old, &new);
            moved = true;
        }
        if moved {
            f.choice.set(self.mixer.saved().input.clone());
            self.save(bus);
            if !self.routes.save() {
                bus.log(Record::new(Level::Warn, "audiod.not_saved"));
            }
        }
        self.keep_ends(&now, new, bus);
        let devices = [self.output_list(), self.input_list()].concat();
        self.routes.note_names(&devices);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernel_is_asked_for_the_cards_twice_a_second_at_most() {
        let dir = std::env::temp_dir().join(format!("audiod-followed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pcm"), b"").unwrap();
        let nodes = Nodes::new(&dir.join("pcm")).described_in(dir.join("ton"));
        let f = Followed::new(nodes, Choice::default());
        let start = Instant::now();
        let count = |at: Instant| f.cards(at).len();
        assert_eq!(count(start), 1);
        std::fs::write(dir.join("pcm-usb0"), b"").unwrap();
        assert_eq!(count(start + FRESH / 2), 1, "the list it has");
        assert_eq!(count(start + FRESH), 2);
        std::fs::remove_file(dir.join("pcm-usb0")).unwrap();
        // the service's own look, every five seconds: always at the kernel, and the answers know
        assert_eq!(f.look(start + FRESH).len(), 1);
        assert_eq!(count(start + FRESH), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
