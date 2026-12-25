//! The rings of "What the helper knows" (board HelperMemoryRings, OFFEN-PLAN 5.3a): how near each
//! entry is – the open tasks innermost, then the notes the helper needed lately, the ones kept
//! lately, and all the rest. A ring chosen in the list beside the picture shows only what is on
//! it in the lists of the page; chosen again, everything. On the phone the card is the last on the
//! page, so the choice leads back to the top, where a line says what is shown.

use super::memory::Shown;
use super::{k, section, shell, Cx};
use crate::action::Act;
use std::time::{SystemTime, UNIX_EPOCH};
use ultar_bus::messages::agent_memory::MemoryKind;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Badge, Button, Card, Label, List, ListItem, Ring, Rings, Row, Tone};

/// How long something counts as lately, in seconds.
const LATELY: u64 = 30 * 86_400;
/// Edge of the picture on a narrow page, where it stands beside its list.
const SMALL: f32 = 2.0 * Space::S48.points() + Space::S24.points();

/// The rings from the innermost out: the name of their texts and the tone of their dots.
pub const RINGS: [(&str, Tone); 4] = [
    ("active", Tone::Accent),
    ("core", Tone::Info),
    ("recent", Tone::Success),
    ("archive", Tone::Neutral),
];

/// On which ring `entry` stands at `now` (index into [`RINGS`]).
pub fn ring_of(entry: &Shown, now: u64) -> usize {
    let lately = |at: u64| now.saturating_sub(at) <= LATELY;
    match entry.kind {
        MemoryKind::Task if !entry.done => 0,
        MemoryKind::Note if entry.used.is_some_and(lately) => 1,
        MemoryKind::Note if lately(entry.at) => 2,
        MemoryKind::Task | MemoryKind::Note => 3,
    }
}

/// The time now (Unix seconds).
pub(super) fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

fn text_of(ring: usize) -> String {
    format!("app.settings.memory.ring.{}", RINGS[ring].0)
}

/// The line over the lists of a narrow page: which ring they show, and the way back to all.
pub(super) fn only(cx: &mut Cx<'_>, parent: NodeId, ring: usize) -> Result<(), UiError> {
    let card = cx.ui.add(parent, Card::new())?;
    let sub = k(&format!("{}.sub", text_of(ring)));
    let row = Row::new(k(&text_of(ring))).sublabel(sub).last();
    let row = cx.ui.add(card, row)?;
    let every = Button::new(k("app.settings.memory.rings.all"));
    cx.act(row, every, Act::MemoryRingAll).map(|_| ())
}

/// The picture and its list; `all` as the page lists them.
pub(super) fn card(
    cx: &mut Cx<'_>,
    parent: NodeId,
    all: &[Shown],
    now: u64,
) -> Result<(), UiError> {
    let mut counts = [0usize; RINGS.len()];
    for entry in all {
        counts[ring_of(entry, now)] += 1;
    }
    let name = k("app.settings.memory.rings");
    let sub = Some(k("app.settings.memory.rings.sub"));
    let (card, _) = section(cx.ui, parent, Sizing::AUTO, name.clone(), sub)?;
    let numbers = counts.map(|n| n.to_string());
    let said = RINGS.iter().zip(&numbers);
    let said: Vec<(&str, &str)> = said.map(|(ring, n)| (ring.0, n.as_str())).collect();
    let value = Label::key_with("app.settings.memory.rings.value", &said);
    let rings = RINGS.iter().zip(counts);
    let rings = rings.map(|(&(_, tone), dots)| Ring { dots, tone });
    let chosen = cx.state.status.helper.ring;
    let picture = Rings::new(name.clone(), rings.collect(), value).chosen(chosen);
    let compact = shell::compact(cx.ui);
    let list = List::new().selectable().name(name);
    let list = if compact {
        let row = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
        let row = cx.ui.add(card, row.padding(Padding::all(Space::S12)))?;
        let small = Sizing::width(SMALL).with_height(SMALL);
        cx.ui.add_sized(row, picture, small)?;
        cx.ui.add_sized(row, list, Sizing::grow(1))?
    } else {
        let middle = Flex::column().cross(CrossAlign::Center);
        let middle = cx.ui.add(card, middle.padding(Padding::all(Space::S16)))?;
        cx.ui.add(middle, picture)?;
        cx.ui.add(card, list)?
    };
    for (i, (_, tone)) in RINGS.iter().enumerate() {
        let mut item = ListItem::new(k(&text_of(i)));
        if !compact {
            item = item.sublabel(k(&format!("{}.sub", text_of(i))));
        }
        if chosen == Some(i) {
            item = item.selected();
        }
        let item = cx.act(list, item, Act::MemoryRing(i))?;
        cx.ui
            .add(item, Badge::new(Label::data(&numbers[i])).tone(*tone))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_stands_on_the_ring_of_what_it_is_now() {
        const DAY: u64 = 86_400;
        let now = 1_000 * DAY;
        let entry = |kind, days: u64, used: Option<u64>, done| Shown {
            kind,
            id: 1,
            text: "x".into(),
            at: now - days * DAY,
            done,
            due: None,
            used: used.map(|days| now - days * DAY),
        };
        let (note, task) = (MemoryKind::Note, MemoryKind::Task);
        for (shown, ring) in [
            (entry(task, 400, None, false), "active"),
            (entry(task, 1, None, true), "archive"),
            (entry(note, 400, Some(30), false), "core"),
            (entry(note, 1, Some(1), false), "core"),
            (entry(note, 30, None, false), "recent"),
            (entry(note, 31, None, false), "archive"),
            (entry(note, 400, Some(31), false), "archive"),
        ] {
            assert_eq!(RINGS[ring_of(&shown, now)].0, ring, "{shown:?}");
        }
        // a clock that was set back: what is kept "tomorrow" is lately
        let mut early = entry(note, 0, None, false);
        early.at = now + DAY;
        assert_eq!(RINGS[ring_of(&early, now)].0, "recent");
    }
}
