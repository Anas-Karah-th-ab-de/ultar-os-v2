//! The outputs and microphones of the service: the lists with their names, the choice, and the
//! choice that stays with its device when that is plugged in again ([`crate::cards`]).

use crate::cards::{self, NodeCard, Nodes};
use crate::inputs::{self, Choice};
use crate::nodecards::{master_gain, BUILT_IN};
use crate::service::AudioService;
use ultar_bus::messages::audio::{AudioOutcome, DeviceName, InputsReply, Output};
use ultar_service::log::{Level, Record};
use ultar_svckit::Bus;

/// The sound nodes of the Ultar kernel as the service follows them.
pub(crate) struct Followed {
    pub(crate) nodes: Nodes,
    /// The chosen microphone, shared with the card opener.
    pub(crate) choice: Choice,
    /// The cards that were there at the last look.
    seen: Vec<String>,
}

impl AudioService {
    /// The cards are `nodes`; the microphone can be chosen apart from the output (`choice` is
    /// shared with the card opener). The microphone chosen before the restart comes back; whether
    /// it is plugged in is asked each time it is used, so a missing one falls back to the default.
    pub fn with_nodes(mut self, nodes: Nodes, choice: Choice) -> Self {
        if let Some(id) = self.mixer.saved().input.clone() {
            choice.set(Some(id));
        }
        self.followed = Some(Followed {
            nodes,
            choice,
            seen: Vec::new(),
        });
        self
    }

    /// The id of the output in use if it is not the default card.
    fn other_output(&self) -> Option<String> {
        let active = self.mixer.outputs().into_iter().find(|o| o.active)?;
        (active.id != BUILT_IN).then_some(active.id)
    }

    /// The outputs with their names, the one in use marked.
    pub(crate) fn output_list(&self) -> Vec<Output> {
        let mut all = self.mixer.outputs();
        match &self.followed {
            Some(f) => {
                let cards = f.nodes.cards();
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

    /// Volume and mute as a gain for the outputs beside the one in use, where the sound server
    /// applies them.
    pub(crate) fn other_gains(&self, outputs: &[Output]) -> Vec<(String, u16)> {
        let gain = |id: &str| {
            let (percent, muted) = self.mixer.level_of(id)?;
            Some((id.to_owned(), master_gain(percent, muted)))
        };
        let others = outputs.iter().filter(|o| self.software_volume && !o.active);
        others.filter_map(|o| gain(&o.id)).collect()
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
        let (inputs, automatic) = inputs::list(&f.nodes, &f.choice, output.as_deref());
        InputsReply { inputs, automatic }
    }

    pub(crate) fn set_input(&mut self, id: &str) -> AudioOutcome {
        let Some(f) = &self.followed else {
            return AudioOutcome::NoDevice;
        };
        if !id.is_empty() && f.nodes.input(id).is_none() {
            return AudioOutcome::Invalid;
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
        let now = f.nodes.cards();
        let seen = std::mem::replace(&mut f.seen, now.iter().map(|c| c.id.clone()).collect());
        let mut came: Vec<NodeCard> = now.clone();
        came.retain(|c| !seen.contains(&c.id));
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
        let devices = [self.output_list(), self.input_list()].concat();
        self.routes.note_names(&devices);
    }
}
