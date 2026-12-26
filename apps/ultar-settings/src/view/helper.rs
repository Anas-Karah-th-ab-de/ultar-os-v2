//! "What the helper did" on Settings › Assistant (board *AssistantReach*): the last
//! requests, what was touched for each and how it went. The switches above it – whether
//! the helper acts, and in which areas – are ordinary settings of the panel; the helper
//! itself can change none of them. Requests and details are data.

use super::{k, section, Cx};
use crate::action::Act;
use crate::i18n::label;
use std::time::{SystemTime, UNIX_EPOCH};
use ultar_bus::messages::agent::{Entry, StepOutcome, ACT_KEY};
use ultar_bus::messages::agent_words;
use ultar_bus::messages::settings::{PanelInfo, SettingValue};
use ultar_bus::Text;
use ultar_dialog_core::named::told;
use ultar_ui::layout::Sizing;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Badge, Button, ButtonVariant, Label, Row, Tone};

/// Most requests shown, newest first.
pub const MAX_SHOWN: usize = 10;

/// How a request went as a whole, by its answer (`None`: it only answered).
pub fn verdict(entry: &Entry) -> Option<(&'static str, Tone)> {
    let went = agent_words::verdict(Some(&entry.said), &entry.steps)?;
    Some(match went {
        StepOutcome::Done => ("app.settings.helper.done", Tone::Success),
        StepOutcome::NotConfirmed => ("app.settings.helper.unconfirmed", Tone::Warning),
        StepOutcome::Failed => ("app.settings.helper.failed", Tone::Danger),
        StepOutcome::NotAllowed => ("app.settings.helper.refused", Tone::Danger),
    })
}

/// When it was, as a key and its number: minutes, hours or days ago.
pub fn ago(at: u64, now: u64) -> (&'static str, u64) {
    let minutes = now.saturating_sub(at) / 60;
    match minutes {
        0..=59 => ("app.settings.helper.ago.minutes", minutes),
        60..=1439 => ("app.settings.helper.ago.hours", minutes / 60),
        _ => ("app.settings.helper.ago.days", minutes / 1440),
    }
}

/// What was touched: a setting or a switch in the words the system asks for it, else the area in
/// the person's language and the detail as data.
fn touched(cx: &Cx<'_>, entry: &Entry) -> String {
    let say = |text: &Text| label(text, cx.tr).resolve(cx.tr).into_owned();
    let panel = |key: &str| {
        let holds = |p: &&PanelInfo| p.items.iter().any(|i| i.key == key);
        cx.state.panels.iter().find(holds).map(|p| p.id.clone())
    };
    let parts = entry.steps.iter().map(|s| {
        if let Some(words) = told(s, &panel, &say) {
            return words;
        }
        let key = format!("app.settings.helper.area.{}", s.area.id());
        let area = cx.tr.t(&key).into_owned();
        if s.detail.is_empty() {
            area
        } else {
            format!("{area}: {}", s.detail)
        }
    });
    let all: Vec<String> = parts.collect();
    all.join(" · ").chars().take(120).collect()
}

fn entry(cx: &mut Cx<'_>, card: NodeId, e: &Entry, now: u64, last: bool) -> Result<(), UiError> {
    let asked: String = e.request.chars().take(80).collect();
    let (key, n) = ago(e.at, now);
    let ago = Label::key_count(key, "n", i64::try_from(n).unwrap_or(i64::MAX));
    let what = touched(cx, e);
    // (a request that was only answered touched nothing)
    let sub = if what.is_empty() {
        ago
    } else {
        let args = [("ago", &*ago.resolve(cx.tr)), ("what", &*what)];
        Label::key_with("app.settings.helper.line", &args)
    };
    let mut row = Row::new(Label::data(&asked)).sublabel(sub);
    if last {
        row = row.last();
    }
    let row = cx.ui.add(card, row)?;
    if let Some((word, tone)) = verdict(e) {
        cx.ui.add(row, Badge::new(k(word)).tone(tone))?;
    }
    Ok(())
}

/// Whether the person let the helper act (`assistant.act`; unknown counts as off).
pub(crate) fn acts(cx: &Cx<'_>) -> bool {
    let panel = cx.state.panel("assistant");
    let item = panel.and_then(|p| p.items.iter().find(|i| i.key == ACT_KEY));
    matches!(item.map(|i| &i.value), Some(SettingValue::Flag(true)))
}

/// "What the helper may do" on top of the page (UI plan §3.4): whether it acts at all –
/// off until the person switches it on –, that sending, deleting, paying and system
/// changes always ask in the system's frame with the exact content (no switch: it is never
/// off), and whether the cloud model is in use. The switches of each ability follow as the
/// rows of the panel; the log below.
pub(crate) fn allowed(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.helper.may"),
        Some(k("app.settings.helper.may.sub")),
    )?;
    let (word, tone) = if acts(cx) {
        ("app.settings.helper.acts.on", Tone::Success)
    } else {
        ("app.settings.helper.acts.off", Tone::Neutral)
    };
    let row = Row::new(k("app.settings.helper.acts")).sublabel(k("app.settings.helper.acts.sub"));
    let row = cx.ui.add(card, row)?;
    cx.ui.add(row, Badge::new(k(word)).tone(tone))?;
    let asks = Row::new(k("app.settings.helper.asks")).sublabel(k("app.settings.helper.asks.sub"));
    let asks = cx.ui.add(card, asks)?;
    let always = Badge::new(k("app.settings.helper.asks.always")).tone(Tone::Warning);
    cx.ui.add(asks, always)?;
    let cloud = cx.state.status.cloud.as_ref().is_some_and(|c| c.configured);
    let (word, tone) = if cloud {
        ("app.settings.helper.cloud.on", Tone::Warning)
    } else {
        ("app.settings.helper.cloud.off", Tone::Neutral)
    };
    let row = Row::new(k("app.settings.helper.cloud"))
        .sublabel(k("app.settings.helper.cloud.sub"))
        .last();
    let row = cx.ui.add(card, row)?;
    cx.ui.add(row, Badge::new(k(word)).tone(tone)).map(|_| ())
}

/// Adds the section; nothing on a device without the helper.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let Some(activity) = cx.state.status.helper.activity.clone() else {
        return Ok(());
    };
    let (card, head) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.helper.did"),
        Some(k("app.settings.helper.did.sub")),
    )?;
    if activity.entries.is_empty() {
        let none = Row::new(k("app.settings.helper.none")).last();
        return cx.ui.add(card, none).map(|_| ());
    }
    let forget = Button::new(k("app.settings.helper.forget")).variant(ButtonVariant::Danger);
    cx.act(head, forget, Act::HelperForget)?;
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = since.map_or(0, |d| d.as_secs());
    let shown: Vec<&Entry> = activity.entries.iter().rev().take(MAX_SHOWN).collect();
    for (i, e) in shown.iter().enumerate() {
        entry(cx, card, e, now, i + 1 == shown.len())?;
    }
    Ok(())
}
