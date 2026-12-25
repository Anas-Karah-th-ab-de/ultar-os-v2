//! Sharing › "Test your application" (draft board *SettingsAppTest*, OFFEN-PLAN 5.16): the
//! address of an application of one's own and more ports, "Test" – an administrator confirms
//! what is tested in the system dialog –, the test while it runs with "Stop", and what was
//! found: how much it matters, what, where and what helps. Places and names from outside are
//! data.

use super::{k, muted, pages, section, shell, spec, Cx};
use crate::action::Act;
use crate::i18n;
use crate::state::app_test::AppTestView;
use crate::state::SubPage;
use ultar_bus::messages::apptest::{Finding, JournalLine, Phase, TestState, Weight};
use ultar_i18n::numbers::format_uint;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight as FontWeight;
use ultar_ui::tokens::{typography, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Badge, BarEdge, Button, ButtonVariant, Card, InfoBar, Label, Row, Text, TextField, Tone,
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

/// The wish: the address, more ports and "Test".
fn wish(cx: &mut Cx<'_>, content: NodeId, view: &AppTestView) -> Result<(), UiError> {
    let title = k("app.settings.apptest.new");
    let sub = Some(k("app.settings.apptest.new.sub"));
    let (card, _) = section(cx.ui, content, Sizing::AUTO, title, sub)?;
    let form = Flex::column()
        .gap(Space::S12)
        .padding(Padding::all(Space::S16));
    let form = cx.ui.add(card, form)?;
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
        let one = cx.ui.add(form, Flex::column().gap(Space::S4))?;
        cx.ui.add(one, Text::new(k(key)).spec(spec::small()))?;
        nodes.push(cx.act(one, field(key, example, typed), act)?);
    }
    let start = Button::new(k("app.settings.apptest.start"))
        .icon(IconId::Shield)
        .variant(ButtonVariant::Primary);
    // as wide as its words, on a phone as wide as the page
    let place = match shell::compact(cx.ui) {
        true => form,
        false => cx.ui.add(form, Flex::row())?,
    };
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

/// The question that waits, or the test that runs.
fn now(cx: &mut Cx<'_>, content: NodeId, state: TestState) -> Result<(), UiError> {
    match state.phase {
        Phase::Asking => {
            let bar = InfoBar::new(Tone::Info, k("app.settings.apptest.asking"))
                .message(k("app.settings.apptest.asking.sub"));
            cx.ui.add(content, bar).map(|_| ())
        }
        Phase::Running => {
            let card = cx.ui.add(content, Card::new())?;
            let lang = cx.tr.lang();
            let number = |n: u32| format_uint(n.into(), lang);
            let (sent, most) = (number(state.sent), number(state.approved));
            let found = number(state.findings);
            let args = [("sent", &*sent), ("most", &*most), ("found", &*found)];
            let count = Label::key_with("app.settings.apptest.count", &args);
            let row = Row::new(k("app.settings.apptest.running")).sublabel(count);
            let row = cx.ui.add(card, row.last())?;
            let stop = Button::new(k("app.settings.apptest.stop")).variant(ButtonVariant::Danger);
            cx.act(row, stop, Act::TestStop).map(|_| ())
        }
        _ => Ok(()),
    }
}

/// One thing that was found: how much it matters and what, where, and what helps.
fn finding(cx: &mut Cx<'_>, card: NodeId, f: &Finding) -> Result<(), UiError> {
    let column = Flex::column()
        .gap(Space::S4)
        .padding(Padding::symmetric(Space::S16, Space::S12));
    let item = cx.ui.add(card, Card::rule(BarEdge::Bottom).flex(column))?;
    let head = Flex::row().gap(Space::S8).cross(CrossAlign::Center);
    let head = cx.ui.add(item, head)?;
    let (word, tone) = weight(f.weight);
    cx.ui.add(head, Badge::new(k(word)).tone(tone))?;
    let what = Text::new(i18n::label(&f.what, cx.tr))
        .spec(TextSpec::new(typography::BODY).weight(FontWeight::Medium));
    cx.ui.add_sized(head, what, Sizing::grow(1))?;
    muted(cx.ui, item, Label::data(&f.place))?;
    cx.ui.add(
        item,
        Text::new(i18n::label(&f.advice, cx.tr)).spec(spec::small()),
    )?;
    Ok(())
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

/// The test that ended or runs: what was confirmed, what was found, the journal on demand.
fn report(cx: &mut Cx<'_>, content: NodeId, view: &AppTestView) -> Result<(), UiError> {
    let report = &view.report;
    if report.at == 0 {
        return Ok(());
    }
    let title = k("app.settings.apptest.last");
    let end = report.end.map(|end| i18n::label(&end.text(), cx.tr));
    let end = end.unwrap_or_else(|| k("app.settings.apptest.running"));
    let (card, _) = section(cx.ui, content, Sizing::AUTO, title, Some(end))?;
    for app in &report.apps {
        cx.ui.add(card, Row::new(Label::data(app)))?;
    }
    for f in &report.findings {
        finding(cx, card, f)?;
    }
    if report.findings.is_empty() && report.end.is_some() {
        let none = Row::new(k("app.settings.apptest.nothing"));
        cx.ui
            .add(card, none.sublabel(k("app.settings.apptest.nothing.sub")))?;
    }
    let number = format_uint(report.sent.into(), cx.tr.lang());
    let sent = Label::key_with("app.settings.apptest.sent", &[("sent", &number)]);
    let open = view.journal && !report.journal.is_empty();
    let row = Row::new(k("app.settings.apptest.journal")).sublabel(sent);
    let row = cx.ui.add(card, if open { row } else { row.last() })?;
    let word = match open {
        true => "app.settings.apptest.journal.hide",
        false => "app.settings.apptest.journal.show",
    };
    let show = Button::new(k(word)).variant(ButtonVariant::Quiet);
    cx.act(row, show, Act::TestJournal)?;
    if open {
        journal(cx, card, &report.journal)?;
    }
    Ok(())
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
