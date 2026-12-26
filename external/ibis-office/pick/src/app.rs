//! The glue: the state, the roots and the tree of one dialog. The binary feeds it the
//! actions and keys of its window; the tests do the same without a compositor. The only
//! place that touches the file system for the logic ([`Effect`] → [`Msg`]).

use crate::action::{Effect, Msg, Target};
use crate::args::Request;
use crate::output::{self, Answer};
use crate::place::{FsError, Roots};
use crate::state::{Outcome, Shown, State};
use crate::update;
use crate::view::{self, Built};
use ultar_bus::messages::volumes::VolumesState;
use ultar_ui::event::{Action, ActionKind, Event, Key};
use ultar_ui::ui::{Ui, UiError};
use ultar_ui::widgets::Label;

/// One dialog.
#[derive(Debug)]
pub struct App {
    /// The state.
    pub state: State,
    roots: Roots,
    built: Built,
    compact: bool,
}

/// What the tree shows besides the selection, the name and its error (those are set on the
/// nodes): a change means the tree is built again.
type Face = (
    Option<crate::place::Loc>,
    Shown,
    crate::state::Sort,
    usize,
    Option<String>,
);

fn face(s: &State) -> Face {
    (
        s.folder.clone(),
        s.shown.clone(),
        s.sort,
        s.naming.format,
        s.naming.replace.clone(),
    )
}

/// `true` for the keys the dialog takes before the widgets: Alt with the up arrow (the
/// folder above).
pub fn is_shortcut(event: &Event) -> bool {
    matches!(event, Event::Key { key: Key::ArrowUp, modifiers } if modifiers.alt && !modifiers.ctrl)
}

impl App {
    /// A dialog for `request` over `roots`, with the first folder read and the tree built
    /// into `ui`.
    pub fn new(ui: &mut Ui, roots: Roots, request: Request) -> Result<App, UiError> {
        App::with_drives(ui, roots, request, VolumesState::default())
    }

    /// [`App::new`] with what the drive service tells of the `drives`.
    pub fn with_drives(
        ui: &mut Ui,
        roots: Roots,
        request: Request,
        drives: VolumesState,
    ) -> Result<App, UiError> {
        let places = roots.all().iter().map(|r| r.name.clone()).collect();
        let folder = roots.start(request.start.as_deref());
        let mut app = App {
            state: State {
                drives,
                ..State::new(request, places, folder)
            },
            roots,
            built: Built::default(),
            compact: view::is_compact(ui),
        };
        app.run(vec![Effect::List]);
        app.rebuild(ui)?;
        // typing a name or walking the entries works at once
        if let Some(first) = app.built.name.or(app.built.items) {
            let _ = ui.focus(first);
        }
        Ok(app)
    }

    /// What the nodes of the current tree mean.
    pub fn built(&self) -> &Built {
        &self.built
    }

    /// The roots.
    pub fn roots(&self) -> &Roots {
        &self.roots
    }

    /// How the dialog ended, once it has.
    pub fn outcome(&self) -> Option<&Outcome> {
        self.state.outcome.as_ref()
    }

    /// The answer of the ended dialog (every path checked once more); `None` while it is
    /// open.
    pub fn answer(&self) -> Option<Result<Answer, FsError>> {
        self.outcome().map(|o| output::answer(&self.roots, o))
    }

    /// The window was closed: a dialog without an answer is cancelled.
    pub fn closed(&mut self) {
        update::update(&mut self.state, Msg::Cancel);
    }

    /// Does what the logic asked for until it asks for nothing more.
    fn run(&mut self, mut effects: Vec<Effect>) {
        while let Some(effect) = effects.pop() {
            let Some(folder) = self.state.folder.clone() else {
                continue;
            };
            let msg = match effect {
                Effect::List => Msg::Listed(self.roots.list(&folder, &update::filter(&self.state))),
                Effect::Probe(name) => {
                    let found = self.roots.probe(&folder, &name);
                    Msg::Probed(name, found)
                }
            };
            effects.extend(update::update(&mut self.state, msg));
        }
    }

    /// One event for the logic, then the tree shows the new state.
    pub fn send(&mut self, ui: &mut Ui, msg: Msg) -> Result<(), UiError> {
        let before = face(&self.state);
        let effects = update::update(&mut self.state, msg);
        self.run(effects);
        if face(&self.state) != before {
            self.rebuild(ui)
        } else {
            self.sync(ui)
        }
    }

    /// Builds the tree again from the state; the focus stays on what it was on, or goes to
    /// the entries.
    pub fn rebuild(&mut self, ui: &mut Ui) -> Result<(), UiError> {
        let focus = ui
            .focused()
            .and_then(|n| self.built.targets.get(&n).cloned());
        self.compact = view::is_compact(ui);
        self.built = view::build(ui, &self.state)?;
        if self.built.dialog.is_none() {
            let same = focus.and_then(|t| self.built.node(&t));
            if let Some(node) = same.or(self.built.items) {
                let _ = ui.focus(node);
            }
        }
        self.sync(ui)
    }

