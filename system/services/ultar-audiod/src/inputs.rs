//! Which card records, apart from which one plays (the Ultar kernel's sound nodes): the camera's
//! microphone with the built-in speakers, a headset's microphone with a screen's speakers.
//! Microphones are the nodes beside the default one: the default card itself, `pcm-usb<N>`
//! (cards that play and record) and `mic-usb<N>` (cards that only record).
//!
//! Without a choice the service takes a microphone-only device if one is plugged in - somebody
//! put it there to be heard - and else the card that plays.

use crate::nodecards::{BUILT_IN, DISPLAY};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use ultar_bus::messages::audio::Output;

/// Microphones listed at most.
const MAX_INPUTS: usize = 16;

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

/// Node name of microphone `id` beside the default node, if the id has the form of one.
fn node_name(id: &str) -> Option<String> {
    let number = |n: &str| !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit());
    match (id.strip_prefix("usb"), id.strip_prefix("mic")) {
        (Some(n), _) if number(n) => Some(format!("pcm-usb{n}")),
        (_, Some(n)) if number(n) => Some(format!("mic-usb{n}")),
        _ => None,
    }
}

/// Ids of the microphones beside `node` (the default card's node), sorted: the built-in card,
/// then cards, then microphone-only devices.
pub fn ids(node: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if node.exists() {
        out.push(BUILT_IN.to_owned());
    }
    let mut names: Vec<String> = node
        .parent()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort();
    for (prefix, kind) in [("pcm-usb", "usb"), ("mic-usb", "mic")] {
        for n in names.iter().filter_map(|n| n.strip_prefix(prefix)) {
            let id = format!("{kind}{n}");
            if node_name(&id).is_some() && out.len() < MAX_INPUTS {
                out.push(id);
            }
        }
    }
    out
}

/// The microphone in use when the card of `output` plays (`None`: the default card). A monitor's
/// speakers have none: then the built-in one.
pub fn active(node: &Path, choice: &Choice, output: Option<&str>) -> Option<String> {
    let all = ids(node);
    let playing = output.unwrap_or(BUILT_IN).to_owned();
    choice
        .get()
        .filter(|c| all.contains(c))
        .or_else(|| all.iter().find(|i| i.starts_with("mic")).cloned())
        .or_else(|| {
            let same = all.iter().find(|i| **i == playing);
            let instead = all.first().filter(|_| playing == DISPLAY);
            same.or(instead).cloned()
        })
}

/// The node to record from when it is not the card that plays (`None`: record from that card).
pub fn mic_node(node: &Path, choice: &Choice, output: Option<&str>) -> Option<PathBuf> {
    let mic = active(node, choice, output)?;
    if mic == output.unwrap_or(BUILT_IN) {
        return None;
    }
    match mic.as_str() {
        BUILT_IN => Some(node.to_owned()),
        other => Some(node.with_file_name(node_name(other)?)),
    }
}

/// The node of microphone `id` beside `node`, if there is one now.
pub fn node_of(node: &Path, id: &str) -> Option<PathBuf> {
    let path = match id {
        BUILT_IN => node.to_owned(),
        other => node.with_file_name(node_name(other)?),
    };
    path.exists().then_some(path)
}

/// The name shown for microphone `id`, in the form the output list uses for the same cards
/// ("Audio", "USB Audio 1"): the kernel gives the cards no names of their own, and the bare ids
/// (card0, usb1, mic0) said nothing in the settings (G1 16.12.2026).
fn shown_name(id: &str) -> String {
    match (id, id.strip_prefix("usb"), id.strip_prefix("mic")) {
        (BUILT_IN, _, _) => "Audio".to_owned(),
        (_, Some(n), _) => format!("USB Audio {n}"),
        (_, _, Some(n)) => format!("USB Microphone {n}"),
        _ => id.to_owned(),
    }
}

/// The list for the bus.
pub fn list(node: &Path, choice: &Choice, output: Option<&str>) -> Vec<Output> {
    let active = active(node, choice, output);
    ids(node)
        .into_iter()
        .map(|id| Output {
            name: shown_name(&id),
            active: active.as_ref() == Some(&id),
            id,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn microphones_are_named_like_the_outputs_of_the_same_cards() {
        assert_eq!(shown_name(BUILT_IN), "Audio");
        assert_eq!(shown_name("usb1"), "USB Audio 1");
        assert_eq!(shown_name("mic2"), "USB Microphone 2");
    }

    fn nodes(names: &[&str]) -> (PathBuf, PathBuf) {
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
        (dir.clone(), dir.join("pcm"))
    }

    #[test]
    fn a_microphone_only_device_is_taken_without_a_choice() {
        let (dir, node) = nodes(&[
            "pcm", "pcm-mono", "pcm-usb0", "mic-usb1", "kamera", "mic-usbx",
        ]);
        let c = Choice::default();
        assert_eq!(ids(&node), ["card0", "usb0", "mic1"]);
        assert_eq!(active(&node, &c, None).as_deref(), Some("mic1"));
        assert_eq!(mic_node(&node, &c, None), Some(dir.join("mic-usb1")));
        // a choice wins; the card that plays needs no second node
        c.set(Some("usb0".into()));
        assert_eq!(mic_node(&node, &c, None), Some(dir.join("pcm-usb0")));
        assert_eq!(mic_node(&node, &c, Some("usb0")), None);
        c.set(Some("card0".into()));
        assert_eq!(mic_node(&node, &c, Some("usb0")), Some(node.clone()));
        // a choice that left falls back
        c.set(Some("usb7".into()));
        assert_eq!(active(&node, &c, Some("usb0")).as_deref(), Some("mic1"));
        let l = list(&node, &c, None);
        assert_eq!(
            l.iter()
                .filter(|o| o.active)
                .map(|o| o.id.as_str())
                .collect::<Vec<_>>(),
            ["mic1"]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn without_extra_devices_the_playing_card_records() {
        let (dir, node) = nodes(&["pcm", "pcm-usb0", "x"]);
        let c = Choice::default();
        assert_eq!(active(&node, &c, None).as_deref(), Some("card0"));
        assert_eq!(mic_node(&node, &c, None), None);
        assert_eq!(active(&node, &c, Some("usb0")).as_deref(), Some("usb0"));
        assert_eq!(mic_node(&node, &c, Some("usb0")), None);
        // a monitor's speakers have no microphone: the built-in one stays
        assert_eq!(active(&node, &c, Some(DISPLAY)).as_deref(), Some("card0"));
        assert_eq!(mic_node(&node, &c, Some(DISPLAY)), Some(node.clone()));
        let _ = std::fs::remove_dir_all(dir);
    }
}
