//! The sound cards of the Ultar kernel: one node each beside the default one (`pcm`, and
//! `pcm-usb<N>` for USB sound cards, `pcm-bild` for the speakers of a monitor on HDMI or
//! DisplayPort). The kernel's nodes carry sound only – there is no control
//! element to turn – so volume and mute are kept here per card and applied by the sound server
//! to everything it plays ([`crate::engine::Engine::set_master`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use ultar_hal::{HalError, HalResult};
use ultar_hal_linux::sound::{ElemInfo, ElemType, Playback};
use ultar_hal_linux::{Card, CardControls};

/// Id of the built-in card (the default node).
pub const BUILT_IN: &str = "card0";
/// Id of a monitor's speakers.
pub const DISPLAY: &str = "bild";
/// Where the kernel says what the monitor calls itself (line `ton-bild=<name>`).
const DISPLAY_STATE: &str = "/proc/ultar/anzeige";
/// Volume of a card nobody has set yet (percent).
pub const FIRST_VOLUME: u8 = 70;
/// Most cards listed.
const MAX_CARDS: usize = 8;

/// The cards as nodes below the directory of the default node.
pub struct NodeCards {
    node: PathBuf,
    levels: Mutex<BTreeMap<String, (u8, bool)>>,
}

fn control(name: &str, kind: ElemType, max: i64) -> ElemInfo {
    ElemInfo {
        numid: 0,
        iface: 2,
        name: name.to_owned(),
        kind,
        count: 2,
        min: 0,
        max,
        rw: true,
    }
}

/// The controls every card of this kind has: a volume in percent and a switch.
fn playback() -> Playback {
    Playback {
        volume: Some(control("Master Playback Volume", ElemType::Integer, 100)),
        switch: Some(control("Master Playback Switch", ElemType::Boolean, 1)),
    }
}

/// The id of the card of a node name beside the default node (`pcm-usb0` → `usb0`, `pcm-bild` →
/// `bild`); the mono switch is no card.
fn other_id(name: &str) -> Option<&str> {
    let id = name.strip_prefix("pcm-")?;
    let digits = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    (id == DISPLAY || id.strip_prefix("usb").is_some_and(digits)).then_some(id)
}

/// The name of the monitor that plays, from the kernel's report on the display.
fn monitor_name(state: &str) -> &str {
    let name = state.lines().find_map(|l| l.strip_prefix("ton-bild="));
    name.map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("HDMI / DisplayPort")
}

/// The name shown for a card beside the default one: data, shown as it is – a monitor has a name
/// of its own, the kernel gives USB cards none.
fn other_name(id: &str) -> String {
    match id.strip_prefix("usb") {
        Some(number) => format!("USB Audio {number}"),
        None => {
            let state = std::fs::read_to_string(DISPLAY_STATE).unwrap_or_default();
            monitor_name(&state).to_owned()
        }
    }
}

impl NodeCards {
    /// The cards beside `node` (the default card's node, e.g. `/dev/ultar/pcm`).
    pub fn new(node: &Path) -> Self {
        Self {
            node: node.to_owned(),
            levels: Mutex::new(BTreeMap::new()),
        }
    }

    fn level(&self, id: &str) -> (u8, bool) {
        let levels = self
            .levels
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        levels.get(id).copied().unwrap_or((FIRST_VOLUME, false))
    }

    fn change(&self, id: &str, f: impl FnOnce(&mut (u8, bool))) {
        let mut levels = self
            .levels
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(levels.entry(id.to_owned()).or_insert((FIRST_VOLUME, false)));
    }

    fn other_cards(&self) -> Vec<Card> {
        let Some(dir) = self.node.parent() else {
            return Vec::new();
        };
        let mut ids: Vec<String> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| other_id(e.file_name().to_str()?).map(str::to_owned))
            .collect();
        ids.sort();
        ids.into_iter()
            .map(|id| Card {
                name: other_name(&id),
                id,
                playback: playback(),
            })
            .collect()
    }
}

