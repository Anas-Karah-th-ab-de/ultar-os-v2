//! "What the helper knows" (boards HelperMemory, CompactHelperMemory; OFFEN-PLAN 5.3a): the
//! notes and tasks the helper keeps because the person asked it to, each with "Change" (one
//! line in place) and "Forget"; "Forget all" for both lists. Forgetting asks first. The words
//! are the person's own data and are shown as text; the helper itself cannot change this list.
//! How near each entry is shows the picture of rings beside the lists (`memory_rings.rs`).
//! On Settings › Assistant a section leads here.

use super::memory_rings::{self, ring_of};
use super::{k, muted, section, shell, spec, Cx};
use crate::action::Act;
use crate::state::State;
use ultar_bus::messages::agent_memory::{MemoryKind, MemoryList, MAX_ENTRY};
use ultar_i18n::session::{date, moment};
use ultar_i18n::{tz, Date, Translator};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::tokens::{size, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Badge, Button, ButtonVariant, Card, IconButton, InfoBar, Label, Row, Text, TextField, Tone,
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
    /// A note: when the helper last needed it.
    pub used: Option<u64>,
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
        used: n.used,
    });
    let tasks = list.tasks.iter().map(|t| Shown {
        kind: MemoryKind::Task,
        id: t.id,
        text: t.text.clone(),
        at: t.at,
        done: t.done,
        due: t.due,
        used: None,
    });
    notes.chain(tasks).collect()
}

/// "Kept on …" / "due on …": the moment as the person reads it (data).
pub(super) fn when(secs: u64, tr: &Translator) -> String {
    moment(i64::try_from(secs).unwrap_or(i64::MAX), tr)
}

/// "Last needed on …": only the day, the helper keeps no more.
fn day(secs: u64, tr: &Translator) -> String {
    let unix = i64::try_from(secs).unwrap_or(i64::MAX);
    let day = Date::from_unix_seconds(unix, tz::session_offset(unix));
    day.map_or_else(|_| String::new(), |day| date(day, tr))
}

fn meta(e: &Shown, tr: &Translator) -> Label {
    let kept = when(e.at, tr);
    match (e.kind, e.done, e.due) {
        (MemoryKind::Task, true, _) => k("app.settings.memory.task.done"),
        (MemoryKind::Task, false, Some(due)) => {
            Label::key_with("app.settings.memory.task.due", &[("when", &when(due, tr))])
        }
        _ => match e.used {
            Some(used) => {
                let both = [("when", kept.as_str()), ("used", &day(used, tr))];
                Label::key_with("app.settings.memory.kept_used", &both)
            }
            None => Label::key_with("app.settings.memory.kept", &[("when", &kept)]),
        },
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
    let mut row = Row::new(Label::data(&e.text)).sublabel(meta(e, cx.tr));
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

/// One list with the entries `mine`, each with its number on the page.
fn list(
    cx: &mut Cx<'_>,
    parent: NodeId,
    mine: &[(usize, &Shown)],
    kind: MemoryKind,
    keys: (&str, &str),
) -> Result<(), UiError> {
    let (card, _) = section(cx.ui, parent, Sizing::AUTO, k(keys.0), Some(k(keys.1)))?;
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
    let own = InfoBar::new(Tone::Info, k("app.settings.memory.hint.own"))
        .message(k("app.settings.memory.hint.own.sub"));
    cx.ui.add(parent, own)?;
    Ok(())
}

/// Both lists, or only what is on the chosen ring at `now` (a list with nothing on it is left
/// out then).
fn lists(cx: &mut Cx<'_>, parent: NodeId, all: &[Shown], now: u64) -> Result<(), UiError> {
    let notes = ("app.settings.memory.notes", "app.settings.memory.notes.sub");
    let tasks = ("app.settings.memory.tasks", "app.settings.memory.tasks.sub");
    let ring = cx.state.status.helper.ring;
    let on = |e: &Shown| ring.is_none_or(|ring| ring_of(e, now) == ring);
    if let Some(ring) = ring.filter(|_| shell::compact(cx.ui)) {
        // (the rings are below, off the screen)
        memory_rings::only(cx, parent, ring)?;
    }
    let mut any = false;
    for (kind, keys) in [(MemoryKind::Note, notes), (MemoryKind::Task, tasks)] {
        let every = all.iter().enumerate();
        let mine: Vec<(usize, &Shown)> = every.filter(|(_, e)| e.kind == kind && on(e)).collect();
        if ring.is_none() || !mine.is_empty() {
            any = true;
            list(cx, parent, &mine, kind, keys)?;
        }
    }
    if !any {
        let card = cx.ui.add(parent, Card::new())?;
        let none = Row::new(k("app.settings.memory.ring.none")).last();
        cx.ui.add(card, none)?;
    }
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
    let (compact, now) = (shell::compact(cx.ui), memory_rings::now());
    if compact {
        lists(cx, content, &all, now)?;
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
            memory_rings::card(cx, content, &all, now)?;
        }
        return Ok(());
    }
    let columns = Flex::row().gap(Space::S16).cross(CrossAlign::Start);
    let columns = cx.ui.add(content, columns)?;
    let column = Flex::column().gap(Space::S16);
    let column = cx.ui.add_sized(columns, column, Sizing::grow(1))?;
    lists(cx, column, &all, now)?;
    let side = Flex::column().gap(Space::S12);
    let side = cx.ui.add_sized(columns, side, Sizing::width(HINTS_WIDTH))?;
    if !all.is_empty() {
        memory_rings::card(cx, side, &all, now)?;
    }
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
