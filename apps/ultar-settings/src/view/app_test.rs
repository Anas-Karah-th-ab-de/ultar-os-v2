//! Sharing › "Test your application" (draft boards *SettingsAppTest*, *CompactAppTest*, OFFEN-PLAN
//! 5.16): the address of an application of one's own and more ports, "Test" – an administrator
//! confirms what is tested in the system dialog –, the test while it runs with "Stop", and what was
//! found: what, where, what helps and how much it matters. Places and names from outside are data.

use super::line::line;
use super::{k, muted, narrow, pages, section, shell, spec, Cx};
use crate::action::Act;
use crate::i18n;
use crate::state::app_test::AppTestView;
use crate::state::SubPage;
use ultar_bus::messages::apptest::{End, Finding, JournalLine, Phase, Report, TestState, Weight};
use ultar_i18n::numbers::format_uint;
use ultar_i18n::Translator;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Badge, Button, ButtonVariant, Card, InfoBar, Label, Progress, Row, Text, TextField, Tone,
};

/// Longest address and list of ports typed.
const MAX_TYPED: usize = 400;
/// Decisions of the gate shown at most (the newest).
const MAX_LINES: usize = 60;

/// The word and tone of a weight.
pub fn weight(weight: Weight) -> (&'static str, Tone) {
    match weight {
        Weight::High => ("app.settings.apptest.weight.high", Tone::Danger),
        Weight::Medium => ("app.settings.apptest.weight.medium", Tone::Warning),
        Weight::Low => ("app.settings.apptest.weight.low", Tone::Info),
        Weight::Info => ("app.settings.apptest.weight.info", Tone::Neutral),
    }
}

/// The row on the Sharing page that leads here (nothing without the service).
pub(crate) fn entry(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let view = &cx.state.more.developer.test;
    let Some(state) = view.state else {
        return Ok(());
    };
    let says = match state.phase {
        Phase::None => k("app.settings.apptest.never"),
        Phase::Asking => k("app.settings.apptest.asking"),
        Phase::Running => k("app.settings.apptest.running"),
        Phase::Ended(end) => i18n::label(&end.text(), cx.tr),
    };
    pages::entry(
        cx,
        content,
        ("app.settings.apptest.title", "app.settings.apptest.sub"),
        ("app.settings.apptest.open", says),
        SubPage::AppTest,
    )
}

/// The wish: the address, more ports and "Test", in one line where the page is wide enough.
fn wish(cx: &mut Cx<'_>, content: NodeId, view: &AppTestView) -> Result<(), UiError> {
    let title = k("app.settings.apptest.new");
    let sub = Some(k("app.settings.apptest.new.sub"));
    let (card, _) = section(cx.ui, content, Sizing::AUTO, title, sub)?;
    let form = Flex::column()
        .gap(Space::S12)
        .padding(Padding::all(Space::S16));
    let form = cx.ui.add(card, form)?;
    let (fields, width) = match narrow(cx.ui) {
        true => (Flex::column(), Sizing::AUTO),
        false => (Flex::row().cross(CrossAlign::End), Sizing::grow(1)),
    };
    let fields = cx.ui.add(form, fields.gap(Space::S12))?;
    let field = |key: &str, example: &str, typed: &str| {
        let field = TextField::new(k(key)).placeholder(Label::data(example));
        field.max_len(MAX_TYPED).text(typed)
    };
    let mut nodes = Vec::new();
    for (key, example, typed, act) in [
        (
            "app.settings.apptest.address",
            "https://shop.example",
            &view.address,
            Act::TestAddress,
        ),
        (
            "app.settings.apptest.ports",
            "22,8000-8009",
            &view.ports,
            Act::TestPorts,
        ),
    ] {
        let one = cx
            .ui
            .add_sized(fields, Flex::column().gap(Space::S4), width)?;
        cx.ui.add(one, Text::new(k(key)).spec(spec::small()))?;
        nodes.push(cx.act(one, field(key, example, typed), act)?);
    }
    let start = Button::new(k("app.settings.apptest.start")).variant(ButtonVariant::Primary);
    let place = of_its_words(cx, fields)?;
    nodes.push(cx.act(place, start, Act::TestStart)?);
    for node in nodes {
        cx.ui.set_disabled(node, view.busy())?;
    }
    if let Some(why) = &view.refused {
        let bar = InfoBar::new(Tone::Danger, i18n::label(why, cx.tr));
        cx.ui.add(form, bar)?;
    }
    Ok(())
}

/// Where a button in `parent` is as wide as its words; on a phone it is as wide as the page.
fn of_its_words(cx: &mut Cx<'_>, parent: NodeId) -> Result<NodeId, UiError> {
    match shell::compact(cx.ui) {
        true => Ok(parent),
        false => cx.ui.add(parent, Flex::row()),
    }
}

/// The question that waits, or the test that runs.
fn now(cx: &mut Cx<'_>, content: NodeId, state: TestState) -> Result<(), UiError> {
    match state.phase {
        Phase::Asking => {
            let bar = InfoBar::new(Tone::Info, k("app.settings.apptest.asking"))
                .message(k("app.settings.apptest.asking.sub"));
            cx.ui.add(content, bar).map(|_| ())
        }
        Phase::Running => running(cx, content, state),
        _ => Ok(()),
    }
}

