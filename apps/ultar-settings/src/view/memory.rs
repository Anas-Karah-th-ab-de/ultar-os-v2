//! "What the helper knows" (boards HelperMemory, CompactHelperMemory; OFFEN-PLAN 5.3a): the
//! notes and tasks the helper keeps because the person asked it to, each with "Change" (one
//! line in place) and "Forget"; "Forget all" for both lists. Forgetting asks first. The words
//! are the person's own data and are shown as text; the helper itself cannot change this list.
//! On Settings › Assistant a section leads here.

use super::{k, muted, section, shell, spec, Cx};
use crate::action::Act;
use crate::state::State;
use ultar_bus::messages::agent_memory::{MemoryKind, MemoryList, MAX_ENTRY};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::tokens::{size, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Badge, Button, ButtonVariant, IconButton, InfoBar, Label, Row, Text, TextField, Tone,
};

/// Width of the column of hints beside the lists (board: 96 grid units of 4).
const HINTS_WIDTH: f32 = 384.0;

/// One entry as the page shows it: its list, number, words and the line below them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The list.
    pub kind: MemoryKind,
    /// Its number.
    pub id: u32,
    /// The words (data).
    pub text: String,
    /// When it was kept (Unix seconds).
    pub at: u64,
    /// A task: done.
    pub done: bool,
    /// A task: when it is due.
    pub due: Option<u64>,
}

/// The entries in the order of the page: the notes, then the tasks (the numbers of
/// [`Act::MemoryEdit`] and [`Act::MemoryForget`]).
pub fn shown(state: &State) -> Vec<Shown> {
    let Some(list) = state.status.helper.memory.as_ref() else {
        return Vec::new();
    };
    entries(list)
}

/// The entries of `list` in the order of the page.
pub fn entries(list: &MemoryList) -> Vec<Shown> {
    let notes = list.notes.iter().map(|n| Shown {
        kind: MemoryKind::Note,
        id: n.id,
        text: n.text.clone(),
        at: n.at,
        done: false,
        due: None,
    });
    let tasks = list.tasks.iter().map(|t| Shown {
        kind: MemoryKind::Task,
        id: t.id,
        text: t.text.clone(),
        at: t.at,
        done: t.done,
        due: t.due,
    });
    notes.chain(tasks).collect()
}

/// "Kept on …" / "due on …" as a date the person reads (UTC day, data).
fn day(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let (y, m, d) = civil(days);
    let minute = (secs % 86_400) / 60;
    format!("{d:02}.{m:02}.{y} {:02}:{:02}", minute / 60, minute % 60)
}

/// Year, month and day of `days` since 1970-01-01 (proleptic Gregorian calendar).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

fn meta(e: &Shown) -> Label {
    let kept = day(e.at);
    match (e.kind, e.done, e.due) {
        (MemoryKind::Task, true, _) => k("app.settings.memory.task.done"),
        (MemoryKind::Task, false, Some(due)) => {
            Label::key_with("app.settings.memory.task.due", &[("when", &day(due))])
        }
        _ => Label::key_with("app.settings.memory.kept", &[("when", &kept)]),
    }
}

fn editing_row(cx: &mut Cx<'_>, card: NodeId, text: &str) -> Result<(), UiError> {
    let line = Flex::row()
        .gap(Space::S8)
        .cross(CrossAlign::End)
        .padding(ultar_ui::layout::Padding::symmetric(Space::S16, Space::S8));
    let line = cx.ui.add(card, line)?;
    let field = TextField::new(k("app.settings.memory.field"))
        .max_len(MAX_ENTRY)
        .text(text);
    let field = cx.act_sized(line, field, Sizing::grow(1), Act::MemoryField)?;
    let cancel = Button::new(k("app.settings.memory.cancel"));
    cx.act(line, cancel, Act::MemoryCancel)?;
    let save = Button::new(k("app.settings.memory.save")).variant(ButtonVariant::Primary);
    cx.act(line, save, Act::MemorySave)?;
    // the person changes the line at once: the caret stands in the field
    let _ = cx.ui.focus(field);
    Ok(())
}

fn entry(cx: &mut Cx<'_>, card: NodeId, i: usize, e: &Shown, last: bool) -> Result<(), UiError> {
    if let Some((kind, id, text)) = cx.state.status.helper.editing.as_ref() {
        if *kind == e.kind && *id == e.id {
            let text = text.clone();
            return editing_row(cx, card, &text);
        }
    }
    let mut row = Row::new(Label::data(&e.text)).sublabel(meta(e));
    if last {
        row = row.last();
    }
    let row = cx.ui.add(card, row)?;
    // a row holds one control: the state, Change and Forget sit in one line
    let ctl = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let row = cx.ui.add(row, ctl)?;
    if e.kind == MemoryKind::Task {
        let (word, tone, icon) = if e.done {
            (
                "app.settings.memory.task.state.done",
                Tone::Success,
                IconId::Check,
            )
        } else {
            (
                "app.settings.memory.task.state.open",
                Tone::Info,
                IconId::Clock,
            )
        };
        cx.ui.add(row, Badge::new(k(word)).tone(tone).with(icon))?;
    }
    let quiet = |key: &str| Button::new(k(key)).variant(ButtonVariant::Quiet);
    cx.act(row, quiet("app.settings.memory.edit"), Act::MemoryEdit(i))?;
    cx.act(
        row,
        quiet("app.settings.memory.forget"),
        Act::MemoryForget(i),
    )?;
    Ok(())
}