impl CardControls for NodeCards {
    fn cards(&self) -> Vec<Card> {
        let mut cards = Vec::new();
        if self.node.exists() {
            cards.push(Card {
                id: BUILT_IN.to_owned(),
                name: "Audio".to_owned(),
                playback: playback(),
            });
        }
        cards.extend(self.other_cards());
        cards.truncate(MAX_CARDS);
        cards
    }

    fn volume(&self, card: &Card) -> HalResult<u8> {
        Ok(self.level(&card.id).0)
    }

    fn set_volume(&self, card: &Card, percent: u8) -> HalResult<()> {
        if percent > 100 {
            return Err(HalError::InvalidArgument);
        }
        self.change(&card.id, |l| l.0 = percent);
        Ok(())
    }

    fn muted(&self, card: &Card) -> HalResult<bool> {
        Ok(self.level(&card.id).1)
    }

    fn set_muted(&self, card: &Card, muted: bool) -> HalResult<()> {
        self.change(&card.id, |l| l.1 = muted);
        Ok(())
    }
}

/// What the sound server multiplies everything with (per mille) for a volume in percent: the
/// slider is felt evenly when the gain follows its square.
pub fn master_gain(percent: u8, muted: bool) -> u16 {
    if muted {
        return 0;
    }
    let p = u32::from(percent.min(100));
    (p * p / 10) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nodes_beside_the_default_one_are_the_cards() {
        let dir = std::env::temp_dir().join(format!("audiod-nodecards-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let node = dir.join("pcm");
        let cards = NodeCards::new(&node);
        assert!(cards.cards().is_empty(), "no node, no card");
        for name in [
            "pcm", "pcm-mono", "pcm-usb1", "pcm-usb0", "pcm-usb", "pcm-usbx", "mic-usb2", "kamera",
            "pcm-bild",
        ] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let list = cards.cards();
        let ids: Vec<&str> = list.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, [BUILT_IN, DISPLAY, "usb0", "usb1"]);
        assert_eq!(list[1].name, "HDMI / DisplayPort", "no word of a monitor");
        assert_eq!(list[2].name, "USB Audio 0");
        assert!(list
            .iter()
            .all(|c| c.playback.volume.is_some() && c.playback.switch.is_some()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_monitor_is_shown_by_its_own_name() {
        let state = "anzeige=intel-display 3840x2160\nton-bild=LG TV SSCR2\nmodi=\n";
        assert_eq!(monitor_name(state), "LG TV SSCR2");
        assert_eq!(monitor_name("ton-bild=\n"), "HDMI / DisplayPort");
    }

    #[test]
    fn volume_and_mute_are_kept_per_card() {
        let cards = NodeCards::new(Path::new("/nonexistent/ultar/pcm"));
        let card = |id: &str| Card {
            id: id.into(),
            name: String::new(),
            playback: playback(),
        };
        let (a, b) = (card(BUILT_IN), card("usb0"));
        assert_eq!(cards.volume(&a).unwrap(), FIRST_VOLUME);
        cards.set_volume(&a, 30).unwrap();
        cards.set_muted(&b, true).unwrap();
        assert_eq!(
            (cards.volume(&a).unwrap(), cards.muted(&a).unwrap()),
            (30, false)
        );
        assert_eq!(
            (cards.volume(&b).unwrap(), cards.muted(&b).unwrap()),
            (FIRST_VOLUME, true)
        );
        assert!(cards.set_volume(&a, 101).is_err());
    }

    #[test]
    fn the_gain_follows_the_slider_and_mute_is_silence() {
        assert_eq!(master_gain(100, false), 1000);
        assert_eq!(master_gain(0, false), 0);
        assert_eq!(master_gain(50, false), 250);
        assert_eq!(master_gain(80, true), 0);
        assert!(master_gain(200, false) <= 1000);
    }
}