/// The test while it runs: how far it is, and "Stop".
fn running(cx: &mut Cx<'_>, content: NodeId, state: TestState) -> Result<(), UiError> {
    let card = cx.ui.add(content, Card::new())?;
    let column = Flex::column()
        .gap(Space::S12)
        .padding(Padding::all(Space::S16));
    let column = cx.ui.add(card, column)?;
    let title = "app.settings.apptest.running";
    cx.ui.add(column, Text::new(k(title)))?;
    let number = |n: u32| format_uint(n.into(), cx.tr.lang());
    let (sent, most) = (number(state.sent), number(state.approved));
    let args = [("sent", &*sent), ("most", &*most)];
    let count = Label::key_with("app.settings.apptest.count", &args);
    muted(cx.ui, column, count.count("found", state.findings.into()))?;
    let part = state.sent as f32 / state.approved.max(1) as f32;
    let bar = Progress::new(k(title)).value(part.min(1.0));
    cx.ui.add(column, bar)?;
    let place = of_its_words(cx, column)?;
    let stop = Button::new(k("app.settings.apptest.stop"));
    cx.act(place, stop, Act::TestStop).map(|_| ())
}

/// One thing that was found: what, below it where and what helps, at the end how much it matters.
fn finding(cx: &mut Cx<'_>, card: NodeId, f: &Finding, last: bool) -> Result<(), UiError> {
    let advice = i18n::label(&f.advice, cx.tr);
    let args = [("place", &*f.place), ("advice", &*advice.resolve(cx.tr))];
    let sub = Label::key_with("app.settings.apptest.finding", &args);
    let what = i18n::label(&f.what, cx.tr);
    let row = line(cx, card, None, (what, Some(sub)), last)?;
    let (word, tone) = weight(f.weight);
    let badge = Badge::new(k(word)).tone(tone).with_icon();
    cx.ui.add(row, badge).map(|_| ())
}

/// The decisions of the gate, the newest [`MAX_LINES`].
fn journal(cx: &mut Cx<'_>, card: NodeId, lines: &[JournalLine]) -> Result<(), UiError> {
    let lines = &lines[lines.len().saturating_sub(MAX_LINES)..];
    for (n, l) in lines.iter().enumerate() {
        let at = format_uint(l.at_ms, cx.tr.lang());
        let row = Row::new(Label::data(&format!("{at} ms · {}", l.place)));
        let row = row.sublabel(i18n::label(&l.decision, cx.tr));
        let row = if n + 1 == lines.len() {
            row.last()
        } else {
            row
        };
        cx.ui.add(card, row)?;
    }
    Ok(())
}

/// The line under the title of a report: how many requests, and how it ended when it did not go
/// through.
fn summary(report: &Report, tr: &Translator) -> Label {
    let sent = Label::key_count("app.settings.apptest.sent", "sent", report.sent.into());
    match report.end {
        None => k("app.settings.apptest.running"),
        Some(End::Done) => sent,
        Some(end) => {
            let end = i18n::label(&end.text(), tr);
            let args = [("end", &*end.resolve(tr)), ("sent", &*sent.resolve(tr))];
            Label::key_with("app.settings.apptest.ended", &args)
        }
    }
}

/// The test that ended or runs: what was confirmed, what was found, the journal on demand.
fn report(cx: &mut Cx<'_>, content: NodeId, view: &AppTestView) -> Result<(), UiError> {
    let report = &view.report;
    if report.at == 0 {
        return Ok(());
    }
    let title = k("app.settings.apptest.last");
    let sub = Some(summary(report, cx.tr));
    let (card, header) = section(cx.ui, content, Sizing::AUTO, title, sub)?;
    let open = view.journal && !report.journal.is_empty();
    if !report.journal.is_empty() {
        let word = match open {
            true => "app.settings.apptest.journal.hide",
            false => "app.settings.apptest.journal",
        };
        cx.act(header, Button::new(k(word)), Act::TestJournal)?;
    }
    let nothing = report.findings.is_empty() && report.end.is_some();
    // the last of all these lines has no rule under it
    let mut left = report.apps.len() + report.findings.len() + usize::from(nothing);
    left += usize::from(open);
    let mut is_last = || {
        left -= 1;
        left == 0
    };
    for app in &report.apps {
        let row = Row::new(Label::data(app));
        let row = if is_last() { row.last() } else { row };
        cx.ui.add(card, row)?;
    }
    for f in &report.findings {
        finding(cx, card, f, is_last())?;
    }
    if nothing {
        let words = (
            k("app.settings.apptest.nothing"),
            Some(k("app.settings.apptest.nothing.sub")),
        );
        line(cx, card, None, words, is_last())?;
    }
    match open {
        true => journal(cx, card, &report.journal),
        false => Ok(()),
    }
}

/// Builds the page.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let title = k("app.settings.apptest.title");
    pages::head(cx, content, title, k("app.settings.apptest.sub"))?;
    let view = cx.state.more.developer.test.clone();
    let Some(state) = view.state else {
        let bar = InfoBar::new(Tone::Warning, k("app.settings.apptest.unavailable"));
        return cx.ui.add(content, bar).map(|_| ());
    };
    let own = InfoBar::new(Tone::Warning, k("app.settings.apptest.own"))
        .message(k("app.settings.apptest.own.sub"));
    cx.ui.add(content, own)?;
    wish(cx, content, &view)?;
    now(cx, content, state)?;
    report(cx, content, &view)
}
