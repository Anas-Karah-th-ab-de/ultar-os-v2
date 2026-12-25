//! Privacy & security above its rows (UI plan §3.3, rule R8): every line of the overview is
//! either ✓ in the protected colour – only when the system proved it – or a task with its
//! button, or "not checked"; below it the way to "What changed?" – the history with "Take
//! back" (UI plan L6a, S17) is its own page ([`history_page`]) and the start page lists its
//! newest entries ([`history_rows`]). The start page's security card takes its mark from
//! here ([`card_mark`]): this is the only file of Settings that names the protected colour
//! (`ultar-check` rule `signs`).

use super::{k, section, Cx};
use crate::action::Act;
use crate::i18n::label;
use crate::update::security::inputs;
use ultar_bus::messages::security::{overview, Check, Task, Verdict};
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::settings_history::{Cause, HistoryEntry, Subject};
use ultar_i18n::session::moment;
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ColorRole;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Button, Card, InfoBar, Label, Row, Text, Tone};

/// Most changes the page lists (settingsd keeps up to 500).
pub const SHOWN_CHANGES: usize = 50;

/// Builds the overview and the way to the history.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    overview_card(cx, content)?;
    let card = cx.ui.add(content, Card::new())?;
    let row = Row::new(k("app.settings.history.title"))
        .sublabel(k("app.settings.history.sub"))
        .last();
    let row = cx.ui.add(card, row)?;
    let open = Button::new(k("app.settings.history.open"));
    cx.act(row, open, Act::OpenHistory)?;
    Ok(())
}

/// What the security overview says as a whole: every line proven, how many need the
/// person, or that not all could be checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Every line is proven by the system.
    Protected,
    /// This many lines need the person.
    Tasks(usize),
    /// Some lines could not be checked (none needs the person).
    Unchecked,
}

/// The overview in one word.
pub fn standing(state: &crate::state::State) -> Standing {
    let lines = overview(&inputs(state));
    let tasks = lines
        .iter()
        .filter(|(_, v)| matches!(v, Verdict::Task(_)))
        .count();
    if tasks > 0 {
        Standing::Tasks(tasks)
    } else if lines.iter().all(|(_, v)| *v == Verdict::Proven) {
        Standing::Protected
    } else {
        Standing::Unchecked
    }
}

/// The mark of the start page's security card: ✓ in the protected colour only when every
/// line is proven (rule R8: a sign never lies), nothing otherwise.
pub(crate) fn card_mark(cx: &mut Cx<'_>, parent: NodeId) -> Result<(), UiError> {
    if standing(cx.state) != Standing::Protected {
        return Ok(());
    }
    let mark = Text::new(k("app.settings.security.proven")).color(ColorRole::Protected);
    cx.ui.add(parent, mark)?;
    Ok(())
}

/// The page "What changed?": every change with "Take back".
pub(crate) fn history_page(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    history_card(cx, content)
}

fn check_key(check: Check) -> &'static str {
    match check {
        Check::Updates => "app.settings.security.updates",
        Check::BootChain => "app.settings.security.boot_chain",
        Check::Encryption => "app.settings.security.encryption",
        Check::Firewall => "app.settings.security.firewall",
        Check::UnsignedPackages => "app.settings.security.unsigned",
    }
}

fn overview_card(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let lines = overview(&inputs(cx.state));
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.security.title"),
        Some(k("app.settings.security.sub")),
    )?;
    let count = lines.len();
    for (n, (check, verdict)) in lines.into_iter().enumerate() {
        let state = match verdict {
            Verdict::Proven => "proven",
            Verdict::Task(Task::PortsOpen) => "ports_open",
            Verdict::Task(_) => "task",
            Verdict::Unknown => "unknown",
        };
        let sub = k(&format!("{}.{state}", check_key(check)));
        let mut row = Row::new(k(check_key(check))).sublabel(sub);
        if n + 1 == count {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        match verdict {
            Verdict::Proven => {
                let mark = Text::new(k("app.settings.security.proven")).color(ColorRole::Protected);
                cx.ui.add(row, mark)?;
            }
            Verdict::Task(Task::ForbidUnsigned) => {
                let b = Button::new(k("app.settings.security.forbid"));
                cx.act(row, b, Act::ForbidUnsigned)?;
            }
            Verdict::Task(Task::OpenUpdates) => {
                let b = Button::new(k("app.settings.security.open_updates"));
                cx.act(row, b, Act::OpenUpdates)?;
            }
            Verdict::Task(Task::Explain | Task::PortsOpen) | Verdict::Unknown => {}
        }
    }
    Ok(())
}

fn history_card(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    if let Some(error) = cx.state.more.security.history_error.clone() {
        let bar = InfoBar::new(Tone::Warning, k("app.settings.history.unavailable"))
            .message(label(&error, cx.tr));
        cx.ui.add(content, bar)?;
        return Ok(());
    }
    // the page's title already asks "What changed?": the card names its list
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.history.list"),
        Some(k("app.settings.history.sub")),
    )?;
    history_rows(cx, card, SHOWN_CHANGES)
}

