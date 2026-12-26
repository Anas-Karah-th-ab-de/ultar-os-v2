//! What the Accessibility page says of the screen reader (board *SettingsScreenReader*,
//! OFFEN-PLAN 1.5): its rows in a card of their own, that this device has no speech output, and
//! the reader's own keys.

use super::{k, section, Cx};
use ultar_bus::messages::settings::ItemInfo;
use ultar_ui::layout::Sizing;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Badge, InfoBar, Row, Tone};

/// The keys of the reader (all with Ctrl+Alt but the last): the text key of what they do and
/// the names of the keys (data: they are printed on the keyboard).
const KEYS: [(&str, &str); 10] = [
    ("app.settings.reader.key.next", "↓ ↑"),
    ("app.settings.reader.key.ends", "Home · End"),
    ("app.settings.reader.key.letter", "→ ←"),
    ("app.settings.reader.key.press", "Enter"),
    ("app.settings.reader.key.read_on", "A"),
    ("app.settings.reader.key.where", "W"),
    ("app.settings.reader.key.again", "R · B"),
    ("app.settings.reader.key.speed", "Page ↑ · Page ↓"),
    ("app.settings.reader.key.help", "H"),
    ("app.settings.reader.key.switch", "Super + Alt + S"),
];

/// Whether the setting `key` is one of the reader's.
pub(super) fn is_own(key: &str) -> bool {
    key == ultar_bus::messages::reader::SETTING || key.starts_with("accessibility.reader_")
}

/// The card of the reader's rows, under its name.
pub(super) fn rows(
    cx: &mut Cx<'_>,
    content: NodeId,
    panel: &str,
    own: &[(usize, ItemInfo)],
) -> Result<(), UiError> {
    if own.is_empty() {
        return Ok(());
    }
    let title = k("app.settings.reader.title");
    let (card, _) = section(cx.ui, content, Sizing::AUTO, title, None)?;
    super::panel::rows(cx, card, panel, own)
}

/// Above the rows: there is nothing that could speak on this device.
pub(super) fn voice(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let mute = cx.state.status.lines.reader.is_some_and(|r| !r.voice);
    if !mute {
        return Ok(());
    }
    let bar = InfoBar::new(Tone::Warning, k("app.settings.reader.no_voice"));
    let bar = bar.message(k("app.settings.reader.no_voice.sub"));
    cx.ui.add(content, bar).map(|_| ())
}

/// Below the rows: the reader's keys, while it is on.
pub(super) fn keys(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    if !cx.state.status.lines.reader.is_some_and(|r| r.on) {
        return Ok(());
    }
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.reader.keys"),
        Some(k("app.settings.reader.keys.sub")),
    )?;
    for (n, (what, key)) in KEYS.iter().enumerate() {
        let mut row = Row::new(k(what));
        if n + 1 == KEYS.len() {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        cx.ui.add(row, Badge::key_cap(key))?;
    }
    Ok(())
}
