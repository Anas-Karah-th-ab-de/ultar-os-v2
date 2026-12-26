//! Which card records, apart from which one plays (the Ultar kernel's sound nodes): the camera's
//! microphone with the built-in speakers, a headset's microphone with a screen's speakers.
//! Microphones are the nodes beside the default one: the default card itself, `pcm-usb<N>`
//! (cards that play and record) and `mic-usb<N>` (cards that only record).
//!
//! Without a choice the service takes a microphone-only device if one is plugged in - somebody
//! put it there to be heard - and else the card that plays.

use crate::cards::{NodeCard, Nodes};
use crate::nodecards::BUILT_IN;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use ultar_bus::messages::audio::{card_of, Output};

/// The chosen microphone (shared by the service and the card opener).
#[derive(Clone, Default)]
pub struct Choice(Arc<Mutex<Option<String>>>);

impl Choice {
    /// The chosen id (`None`: the service chooses).
    pub fn get(&self) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Chooses `id` (`None`: the service chooses).
    pub fn set(&self, id: Option<String>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = id;
    }
}

/// The cards that record: the built-in one (first the end of it that hears now), those that play
/// as well, then microphones.
fn recorders(cards: &[NodeCard]) -> Vec<&NodeCard> {
    let mut all: Vec<&NodeCard> = cards.iter().filter(|c| c.records.is_some()).collect();
    all.sort_by_key(|c| card_of(&c.id) != BUILT_IN || !c.used[1]);
    all
}

/// The microphone of `cards` in use when the card `output` plays (`None`: the default card). An
/// output that has none – a monitor, a converter – leaves it to the built-in one.
pub fn active(cards: &[NodeCard], choice: &Choice, output: Option<&str>) -> Option<String> {
    let all = recorders(cards);
    let named = |id: &str| all.iter().find(|c| c.id == id);
    let of_card = |card: &str| {
        let mut ends = all.iter().filter(|c| card_of(&c.id) == card);
        ends.find(|c| c.used[1])
    };
    let card = choice
        .get()
        .and_then(|id| named(&id))
        .or_else(|| all.iter().find(|c| c.plays.is_none() && c.used[1]))
        .or_else(|| of_card(output.map_or(BUILT_IN, card_of)))
        .or(all.first());
    card.map(|c| c.id.clone())
}

/// The node to record from when it is not the card that plays (`None`: record from that card).
pub fn mic_node(nodes: &Nodes, choice: &Choice, output: Option<&str>) -> Option<PathBuf> {
    let mic = active(&nodes.cards(), choice, output)?;
    let other = card_of(&mic) != output.map_or(BUILT_IN, card_of);
    other.then(|| nodes.input(&mic)).flatten()
}

/// The list for the bus, and whether the service chose the one in use.
pub fn list(cards: &[NodeCard], choice: &Choice, output: Option<&str>) -> (Vec<Output>, bool) {
    let active = active(cards, choice, output);
    let automatic = choice.get() != active;
    let one = |c: &NodeCard| Output {
        active: active.as_ref() == Some(&c.id),
        name: c.records.clone().unwrap_or_default(),
        id: c.id.clone(),
    };
    (recorders(cards).into_iter().map(one).collect(), automatic)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nodecards::DISPLAY;

    fn nodes(names: &[&str]) -> (PathBuf, Nodes) {
        let dir = std::env::temp_dir().join(format!(
            "ultar-audiod-inputs-{}-{}",
            std::process::id(),
            names.len()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in names {
            std::fs::write(dir.join(n), b"").unwrap();
        }
        let nodes = Nodes::new(&dir.join("pcm")).described_in(dir.join("ton"));
        (dir, nodes)
    }

    #[test]
    fn a_microphone_only_device_is_taken_without_a_choice() {
        let (dir, node) = nodes(&[
            "pcm", "pcm-mono", "pcm-usb0", "mic-usb1", "kamera", "mic-usbx",
        ]);
        let c = Choice::default();
        let ids = |all: &[Output]| all.iter().map(|o| o.id.clone()).collect::<Vec<_>>();
        assert_eq!(
            ids(&list(&node.cards(), &c, None).0),
            ["card0", "usb0", "mic1"]
        );
        assert_eq!(active(&node.cards(), &c, None).as_deref(), Some("mic1"));
        assert_eq!(mic_node(&node, &c, None), Some(dir.join("mic-usb1")));
        // a choice wins; the card that plays needs no second node
        c.set(Some("usb0".into()));
        assert_eq!(mic_node(&node, &c, None), Some(dir.join("pcm-usb0")));
        assert_eq!(mic_node(&node, &c, Some("usb0")), None);
        c.set(Some("card0".into()));
        assert_eq!(mic_node(&node, &c, Some("usb0")), Some(dir.join("pcm")));
        // a choice that left falls back
        c.set(Some("usb7".into()));
        assert_eq!(
            active(&node.cards(), &c, Some("usb0")).as_deref(),
            Some("mic1")
        );
        let (all, automatic) = list(&node.cards(), &c, None);
        let used: Vec<Output> = all.into_iter().filter(|o| o.active).collect();
        assert_eq!((ids(&used), automatic), (vec!["mic1".to_owned()], true));
        c.set(Some("mic1".into()));
        assert!(!list(&node.cards(), &c, None).1, "chosen");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn without_extra_devices_the_playing_card_records() {
        let (dir, node) = nodes(&["pcm", "pcm-usb0", "x"]);
        let c = Choice::default();
        assert_eq!(active(&node.cards(), &c, None).as_deref(), Some("card0"));
        assert_eq!(mic_node(&node, &c, None), None);
        assert_eq!(
            active(&node.cards(), &c, Some("usb0")).as_deref(),
            Some("usb0")
        );
        assert_eq!(mic_node(&node, &c, Some("usb0")), None);
        // a monitor's speakers have no microphone: the built-in one stays
        assert_eq!(
            active(&node.cards(), &c, Some(DISPLAY)).as_deref(),
            Some("card0")
        );
        assert_eq!(mic_node(&node, &c, Some(DISPLAY)), Some(dir.join("pcm")));
        // nor has a converter on USB, by the kernel's word
        let dac = "[pcm]\nspielt=ja\nnimmt_auf=ja\n[pcm-usb0]\nspielt=ja\nnimmt_auf=nein\n";
        std::fs::write(dir.join("ton"), dac).unwrap();
        assert_eq!(
            active(&node.cards(), &c, Some("usb0")).as_deref(),
            Some("card0")
        );
        assert_eq!(list(&node.cards(), &c, Some("usb0")).0.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