    /// The window's size changed: a tree for the other width, if it crossed the line.
    pub fn resized(&mut self, ui: &mut Ui) -> Result<(), UiError> {
        if view::is_compact(ui) == self.compact {
            return Ok(());
        }
        self.rebuild(ui)
    }

    /// Sets what changes without a new tree: the name, its error, the main button.
    fn sync(&mut self, ui: &mut Ui) -> Result<(), UiError> {
        if let Some(field) = self.built.name {
            if ui.text(field)? != self.state.naming.name {
                ui.set_text(field, &self.state.naming.name)?;
            }
            let error = self.state.naming.error.map(|e| Label::key(e.key()));
            if ui.error(field) != error.as_ref() {
                ui.set_error(field, error)?;
            }
        }
        if let Some(primary) = self.built.primary {
            ui.set_disabled(primary, !update::primary_enabled(&self.state))?;
        }
        Ok(())
    }

    /// The names the table shows as selected, in the order shown.
    fn selected_in_tree(&self, ui: &Ui) -> Vec<String> {
        let rows = self.built.items.and_then(|t| ui.selected_rows(t).ok());
        rows.unwrap_or_default()
            .into_iter()
            .filter_map(|r| self.built.rows.get(r).cloned())
            .collect()
    }

    /// What an action of the tree means.
    fn msg(&self, ui: &Ui, a: &Action) -> Option<Msg> {
        if Some(a.node) == self.built.dialog {
            return (a.kind == ActionKind::Closed).then_some(Msg::Replace(false));
        }
        let target = self.built.targets.get(&a.node)?;
        Some(match (target, a.kind) {
            (Target::Place(i), ActionKind::Activated) => Msg::Place(*i),
            (Target::Places, ActionKind::Selected(i)) => Msg::Place(i),
            (Target::Up, ActionKind::Activated) => Msg::Up,
            (Target::Crumb(depth), ActionKind::Activated) => Msg::Crumb(*depth),
            (Target::Items, ActionKind::SelectionChanged | ActionKind::Selected(_)) => {
                Msg::Select(self.selected_in_tree(ui))
            }
            (Target::Items, ActionKind::RowActivated(row)) => {
                Msg::Open(self.built.rows.get(row)?.clone())
            }
            // the second click on a row: the one row it selected is opened
            (Target::Items, ActionKind::DoubleActivated) => match &self.selected_in_tree(ui)[..] {
                [one] => Msg::Open(one.clone()),
                _ => return None,
            },
            (Target::Items, ActionKind::Sorted(column, ascending)) => Msg::Sort(column, ascending),
            (Target::Retry, ActionKind::Activated) => Msg::Retry,
            (Target::Name, ActionKind::TextChanged) => Msg::Name(ui.text(a.node).ok()?.to_owned()),
            (Target::Name, ActionKind::Submitted) => Msg::Primary,
            (Target::Format, ActionKind::Selected(i)) => Msg::Format(i),
            (Target::Cancel, ActionKind::Activated) => Msg::Cancel,
            (Target::Primary, ActionKind::Activated) => Msg::Primary,
            (Target::Replace, ActionKind::Activated) => Msg::Replace(true),
            (Target::Keep, ActionKind::Activated) => Msg::Replace(false),
            _ => return None,
        })
    }

    /// Handles the actions of one input event.
    pub fn actions(&mut self, ui: &mut Ui, actions: Vec<Action>) -> Result<(), UiError> {
        // two clicks on a column header sort twice; they are no double click on a row
        let sorted = actions
            .iter()
            .any(|a| matches!(a.kind, ActionKind::Sorted(..)));
        for a in actions {
            if sorted && a.kind == ActionKind::DoubleActivated {
                continue;
            }
            if let Some(msg) = self.msg(ui, &a) {
                self.send(ui, msg)?;
            }
        }
        Ok(())
    }

    /// Key presses the widgets did not use: Escape cancels, Alt+Up and Backspace go to the
    /// folder above, F5 reads the folder again.
    pub fn keys(&mut self, ui: &mut Ui, events: Vec<Event>) -> Result<(), UiError> {
        for e in events {
            let Event::Key { key, modifiers } = e else {
                continue;
            };
            let plain = !modifiers.ctrl && !modifiers.alt;
            let msg = match key {
                Key::Escape => Msg::Escape,
                Key::ArrowUp if modifiers.alt && !modifiers.ctrl => Msg::Up,
                Key::Backspace if plain => Msg::Up,
                Key::F(5) if plain => Msg::Retry,
                _ => continue,
            };
            self.send(ui, msg)?;
        }
        Ok(())
    }
}