fn list(
    cx: &mut Cx<'_>,
    parent: NodeId,
    all: &[Shown],
    kind: MemoryKind,
    keys: (&str, &str),
) -> Result<(), UiError> {
    let (card, _) = section(cx.ui, parent, Sizing::AUTO, k(keys.0), Some(k(keys.1)))?;
    let mine: Vec<(usize, &Shown)> = all
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind == kind)
        .collect();
    if mine.is_empty() {
        let none = match kind {
            MemoryKind::Note => "app.settings.memory.notes.none",
            MemoryKind::Task => "app.settings.memory.tasks.none",
        };
        cx.ui.add(card, Row::new(k(none)).last())?;
    }
    for (n, (i, e)) in mine.iter().enumerate() {
        entry(cx, card, *i, e, n + 1 == mine.len())?;
    }
    Ok(())
}

fn head(cx: &mut Cx<'_>, content: NodeId, any: bool) -> Result<(), UiError> {
    let compact = shell::compact(cx.ui);
    let touch = size::TARGET_TOUCH_MIN;
    let row = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let row = cx.ui.add(content, row)?;
    let back = IconButton::new(IconId::Back, k("app.settings.memory.back"));
    if compact {
        cx.act_sized(
            row,
            back,
            Sizing::width(touch).with_height(touch),
            Act::MemoryBack,
        )?;
    } else {
        cx.act(row, back, Act::MemoryBack)?;
    }
    let texts = cx.ui.add_sized(row, Flex::column(), Sizing::grow(1))?;
    cx.ui.add(
        texts,
        Text::new(k("app.settings.memory.title")).spec(spec::page_title()),
    )?;
    if !compact {
        muted(cx.ui, texts, k("app.settings.memory.sub"))?;
        if any {
            let all = Button::new(k("app.settings.memory.forget_all"))
                .variant(ButtonVariant::Danger)
                .icon(IconId::Trash);
            cx.act(row, all, Act::MemoryForgetAll)?;
        }
    } else {
        muted(cx.ui, content, k("app.settings.memory.sub.short"))?;
    }
    Ok(())
}

fn hints(cx: &mut Cx<'_>, parent: NodeId) -> Result<(), UiError> {
    let asks = InfoBar::new(Tone::Info, k("app.settings.memory.hint.asks"))
        .message(k("app.settings.memory.hint.asks.sub"));
    cx.ui.add(parent, asks)?;
    let shared = InfoBar::new(Tone::Warning, k("app.settings.memory.hint.shared"))
        .message(k("app.settings.memory.hint.shared.sub"));
    cx.ui.add(parent, shared)?;
    Ok(())
}

/// Builds the page.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let memory = cx.state.status.helper.memory.clone();
    let all = memory.as_ref().map(entries).unwrap_or_default();
    head(cx, content, !all.is_empty())?;
    let Some(memory) = memory else {
        let bar = InfoBar::new(Tone::Warning, k("app.settings.memory.unavailable"))
            .message(k("app.settings.memory.unavailable.sub"));
        return cx.ui.add(content, bar).map(|_| ());
    };
    if memory.kept_nowhere {
        let bar = InfoBar::new(Tone::Info, k("app.settings.memory.nowhere"));
        return cx.ui.add(content, bar).map(|_| ());
    }
    let compact = shell::compact(cx.ui);
    let notes = ("app.settings.memory.notes", "app.settings.memory.notes.sub");
    let tasks = ("app.settings.memory.tasks", "app.settings.memory.tasks.sub");
    if compact {
        list(cx, content, &all, MemoryKind::Note, notes)?;
        list(cx, content, &all, MemoryKind::Task, tasks)?;
        if !all.is_empty() {
            let all_ = Button::new(k("app.settings.memory.forget_all"))
                .variant(ButtonVariant::Danger)
                .icon(IconId::Trash);
            let touch = size::TARGET_TOUCH_MIN;
            cx.act_sized(
                content,
                all_,
                Sizing::grow(1).with_height(touch),
                Act::MemoryForgetAll,
            )?;
        }
        return Ok(());
    }
    let columns = Flex::row().gap(Space::S16).cross(CrossAlign::Start);
    let columns = cx.ui.add(content, columns)?;
    let lists = cx
        .ui
        .add_sized(columns, Flex::column().gap(Space::S16), Sizing::grow(1))?;
    list(cx, lists, &all, MemoryKind::Note, notes)?;
    list(cx, lists, &all, MemoryKind::Task, tasks)?;
    let side = Flex::column().gap(Space::S12);
    let side = cx.ui.add_sized(columns, side, Sizing::width(HINTS_WIDTH))?;
    hints(cx, side)
}

/// The section on Settings › Assistant that leads to the page: how many notes and tasks.
pub(crate) fn entry_section(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let Some(memory) = cx.state.status.helper.memory.clone() else {
        return Ok(());
    };
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.memory.title"),
        Some(k("app.settings.memory.sub")),
    )?;
    let notes = memory.notes.len().to_string();
    let tasks = memory.tasks.len().to_string();
    let counts = Label::key_with(
        "app.settings.memory.counts",
        &[("notes", &notes), ("tasks", &tasks)],
    );
    let row = cx.ui.add(
        card,
        Row::new(k("app.settings.memory.open"))
            .sublabel(counts)
            .last(),
    )?;
    let open = IconButton::new(IconId::Forward, k("app.settings.memory.open"));
    cx.act(row, open, Act::MemoryOpen)?;
    Ok(())
}
