//! The steps of a request on the helper's sheet (UI plan §3.4, S31): every step with its
//! state – done ✓, running, waiting for you, failed with the reason – and the earlier
//! requests with how each went. Requests and details are data.

use super::calendar::label_of;
use super::helper::area_icon;
use super::{Target, View};
use crate::dialog::view::asker_name;
use crate::model::helper::{verdict, Helper, Live, Turn};
use ultar_bus::messages::agent::{Area, Step, StepOutcome, Why};
use ultar_bus::messages::agent_words::{parts, words_of};
use ultar_bus::{Text as BusText, TextArg};
use ultar_dialog_core::named::told;
use ultar_i18n::Translator;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, TextAlign, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{Badge, Button, Card, Icon, InfoBar, Label, Text, Tone};

/// Earlier requests listed under the open one (the whole log is in Settings).
pub const EARLIER: usize = 5;
/// Longest detail of a step shown (characters).
const DETAIL: usize = 60;

/// Word and tone of how a step went.
pub fn outcome(outcome: StepOutcome) -> (&'static str, Tone) {
    match outcome {
        StepOutcome::Done => ("desk.helper.step.done", Tone::Success),
        StepOutcome::Failed => ("desk.helper.step.failed", Tone::Danger),
        StepOutcome::NotConfirmed => ("desk.helper.step.unconfirmed", Tone::Warning),
        StepOutcome::NotAllowed => ("desk.helper.step.refused", Tone::Danger),
    }
}

/// Why a step did not happen (`None`: it was done).
pub fn reason(step: &Step) -> Option<&'static str> {
    match (step.outcome, step.why) {
        (StepOutcome::Done, _) => None,
        (StepOutcome::Failed, Why::NoFile) => Some("desk.helper.why.no_file"),
        (StepOutcome::Failed, Why::Unsaid) => Some("desk.helper.why.failed"),
        (StepOutcome::NotConfirmed, _) => Some("desk.helper.why.unconfirmed"),
        (StepOutcome::NotAllowed, _) => Some("desk.helper.why.refused"),
    }
}

/// The sign before a step: a check for done, a warning or an error otherwise.
pub fn state_icon(outcome: StepOutcome) -> IconId {
    match outcome {
        StepOutcome::Done => IconId::Check,
        StepOutcome::NotConfirmed => IconId::Warning,
        StepOutcome::Failed | StepOutcome::NotAllowed => IconId::Error,
    }
}

fn muted(label: Label) -> Text {
    Text::new(label)
        .spec(TextSpec::new(TypeSize::S13))
        .color(ColorRole::TextMuted)
}

fn row(view: &mut View, list: NodeId, icon: IconId) -> Result<NodeId, UiError> {
    let row = Flex::row().cross(CrossAlign::Center).gap(Space::S8);
    let row = view.ui.add(list, row)?;
    view.ui.add(row, Icon::new(icon).small())?;
    Ok(row)
}

/// What the step was about: a setting or a switch in the words the system asks for it, an app by
/// its name – never an id (plan B6) –, else what the helper wrote down.
fn about(step: &Step, tr: &Translator) -> String {
    let say = |text: &BusText| label_of(text, tr).resolve(tr).into_owned();
    if let Some(words) = told(step, &|_| None, &say) {
        return words;
    }
    // (an app of the system is called by its last part: "files")
    if step.area == Area::Apps && !step.detail.contains(['.', ',']) {
        let name = asker_name(&format!("app.{}", step.detail), tr);
        if name != tr.t(crate::model::apps::UNKNOWN_APP_KEY) {
            return name;
        }
    }
    asker_name(&step.detail, tr)
}

fn step(view: &mut View, list: NodeId, step: &Step, tr: &Translator) -> Result<(), UiError> {
    let row = row(view, list, state_icon(step.outcome))?;
    let icon = Icon::new(area_icon(step.area)).small();
    view.ui.add(row, icon.color(ColorRole::TextMuted))?;
    let area = format!("desk.helper.area.{}", step.area.id());
    let area =
        Text::new(Label::key(area)).spec(TextSpec::new(TypeSize::S15).weight(Weight::Semibold));
    view.ui.add(row, area)?;
    let detail: String = about(step, tr).chars().take(DETAIL).collect();
    view.ui
        .add_sized(row, muted(Label::data(&detail)), Sizing::grow(1))?;
    let (key, tone) = outcome(step.outcome);
    view.ui.add(row, Badge::new(Label::key(key)).tone(tone))?;
    if let Some(why) = reason(step) {
        view.ui.add(list, muted(Label::key(why)))?;
    }
    Ok(())
}

/// What waits, in the person's language where the helper has a text for it. A text that
/// names what the action is used on (receiver, words, file) is the system dialog's: the
/// progress carries only the tool, so the sheet says the action in general and the dialog
/// in its frame shows the exact content – never a placeholder.
pub fn waiting_what(tool: &str, tr: &Translator) -> Label {
    let key = format!("agent.action.{tool}");
    if tr.has(&key) && !tr.t(&key).contains("{arg") {
        Label::key(key)
    } else {
        Label::key("desk.helper.waiting.dialog")
    }
}

