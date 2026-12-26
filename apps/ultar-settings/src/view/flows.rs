//! Settings › Assistant › Routines (board *HelperFlows*, OFFEN-PLAN 5.10): the routines with
//! on/off and their page, "New routine" with the four triggers – a folder is chosen in Files,
//! never typed, and the message trigger warns that the message's words never become a command.
//! Names and steps are data the person wrote; what a step does is said as the system dialog says it
//! (`ultar_dialog_core::named`), and a routine that came to a stand says where and why.

use super::dialog::{plain, Spec};
use super::memory::when;
use super::place::as_told;
use super::{k, muted, section, Cx, View};
use crate::action::Act;
use crate::i18n::label;
use crate::state::flows::{TriggerKind, TRIGGERS};
use crate::state::State;
use std::borrow::Cow;
use ultar_bus::messages::agent_flows::{FlowInfo, FlowStuck, FlowTrigger};
use ultar_dialog_core::named;
use ultar_dialog_core::shown::Drives;
use ultar_i18n::Translator;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Sizing};
use ultar_ui::text::plain_name;
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Dialog, IconButton, InfoBar, Label, RadioGroup, RadioLayout, Row,
    Switch, Text, Tone,
};

/// Most routines shown.
pub const MAX_SHOWN: usize = 50;

/// The kind of a trigger as a key word and its one argument (minutes, time, folder name).
pub fn trigger_parts(t: &FlowTrigger) -> (&'static str, String) {
    match t {
        FlowTrigger::Manual => ("manual", String::new()),
        FlowTrigger::Every { minutes } => ("every", minutes.to_string()),
        FlowTrigger::Daily { minute } => ("daily", format!("{}:{:02}", minute / 60, minute % 60)),
        FlowTrigger::Message => ("message", String::new()),
        FlowTrigger::Device => ("device", String::new()),
        FlowTrigger::Folder { name, .. } => ("folder", name.clone()),
    }
}

/// The routine's trigger in the person's words.
pub fn trigger_label(t: &FlowTrigger) -> Label {
    let (kind, arg) = trigger_parts(t);
    Label::key_with(format!("app.settings.flows.when.{kind}"), &[("arg", &arg)])
}

/// Where a routine came to a stand: "Stopped at step 1 on …" and why.
fn stand(at: &FlowStuck, tr: &Translator) -> String {
    let (when, step) = (when(at.at, tr), at.step.to_string());
    let args = [("when", when.as_str()), ("step", step.as_str())];
    let said = Label::key_with("app.settings.flows.stuck", &args);
    format!("{} {}", said.resolve(tr), label(&at.why, tr).resolve(tr))
}

/// One routine with "Delete": when it runs, what each step does, and where it came to a stand.
pub(super) fn opened(state: &State, n: usize, tr: &Translator) -> Spec {
    let flow = state.status.helper.flows.flows().get(n);
    let say = |text: &ultar_bus::Text| label(text, tr).resolve(tr).into_owned();
    let told = as_told(&state.more.drives);
    let drives = Drives { told: &told, tr };
    let steps = flow.map_or_else(String::new, |f| named::steps(&f.steps, drives, &say));
    let (kind, arg) = flow.map_or(("manual", String::new()), |f| trigger_parts(&f.trigger));
    let name = flow.map_or(Cow::Borrowed(""), |f| plain_name(&f.name));
    let text = Label::key_with(
        format!("app.settings.flows.open.text.{kind}"),
        &[("name", &name), ("steps", &steps), ("arg", &arg)],
    );
    let text = match flow.and_then(|f| f.stuck.as_ref()) {
        Some(at) => Label::data(&format!("{}\n\n{}", text.resolve(tr), stand(at, tr))),
        None => text,
    };
    plain(
        "app.settings.flows.open.title",
        text,
        "app.settings.flows.delete",
        &[],
        true,
    )
}

/// The row on the Assistant page that opens Routines.
pub(crate) fn entry(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    if cx.state.status.helper.flows.list.is_none() {
        return Ok(());
    }
    let (card, _) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.flows.title"),
        Some(k("app.settings.flows.sub")),
    )?;
    let n = cx.state.status.helper.flows.flows().len().to_string();
    let row = Row::new(k("app.settings.flows.title"))
        .sublabel(Label::key_with("app.settings.flows.count", &[("n", &n)]))
        .last();
    let row = cx.ui.add(card, row)?;
    let open = IconButton::new(IconId::Forward, k("app.settings.flows.open_page"));
    cx.act(row, open, Act::FlowsOpen).map(|_| ())
}

