//! The frame: steps at the start side, the page, the footer with Cancel / Previous / Next.

use super::{body_muted, k, muted, Cx, View};
use crate::action::Act;
use crate::model::Model;
use crate::wizard::Step;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    BarEdge, Button, ButtonVariant, Card, Dialog, Icon, Label, List, ListItem, Scroll, Text,
};

/// Width of the steps column (board: 256 = 8 × 32).
pub fn steps_width() -> f32 {
    8.0 * Space::S32.points()
}

/// Height of the footer (board: 64 = 2 × 32).
pub fn footer_height() -> f32 {
    2.0 * Space::S32.points()
}

/// Builds the whole window for the model.
pub fn build(ui: &mut Ui, model: &Model, view: &mut View) -> Result<(), UiError> {
    ui.clear();
    *view = View::default();
    ui.set_root_flex(Flex::row().cross(CrossAlign::Stretch));
    let tr = ui.translator().clone();
    let cx = &mut Cx {
        ui,
        view,
        tr: &tr,
        model,
    };
    let root = cx.ui.root();
    steps(cx, root)?;
    let main = cx.ui.add_sized(root, Flex::column(), Sizing::grow(1))?;
    let scroll = cx.ui.add_sized(main, Scroll::new(), Sizing::grow(1))?;
    let content = cx.ui.add(
        scroll,
        Flex::column()
            .padding(Padding::symmetric(Space::S32, Space::S24))
            .gap(Space::S16),
    )?;
    super::pages::build(cx, content)?;
    footer(cx, main)?;
    if model.cancel_dialog {
        cancel_dialog(cx, root)?;
    }
    footer_state(cx.ui, model, cx.view)
}

fn steps(cx: &mut Cx<'_>, root: NodeId) -> Result<(), UiError> {
    // Boards: a bar region 256 wide (`bar` fill, `line` border at its end edge), padding
    // 24 / 16, gap 16: the brand line, then the list of steps.
    let bar = cx
        .ui
        .add_sized(root, Card::bar(BarEdge::End), Sizing::width(steps_width()))?;
    let scroll = Scroll::new()
        .flex(
            Flex::column()
                .padding(Padding::symmetric(Space::S16, Space::S24))
                .gap(Space::S16),
        )
        .name(k("installer.steps"));
    let side = cx.ui.add_sized(bar, scroll, Sizing::grow(1))?;
    let brand = cx
        .ui
        .add(side, Flex::row().gap(Space::S8).cross(CrossAlign::Center))?;
    cx.ui
        .add(brand, Icon::new(IconId::Mark).color(ColorRole::AccentText))?;
    let title = TextSpec::title(TypeSize::S15).weight(Weight::Bold);
    cx.ui
        .add(brand, Text::new(k("installer.title")).spec(title))?;
    // The numbered list is indented at its start edge (boards: 40 = 32 + 8) and set 12
    // below the brand line.
    let outer = cx.ui.add(
        side,
        Flex::column().padding(Padding {
            start: Some(Space::S32),
            top: Some(Space::S12),
            ..Padding::default()
        }),
    )?;
    let inner = cx.ui.add(
        outer,
        Flex::column().padding(Padding {
            start: Some(Space::S8),
            ..Padding::default()
        }),
    )?;
    let list = cx
        .ui
        .add(inner, List::navigation().name(k("installer.steps")))?;
    cx.view.steps = Some(list);
    let page = cx.model.wizard.step.page();
    for step in Step::ALL {
        step_item(cx, list, step, page)?;
    }
    Ok(())
}

fn step_item(cx: &mut Cx<'_>, list: NodeId, step: Step, page: Step) -> Result<(), UiError> {
    let skipped = cx.model.wizard.skips(step);
    let done = step < cx.model.wizard.reached && step.page() != page && !skipped;
    let mut item = ListItem::new(k(&step.key()));
    if done {
        item = item.icon(IconId::Check);
    }
    if step == page {
        item = item.selected();
    }
    let id = cx.act(list, item, Act::Step(step))?;
    cx.view.step_items.push(step);
    let n = step.number().to_string();
    let state = if done {
        "done"
    } else if step == page {
        "current"
    } else if skipped {
        "skipped"
    } else {
        "open"
    };
    let name = Label::key_with(
        format!("installer.step.name.{state}"),
        &[("n", &n), ("name", &cx.tr.t(&step.key()))],
    );
    cx.ui.set_accessible_name(id, Some(name))?;
    if done || skipped {
        let note = format!("installer.step.{state}");
        let note = Text::new(k(&note))
            .spec(super::small())
            .color(ColorRole::TextMuted);
        cx.ui.add(id, note)?;
    }
    if !done && step != page {
        cx.ui.set_disabled(id, true)?;
    }
    Ok(())
}

