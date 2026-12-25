//! The running app's window at the compositor, one turn after the other: presses and entries go to
//! the app ([`crate::run::App`]), what it asks others for goes through [`Outside`], and the window
//! is built again when something changed.

use crate::outside::Outside;
use crate::run::{Act, App};
use crate::window::{self, Built, Target};
use std::time::Duration;
use ultar_i18n::Translator;
use ultar_surface::ui::UiWindow;
use ultar_ui::event::ActionKind;

/// Longest wait for the next event.
const REST: Duration = Duration::from_millis(100);
/// The same while the camera's pictures are shown (about 30 a second).
const WATCH: Duration = Duration::from_millis(33);

/// Anything that ends the window.
pub type Fault = Box<dyn std::error::Error>;

/// The running app and its window.
pub struct Program {
    /// The window.
    pub win: UiWindow,
    /// The app.
    pub app: App,
    /// The window's nodes as they were built last.
    pub built: Built,
    outside: Outside,
    tr: Translator,
}

/// One press or entry: whether the window must be built again, and what gets the focus then.
fn handle(
    app: &mut App,
    target: Target,
    kind: &ActionKind,
    text: String,
    tr: &Translator,
) -> (bool, Option<Target>) {
    match (target, kind) {
        (Target::Act(act), ActionKind::Activated) => {
            app.act(act, tr);
            return (true, None);
        }
        (Target::Search, ActionKind::TextChanged) => {
            app.search = text;
            return (true, Some(Target::Search));
        }
        (Target::Amount, ActionKind::TextChanged) => app.amount = text,
        (Target::Code, ActionKind::TextChanged) => app.code = text,
        (Target::Field { table, field }, ActionKind::TextChanged) => {
            app.set_field(&table, &field, &text);
        }
        (Target::Flag { table, field }, ActionKind::Toggled(on)) => {
            let word = if *on { "yes" } else { "no" };
            app.set_field(&table, &field, word);
        }
        (Target::Choice { table, field }, ActionKind::Selected(i)) => {
            let choice = app
                .plan
                .table(&table)
                .and_then(|t| t.field(&field))
                .and_then(|f| i.checked_sub(1).and_then(|i| f.choices.get(i)).cloned())
                .unwrap_or_default();
            app.set_field(&table, &field, &choice);
        }
        (Target::Rows(part), ActionKind::Selected(row)) => {
            app.act(Act::Choose { part, row: *row }, tr);
            return (true, None);
        }
        _ => {}
    }
    (false, None)
}

impl Program {
    /// `app` in the window `win`; `tr` names the documents' words, `outside` are its ways out.
    pub fn new(
        mut win: UiWindow,
        mut app: App,
        tr: Translator,
        outside: Outside,
    ) -> Result<Program, Fault> {
        outside.offer(&mut app);
        let built = window::build(win.ui_mut(), &app)?;
        Ok(Program {
            win,
            app,
            built,
            outside,
            tr,
        })
    }

    /// Waits a moment for something to happen and does it; `false`: the window is closed.
    pub fn turn(&mut self) -> Result<bool, Fault> {
        let wait = if self.outside.watching() { WATCH } else { REST };
        let actions = self.win.dispatch(Some(wait))?;
        if self.win.window().close_requested() {
            return Ok(false);
        }
        let mut dirty = false;
        let mut focus = None;
        for a in actions {
            let Some(target) = self.built.targets.get(&a.node).cloned() else {
                continue;
            };
            let text = self
                .win
                .ui_mut()
                .text(a.node)
                .unwrap_or_default()
                .to_owned();
            let (again, to) = handle(&mut self.app, target, &a.kind, text, &self.tr);
            dirty |= again;
            focus = to.or(focus);
        }
        let ui = self.win.ui_mut();
        // (what comes from outside builds the window anew: it waits for the person's hand)
        if !ui.is_busy() {
            dirty |= self.outside.turn(&mut self.app, ui, &self.built)?;
        }
        if dirty {
            self.built = window::build(ui, &self.app)?;
            if let Some(node) = focus.and_then(|t| self.built.node(&t)) {
                ui.focus(node)?;
            }
        }
        self.win.draw()?;
        Ok(true)
    }
}