fn flow_row(
    cx: &mut Cx<'_>,
    card: NodeId,
    i: usize,
    f: &FlowInfo,
    last: bool,
) -> Result<(), UiError> {
    let mut sub = trigger_label(&f.trigger).resolve(cx.tr).into_owned();
    if !f.agreed {
        let waits = k("app.settings.flows.not_agreed.short")
            .resolve(cx.tr)
            .into_owned();
        sub = format!("{sub} · {waits}");
    }
    if let Some(at) = &f.stuck {
        sub = format!("{sub}\n{}", stand(at, cx.tr));
    }
    let shown: String = plain_name(&f.name).chars().take(60).collect();
    let mut row = Row::new(Label::data(&shown)).sublabel(Label::data(&sub));
    if last {
        row = row.last();
    }
    let row = cx.ui.add(card, row)?;
    let end = cx
        .ui
        .add(row, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    cx.act(
        end,
        Switch::new(Label::data(&shown), f.on),
        Act::FlowToggle(i),
    )?;
    let what = Label::key_with("app.settings.flows.open", &[("name", &shown)]);
    cx.act(
        end,
        IconButton::new(IconId::Forward, what),
        Act::FlowOpen(i),
    )
    .map(|_| ())
}

/// The page.
pub(crate) fn page(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let head = cx.ui.add(
        content,
        Flex::row().gap(Space::S8).cross(CrossAlign::Center),
    )?;
    let back = IconButton::new(IconId::Back, k("app.settings.flows.back"));
    cx.act(head, back, Act::FlowsBack)?;
    cx.ui.add(
        head,
        Text::new(k("app.settings.flows.page")).spec(super::spec::page_title()),
    )?;
    let Some(list) = cx.state.status.helper.flows.list.clone() else {
        let error = cx.state.status.helper.flows.error.clone();
        let error = error.unwrap_or_else(|| ultar_bus::Text::key("app.settings.error.unavailable"));
        let bar = InfoBar::new(Tone::Warning, k("app.settings.flows.unavailable"))
            .message(label(&error, cx.tr));
        return cx.ui.add(content, bar).map(|_| ());
    };
    if list.kept_nowhere {
        return muted(cx.ui, content, k("app.settings.flows.nowhere")).map(|_| ());
    }
    let (card, head) = section(
        cx.ui,
        content,
        Sizing::AUTO,
        k("app.settings.flows.list"),
        Some(k("app.settings.flows.list.sub")),
    )?;
    let new = Button::new(k("app.settings.flows.new"))
        .icon(IconId::Plus)
        .variant(ButtonVariant::Primary);
    cx.act(head, new, Act::FlowNew)?;
    let shown: Vec<FlowInfo> = list.flows.iter().take(MAX_SHOWN).cloned().collect();
    if shown.is_empty() {
        return cx
            .ui
            .add(card, Row::new(k("app.settings.flows.none")).last())
            .map(|_| ());
    }
    for (i, f) in shown.iter().enumerate() {
        flow_row(cx, card, i, f, i + 1 == shown.len())?;
    }
    Ok(())
}

fn trigger_word(t: TriggerKind) -> &'static str {
    match t {
        TriggerKind::Time => "time",
        TriggerKind::Folder => "folder",
        TriggerKind::Device => "device",
        TriggerKind::Message => "message",
    }
}

/// The watched folder by its name, and "Choose…" (the picker opens).
fn folder_row(
    ui: &mut Ui,
    view: &mut View,
    id: NodeId,
    folder: Option<&(String, String)>,
) -> Result<(), UiError> {
    let row = ui.add(id, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    let watched = folder.map_or_else(
        || k("app.settings.flows.folder.none"),
        |(_, name)| Label::key_with("app.settings.flows.folder.watched", &[("folder", name)]),
    );
    ui.add_sized(row, Text::new(watched), Sizing::grow(1))?;
    let choose = ui.add(row, Button::new(k("app.settings.flows.folder.choose")))?;
    view.page.add(choose, Act::FlowFolder);
    Ok(())
}

/// The dialog "New routine: when does it run?" (the board's dialog).
pub(super) fn trigger_dialog(
    ui: &mut Ui,
    state: &State,
    view: &mut View,
    parent: NodeId,
) -> Result<(), UiError> {
    let draft = &state.status.helper.flows.draft;
    let dialog =
        Dialog::new(k("app.settings.flows.new.title")).flex(Flex::column().gap(Space::S16));
    let id = ui.add(parent, dialog)?;
    view.dialog = Some(id);
    muted(ui, id, k("app.settings.flows.new.text"))?;
    let options: Vec<Label> = TRIGGERS
        .iter()
        .map(|t| k(&format!("app.settings.flows.trigger.{}", trigger_word(*t))))
        .collect();
    let mut group =
        RadioGroup::new(k("app.settings.flows.trigger"), options).layout(RadioLayout::Cards);
    for (i, t) in TRIGGERS.iter().enumerate() {
        let detail = k(&format!(
            "app.settings.flows.trigger.{}.sub",
            trigger_word(*t)
        ));
        group = group.detail(i, detail);
    }
    let selected = TRIGGERS
        .iter()
        .position(|t| *t == draft.trigger)
        .unwrap_or(0);
    let group = ui.add(id, group.selected(selected))?;
    view.page.add(group, Act::FlowTrigger);
    if draft.trigger == TriggerKind::Message {
        ui.add(
            id,
            InfoBar::new(Tone::Warning, k("app.settings.flows.message.warn")),
        )?;
    }
    if draft.trigger == TriggerKind::Folder {
        folder_row(ui, view, id, draft.folder.as_ref())?;
    }
    if let Some(error) = state.dialog.as_ref().and_then(|d| d.error.as_ref()) {
        let text = label(error, ui.translator());
        ui.add(id, InfoBar::new(Tone::Danger, text))?;
    }
    let row = ui.add(id, Flex::row().gap(Space::S8).main(MainAlign::End).wrap())?;
    let cancel = ui.add(row, Button::new(k("app.settings.cancel")))?;
    view.page.add(cancel, Act::FlowCancel);
    let next = Button::new(k("app.settings.flows.next")).variant(ButtonVariant::Primary);
    let next = ui.add(row, next)?;
    view.page.add(next, Act::FlowNext);
    ui.set_default_action(id, Some(next))?;
    ui.set_cancel_action(id, Some(cancel))?;
    ui.open_dialog(id)?;
    ui.focus(group)
}