fn footer(cx: &mut Cx<'_>, main: NodeId) -> Result<(), UiError> {
    // Boards: a bar region 64 high (`line` border at its top), padding 0 / 32, gap 8.
    let flex = Flex::row()
        .padding(Padding::symmetric(Space::S32, Space::S12))
        .gap(Space::S8)
        .cross(CrossAlign::Center);
    let bar = cx.ui.add_sized(
        main,
        Card::bar(BarEdge::Top).flex(flex),
        Sizing::AUTO.with_height(footer_height()),
    )?;
    let step = cx.model.wizard.step;
    if step >= Step::Install {
        return Ok(());
    }
    let cancel = Button::new(k("installer.cancel")).variant(ButtonVariant::Quiet);
    cx.act(bar, cancel, Act::Cancel)?;
    let info = cx.ui.add_sized(
        bar,
        Flex::column().padding(Padding::symmetric(Space::S16, Space::S4)),
        Sizing::grow(1),
    )?;
    let repairs = cx.model.wizard.repairs();
    let note = match step {
        Step::Summary if repairs => "installer.repair.footer".to_owned(),
        _ => format!("installer.footer.{}", step.page().number()),
    };
    if cx.tr.has(&note) {
        body_muted(cx.ui, info, footer_note(cx, &note))?;
    }
    let reason = muted(cx.ui, info, Label::data(""))?;
    cx.view.reason = Some(reason);
    let prev = cx.act(bar, Button::new(k("installer.prev")), Act::Prev)?;
    if step == Step::Language {
        cx.ui.set_disabled(prev, true)?;
    }
    let label = match step {
        Step::Summary if repairs => "installer.repair.start",
        Step::Summary => "installer.install",
        _ => "installer.next",
    };
    let next = cx.act(
        bar,
        Button::new(k(label)).variant(ButtonVariant::Primary),
        Act::Next,
    )?;
    cx.view.next = Some(next);
    Ok(())
}

fn footer_note(cx: &Cx<'_>, key: &str) -> Label {
    let m = cx.model;
    let working = m
        .devices
        .len()
        .saturating_sub(m.without_driver().len())
        .to_string();
    let missing = m.without_driver().len().to_string();
    Label::key_with(
        key.to_owned(),
        &[("working", &working), ("missing", &missing)],
    )
}

/// Updates Next (enabled or disabled with the reason beside it) without a rebuild.
pub fn footer_state(ui: &mut Ui, model: &Model, view: &View) -> Result<(), UiError> {
    let (Some(next), Some(reason)) = (view.next, view.reason) else {
        return Ok(());
    };
    let blocked = model.wizard.blocked();
    ui.set_disabled(next, blocked.is_some())?;
    ui.set_label(reason, blocked.map_or_else(|| Label::data(""), k))?;
    Ok(())
}

/// What cancelling leaves behind: nothing, or a target written in part.
fn cancel_text(model: &Model) -> &'static str {
    if model.written {
        "installer.cancel.text.written"
    } else {
        "installer.cancel.text"
    }
}

fn cancel_dialog(cx: &mut Cx<'_>, root: NodeId) -> Result<(), UiError> {
    let dialog = cx.ui.add(
        root,
        Dialog::new(k("installer.cancel.title")).flex(Flex::column().gap(Space::S16)),
    )?;
    cx.view.dialog = Some(dialog);
    muted(cx.ui, dialog, k(cancel_text(cx.model)))?;
    let row = cx.ui.add(
        dialog,
        Flex::row()
            .gap(Space::S8)
            .main(ultar_ui::layout::MainAlign::End),
    )?;
    let no = cx.act(row, Button::new(k("installer.cancel.no")), Act::CancelNo)?;
    let yes = Button::new(k("installer.cancel.yes")).variant(ButtonVariant::Danger);
    let yes = cx.act(row, yes, Act::CancelYes)?;
    cx.ui.set_default_action(dialog, Some(no))?;
    cx.ui.set_cancel_action(dialog, Some(no))?;
    let _ = yes;
    cx.ui.open_dialog(dialog)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_after_writing_began_does_not_say_nothing_was_written() {
        let mut model = Model::default();
        assert_eq!(cancel_text(&model), "installer.cancel.text");
        model.written = true;
        assert_eq!(cancel_text(&model), "installer.cancel.text.written");
        let tr = crate::i18n::translator(ultar_i18n::Lang::Ar);
        assert!(tr.has(cancel_text(&model)));
    }
}