/// The row after the steps while the request runs; `loading`: its model is not loaded yet.
fn live(
    view: &mut View,
    list: NodeId,
    live: &Live,
    loading: bool,
    tr: &Translator,
) -> Result<(), UiError> {
    match live {
        Live::Running => {
            let row = row(view, list, IconId::Clock)?;
            let text = muted(Label::key(if loading {
                "desk.helper.thinking.loading"
            } else {
                "desk.helper.thinking"
            }));
            view.ui.add_sized(row, text, Sizing::grow(1))?;
            let badge = Badge::new(Label::key("desk.helper.step.running")).tone(Tone::Info);
            view.ui.add(row, badge)?;
        }
        Live::Waiting(tool) => {
            let bar = InfoBar::new(Tone::Warning, Label::key("desk.helper.waiting"))
                .message(waiting_what(tool, tr));
            view.ui.add(list, bar)?;
            let row = row(view, list, IconId::Warning)?;
            let badge = Badge::new(Label::key("desk.helper.step.waiting")).tone(Tone::Warning);
            view.ui.add(row, badge)?;
            view.ui
                .add(list, muted(Label::key("desk.helper.waiting.text")))?;
        }
    }
    Ok(())
}

fn bubble() -> Flex {
    Flex::column()
        .gap(Space::S8)
        .padding(Padding::symmetric(Space::S16, Space::S12))
}

/// The answer: the words of a model part by part, a heading stands out, then what stands beside
/// them (a warning, the sources).
fn answer(view: &mut View, reply: NodeId, said: &BusText, tr: &Translator) -> Result<(), UiError> {
    if words_of(said).is_none() {
        // a sentence of the helper or of this sheet
        return view
            .ui
            .add(reply, Text::new(label_of(said, tr)))
            .map(|_| ());
    }
    let say = |text: &BusText| label_of(text, tr).resolve(tr).into_owned();
    for part in parts(said, &say) {
        let text = Text::new(Label::data(&part.text));
        let strong = text.spec.weight(Weight::Semibold);
        view.ui
            .add(reply, if part.strong { text.spec(strong) } else { text })?;
    }
    Ok(())
}

/// One request: what was asked as the person's bubble at the end side, then one card with
/// every step and the running row or the answer. `loading`: the model it waits for is not
/// loaded yet.
pub fn turn(
    view: &mut View,
    card: NodeId,
    turn: &Turn,
    loading: bool,
    tr: &Translator,
) -> Result<(), UiError> {
    let asked: String = turn.asked.chars().take(200).collect();
    let asked = Text::new(Label::data(&asked))
        .spec(
            TextSpec::new(TypeSize::S15)
                .weight(Weight::Semibold)
                .overflow(Overflow::Wrap),
        )
        .align(TextAlign::End);
    // indented from the start and aligned to the end: the person's side of the conversation
    let indent = Padding {
        start: Some(Space::S32),
        ..Padding::default()
    };
    let line = view.ui.add(card, Flex::column().padding(indent))?;
    let own = Card {
        raised: true,
        ..Card::new().flex(bubble())
    };
    let own = view.ui.add(line, own)?;
    view.ui.add(own, asked)?;
    let live_now = Helper::live(turn);
    if turn.steps.is_empty() && turn.said.is_none() && live_now.is_none() {
        return Ok(());
    }
    let reply = view.ui.add(card, Card::new().flex(bubble()))?;
    if !turn.steps.is_empty() {
        let list = view.ui.add(reply, Flex::column().gap(Space::S4))?;
        for s in &turn.steps {
            step(view, list, s, tr)?;
        }
    }
    // the words so far stand where the answer will stand, and grow into it
    if let (Some(words), None, None) = (&turn.saying, &turn.said, &turn.waiting) {
        let said = BusText::key("agent.says").with(TextArg::Verbatim(words.clone()));
        return answer(view, reply, &said, tr);
    }
    match (&turn.said, live_now) {
        (Some(said), _) => answer(view, reply, said, tr)?,
        (None, Some(now)) => live(view, reply, &now, loading, tr)?,
        (None, None) => {}
    }
    Ok(())
}

/// The earlier requests, newest first, each with how it went; the whole log opens Settings.
pub fn earlier(
    view: &mut View,
    card: NodeId,
    helper: &Helper,
    shown: usize,
) -> Result<(), UiError> {
    let older: Vec<&Turn> = helper.earlier(shown, EARLIER).collect();
    if older.is_empty() {
        return Ok(());
    }
    let head = Text::new(Label::key("desk.helper.earlier"))
        .spec(TextSpec::new(TypeSize::S13).weight(Weight::Semibold))
        .color(ColorRole::TextMuted);
    view.ui.add(card, head)?;
    let list = view.ui.add(card, Flex::column().gap(Space::S4))?;
    for t in older {
        let row = Flex::row().cross(CrossAlign::Center).gap(Space::S8);
        let row = view.ui.add(list, row)?;
        let asked: String = t.asked.chars().take(80).collect();
        view.ui
            .add_sized(row, muted(Label::data(&asked)), Sizing::grow(1))?;
        if let Some(went) = verdict(t) {
            let (key, tone) = outcome(went);
            view.ui.add(row, Badge::new(Label::key(key)).tone(tone))?;
        }
    }
    let all = view
        .ui
        .add(card, Button::new(Label::key("desk.helper.earlier.all")))?;
    view.mark(all, Target::HelperLog);
    Ok(())
}
