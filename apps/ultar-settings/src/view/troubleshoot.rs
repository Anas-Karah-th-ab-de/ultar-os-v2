//! The problem solver of an area (UI plan L4, L6b, S18): every check with its result in plain
//! words – the cause marked, the checks after it waiting – and the button of its fix; "Solve
//! a problem" at the end of the area's page leads here ([`entry`]).

use super::{k, section, Cx};
use crate::action::Act;
use crate::areas::AREAS;
use crate::troubleshoot::{self, Verdict};
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Sizing};
use ultar_ui::tokens::{ColorRole, Space};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, Icon, IconButton, InfoBar, Label, Row, Text, Tone,
};

/// The row "Solve a problem" at the end of an area page that has a solver.
pub(crate) fn entry(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let id = AREAS.get(cx.state.area).map_or("", |a| a.id);
    if !troubleshoot::offered(id) {
        return Ok(());
    }
    let card = cx.ui.add(content, Card::new())?;
    let row = Row::new(k("app.settings.fix.title"))
        .sublabel(k("app.settings.fix.entry"))
        .last();
    let row = cx.ui.add(card, row)?;
    cx.act(
        row,
        Button::new(k("app.settings.fix.start")),
        Act::Troubleshoot,
    )?;
    Ok(())
}

/// The solver's page.
pub(crate) fn build(cx: &mut Cx<'_>, content: NodeId) -> Result<(), UiError> {
    let area = AREAS.get(cx.state.area).copied().unwrap_or(AREAS[0]);
    head(cx, content, &area.label_key())?;
    let Some(steps) = troubleshoot::run(cx.state, area.id) else {
        let error = cx
            .state
            .status
            .error
            .clone()
            .unwrap_or_else(|| ultar_bus::Text::key("app.settings.error.unavailable"));
        let bar = InfoBar::new(Tone::Warning, k("app.settings.fix.no_service"))
            .message(crate::i18n::label(&error, cx.tr));
        cx.ui.add(content, bar)?;
        return Ok(());
    };
    let cause = steps.iter().any(|s| s.verdict == Verdict::Problem);
    let summary = if cause {
        "app.settings.fix.found"
    } else {
        "app.settings.fix.all_ok"
    };
    let (card, _) = section(cx.ui, content, Sizing::AUTO, k(summary), None)?;
    let count = steps.len();
    for (n, step) in steps.iter().enumerate() {
        let mut row = Row::new(k(&step.name_key(area.id))).sublabel(k(&step.result_key(area.id)));
        if n + 1 == count {
            row = row.last();
        }
        let row = cx.ui.add(card, row)?;
        let end = cx
            .ui
            .add(row, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
        let (icon, colour, word) = match step.verdict {
            Verdict::Ok => (IconId::Check, ColorRole::Success, "app.settings.fix.ok"),
            Verdict::Problem => (
                IconId::Warning,
                ColorRole::Warning,
                "app.settings.fix.problem",
            ),
            Verdict::Waits => (IconId::Ring, ColorRole::TextMuted, "app.settings.fix.waits"),
        };
        cx.ui
            .add(end, Icon::new(icon).small().color(colour).name(k(word)))?;
        if let Some(fix) = &step.fix {
            let button = Button::new(k(fix.key())).variant(ButtonVariant::Primary);
            cx.act(end, button, Act::FixStep(n))?;
        }
    }
    if !cause {
        super::muted(cx.ui, content, k("app.settings.fix.still"))?;
    }
    Ok(())
}

/// The title with a back button to the area (on every size: the page lies below the area).
fn head(cx: &mut Cx<'_>, content: NodeId, area_key: &str) -> Result<(), UiError> {
    let touch = ultar_ui::tokens::size::TARGET_TOUCH_MIN;
    // the row grows with a title that wraps (never drawn over the breadcrumb)
    let row = cx.ui.add(
        content,
        Flex::row().gap(Space::S8).cross(CrossAlign::Center),
    )?;
    let back = IconButton::new(IconId::Back, k("app.settings.back"));
    cx.act_sized(
        row,
        back,
        Sizing::width(touch).with_height(touch),
        Act::Crumb(1),
    )?;
    let title = Label::key_with("app.settings.fix.page", &[("area", &cx.tr.t(area_key))]);
    cx.ui
        .add(row, Text::new(title).spec(super::spec::page_title()))?;
    Ok(())
}