/// The newest `most` changes as rows of `card`, each with "Take back" where it can be taken
/// back; "No changes yet" when there are none.
pub(crate) fn history_rows(cx: &mut Cx<'_>, card: NodeId, most: usize) -> Result<(), UiError> {
    let view = cx.state.more.security.clone();
    if view.history.is_empty() {
        cx.ui
            .add(card, Row::new(k("app.settings.history.none")).last())?;
        return Ok(());
    }
    let shown = view.history.len().min(most);
    for (n, entry) in view.history.iter().take(shown).enumerate() {
        let line = match &entry.subject {
            Subject::Setting => change_line(entry, &setting_name(cx, &entry.key), cx.tr),
            Subject::Permission { app } => permission_line(entry, app),
            Subject::App => app_line(entry),
        };
        let mut row = Row::new(line).sublabel(who_line(entry, cx.tr));
        if n + 1 == shown {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        if can_undo(entry) {
            let undo = Button::new(k("app.settings.history.undo"));
            cx.act(row, undo, Act::HistoryUndo(n))?;
        }
    }
    Ok(())
}

/// A setting can be taken back, and a right that was granted (taken back where it is
/// managed); an installation never here – removing an app asks the person under Apps.
pub fn can_undo(entry: &HistoryEntry) -> bool {
    match entry.subject {
        Subject::Setting => true,
        Subject::Permission { .. } => entry.new == SettingValue::Flag(true),
        Subject::App => false,
    }
}

/// "Camera may use: network" / "… may no longer use …".
fn permission_line(entry: &HistoryEntry, app: &str) -> Label {
    let key = if entry.new == SettingValue::Flag(true) {
        "app.settings.history.permission_granted"
    } else {
        "app.settings.history.permission_revoked"
    };
    Label::key_with(key, &[("app", app), ("permission", &entry.key)])
}

/// "Notes installed – remove it under Apps if you do not want it" / "Notes removed".
fn app_line(entry: &HistoryEntry) -> Label {
    let key = if entry.new == SettingValue::Flag(true) {
        "app.settings.history.app_installed"
    } else {
        "app.settings.history.app_removed"
    };
    Label::key_with(key, &[("app", &entry.key)])
}

/// The name of a setting as its row shows it (never the raw key while settingsd lists it).
fn setting_name(cx: &Cx<'_>, key: &str) -> String {
    let item = cx
        .state
        .panels
        .iter()
        .flat_map(|p| p.items.iter())
        .find(|i| i.key == key);
    item.map_or_else(|| key.to_owned(), |i| cx.tr.t(&i.label.key).into_owned())
}

/// "Theme: dark → light".
fn change_line(entry: &HistoryEntry, name: &str, tr: &ultar_i18n::Translator) -> Label {
    Label::key_with(
        "app.settings.history.change",
        &[
            ("key", name),
            ("old", &value_text(&entry.old, tr)),
            ("new", &value_text(&entry.new, tr)),
        ],
    )
}

/// "Helper · 04/12/2026 21:14", as the person reads it.
fn who_line(entry: &HistoryEntry, tr: &ultar_i18n::Translator) -> Label {
    let cause = match Cause::of(&entry.by) {
        Cause::Person => "person",
        Cause::Helper => "helper",
        Cause::App => "app",
        Cause::System => "system",
    };
    let app = entry.by.strip_prefix("app.").unwrap_or(&entry.by);
    let when = moment(i64::try_from(entry.at).unwrap_or(i64::MAX), tr);
    Label::key_with(
        format!("app.settings.history.by.{cause}"),
        &[("app", app), ("when", &when)],
    )
}

/// A value as data; a switch as the word for on or off (a "✓" had no glyph in the
/// interface fonts and was drawn as an empty box on the start page).
fn value_text(value: &SettingValue, tr: &ultar_i18n::Translator) -> String {
    match value {
        SettingValue::Flag(true) => tr.t("app.settings.history.on").into_owned(),
        SettingValue::Flag(false) => tr.t("app.settings.history.off").into_owned(),
        SettingValue::Integer(v) => v.to_string(),
        SettingValue::Decimal(v) => format!("{v}"),
        SettingValue::Text(t) => t.clone(),
        SettingValue::List(l) => l.join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_values_are_data() {
        let tr = crate::i18n::translator(ultar_i18n::Lang::En, None);
        let flag = SettingValue::Flag(true);
        let entry = HistoryEntry {
            id: 1,
            at: 1_796_000_000,
            key: "bar.show_trash".into(),
            old: flag.clone(),
            new: flag,
            by: "app.files".into(),
            subject: Subject::Setting,
        };
        let who = who_line(&entry, &tr).resolve(&tr).into_owned();
        assert!(who.contains("30/11/2026 ") && who.contains(":53"), "{who}");
        assert_eq!(value_text(&SettingValue::Flag(true), &tr), "On");
        assert_eq!(value_text(&SettingValue::Flag(false), &tr), "Off");
        assert_eq!(
            value_text(&SettingValue::List(vec!["a".into(), "b".into()]), &tr),
            "a, b"
        );
    }
}
