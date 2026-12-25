//! The window of a running app ([`crate::run::App`]), from `ultar-ui` widgets only: the
//! screens of the plan with their parts. Every operable node is mapped to what it means
//! ([`Target`]); the program hands presses back to [`crate::run::App::act`].

use crate::plan::{FieldKind, Use};
use crate::run::{Act, App, Bring, CameraFault, Note};
use std::collections::HashMap;
use ultar_ui::layout::{Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Overflow;
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{
    Button, ButtonVariant, Card, Label, List, ListItem, Progress, Scroll, Select, Switch, Table,
    Text, TextField,
};

/// What an operable node means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A button.
    Act(Act),
    /// The search field.
    Search,
    /// The amount for goods in and out.
    Amount,
    /// The code field of a scan part.
    Code,
    /// A text field of a form.
    Field {
        /// The table.
        table: String,
        /// The field.
        field: String,
    },
    /// A yes/no switch of a form.
    Flag {
        /// The table.
        table: String,
        /// The field.
        field: String,
    },
    /// A choice of a form (option 0: none).
    Choice {
        /// The table.
        table: String,
        /// The field.
        field: String,
    },
    /// The rows of a table part (`Selected(row)`).
    Rows(usize),
}

/// The window's operable nodes.
#[derive(Debug, Default)]
pub struct Built {
    /// Node → what it means.
    pub targets: HashMap<NodeId, Target>,
    /// Where the camera's picture is shown while it reads a code.
    pub picture: Option<NodeId>,
}

impl Built {
    /// The node of `target` (to give the focus back after a rebuild).
    pub fn node(&self, target: &Target) -> Option<NodeId> {
        self.targets
            .iter()
            .find(|(_, t)| *t == target)
            .map(|(n, _)| *n)
    }
}

#[path = "window_intake.rs"]
mod intake;
pub use intake::show;

fn words(title: &str) -> Label {
    if title.starts_with("appkit.") {
        Label::key(title)
    } else {
        Label::data(title)
    }
}

struct Cx<'a> {
    ui: &'a mut Ui,
    app: &'a App,
    built: Built,
}

impl Cx<'_> {
    fn button(
        &mut self,
        parent: NodeId,
        label: Label,
        act: Act,
        primary: bool,
    ) -> Result<NodeId, UiError> {
        let variant = if primary {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Plain
        };
        let id = self.ui.add(parent, Button::new(label).variant(variant))?;
        self.built.targets.insert(id, Target::Act(act));
        Ok(id)
    }

    /// What stands side by side, without a frame.
    fn row(&mut self, parent: NodeId) -> Result<NodeId, UiError> {
        self.ui.add(parent, Flex::row().gap(Space::S8).wrap())
    }

    /// A framed group, one thing below the other.
    fn group(&mut self, parent: NodeId, gap: Space, size: Sizing) -> Result<NodeId, UiError> {
        let inner = Flex::column().gap(gap).padding(Padding::all(Space::S16));
        self.ui.add_sized(parent, Card::new().flex(inner), size)
    }

    fn cell(&self, table: &str, field: &str, value: &str) -> Label {
        let kind = self
            .app
            .plan
            .table(table)
            .and_then(|t| t.field(field))
            .map(|f| f.kind);
        match (kind, crate::data::flag(value)) {
            (Some(FieldKind::Flag), Some(true)) if !value.is_empty() => Label::key("appkit.yes"),
            (Some(FieldKind::Flag), Some(false)) if !value.is_empty() => Label::key("appkit.no"),
            _ => Label::data(value),
        }
    }

    fn navigation(&mut self, parent: NodeId, ids: &[String]) -> Result<(), UiError> {
        let bar = self.row(parent)?;
        for id in ids {
            let Some(n) = self.app.plan.screens.iter().position(|s| s.id == *id) else {
                continue;
            };
            let title = words(&self.app.plan.screens[n].title);
            self.button(bar, title, Act::Screen(n), n == self.app.screen)?;
        }
        Ok(())
    }

    fn table(&mut self, parent: NodeId, n: usize, u: &Use) -> Result<(), UiError> {
        let fields = self.app.fields_of(u);
        let Some(t) = self.app.plan.table(&u.table) else {
            return Ok(());
        };
        let columns = fields
            .iter()
            .filter_map(|f| t.field(f))
            .map(|f| Label::data(&f.name))
            .collect();
        let shown = self.app.shown(u);
        let rows = shown
            .iter()
            .map(|&i| {
                let row = &self.app.rows_of(&u.table)[i];
                fields
                    .iter()
                    .map(|f| self.cell(&u.table, f, row.get(f).map_or("", String::as_str)))
                    .collect()
            })
            .collect();
        let mut table = Table::new(Label::data(&t.name), columns).rows(rows);
        let chosen = self.app.chosen.get(&u.table);
        table.selected = shown.iter().position(|i| Some(i) == chosen);
        let id = self.ui.add_sized(parent, table, Sizing::grow(1))?;
        self.built.targets.insert(id, Target::Rows(n));
        Ok(())
    }

    fn list(&mut self, parent: NodeId, n: usize, u: &Use, rows: Vec<usize>) -> Result<(), UiError> {
        let fields = self.app.fields_of(u);
        let name = self
            .app
            .plan
            .table(&u.table)
            .map_or_else(String::new, |t| t.name.clone());
        let list = self.ui.add(parent, List::new().name(Label::data(&name)))?;
        let chosen = self.app.chosen.get(&u.table).copied();
        for (k, i) in rows.into_iter().enumerate().take(500) {
            let row = &self.app.rows_of(&u.table)[i];
            let text = |f: Option<&String>| f.and_then(|f| row.get(f)).map_or("", String::as_str);
            let mut item = ListItem::new(Label::data(text(fields.first())));
            if fields.len() > 1 {
                item = item.sublabel(self.cell(&u.table, &fields[1], text(fields.get(1))));
            }
            if chosen == Some(i) {
                item = item.selected();
            }
            let id = self.ui.add(list, item)?;
            self.built
                .targets
                .insert(id, Target::Act(Act::Choose { part: n, row: k }));
        }
        Ok(())
    }

    fn form(&mut self, parent: NodeId, u: &Use) -> Result<(), UiError> {
        let Some(t) = self.app.plan.table(&u.table).cloned() else {
            return Ok(());
        };
        let card = self.group(parent, Space::S8, Sizing::AUTO)?;
        let values = self.app.form.get(&t.id).cloned().unwrap_or_default();
        for field in self.app.fields_of(u) {
            let Some(f) = t.field(&field) else { continue };
            let value = values.get(&f.id).map_or("", String::as_str);
            let (table, field) = (t.id.clone(), f.id.clone());
            let id = match f.kind {
                FieldKind::Flag => {
                    let on = crate::data::flag(value) == Some(true);
                    let id = self.ui.add(card, Switch::new(Label::data(&f.name), on))?;
                    self.built.targets.insert(id, Target::Flag { table, field });
                    continue;
                }
                FieldKind::Choice => {
                    let mut options = vec![Label::key("appkit.run.none")];
                    options.extend(f.choices.iter().map(|c| Label::data(c)));
                    let at = f
                        .choices
                        .iter()
                        .position(|c| c == value)
                        .map_or(0, |i| i + 1);
                    let select = Select::new(Label::data(&f.name), options).selected(at);
                    let id = self.ui.add(card, select)?;
                    self.built
                        .targets
                        .insert(id, Target::Choice { table, field });
                    continue;
                }
                _ => self.ui.add(
                    card,
                    TextField::new(Label::data(&f.name)).text(value).labelled(),
                )?,
            };
            self.built
                .targets
                .insert(id, Target::Field { table, field });
        }
        let bar = self.row(card)?;
        self.button(
            bar,
            Label::key("appkit.run.save"),
            Act::Save(t.id.clone()),
            true,
        )?;
        self.button(
            bar,
            Label::key("appkit.run.new"),
            Act::New(t.id.clone()),
            false,
        )?;
        Ok(())
    }

    fn detail(&mut self, parent: NodeId, u: &Use) -> Result<(), UiError> {
        let Some(row) = self.app.chosen_row(&u.table).cloned() else {
            let hint = Text::new(Label::key("appkit.run.choose")).color(ColorRole::TextMuted);
            self.ui.add(parent, hint)?;
            return Ok(());
        };
        let card = self.group(parent, Space::S4, Sizing::AUTO)?;
        let t = self.app.plan.table(&u.table).cloned();
        for field in self.app.fields_of(u) {
            let name = t
                .as_ref()
                .and_then(|t| t.field(&field))
                .map_or(field.clone(), |f| f.name.clone());
            let value = row.get(&field).map_or("", String::as_str);
            self.ui.add(
                card,
                Text::new(Label::data(&name)).color(ColorRole::TextMuted),
            )?;
            let shown = self.cell(&u.table, &field, value);
            self.ui.add(card, Text::new(shown))?;
        }
        Ok(())
    }

    fn calendar(&mut self, parent: NodeId, n: usize, u: &Use) -> Result<(), UiError> {
        let (year, month) = self.app.calendar_month();
        let bar = self.row(parent)?;
        self.button(bar, Label::key("appkit.run.earlier"), Act::Month(-1), false)?;
        let shown = format!("{year:04}-{month:02}");
        self.ui.add(bar, Text::new(Label::data(&shown)))?;
        self.button(bar, Label::key("appkit.run.later"), Act::Month(1), false)?;
        let days = self.app.calendar(u);
        if days.is_empty() {
            let none = Text::new(Label::key("appkit.run.empty")).color(ColorRole::TextMuted);
            self.ui.add(parent, none)?;
        }
        let rows = days.iter().map(|(_, i)| *i).collect();
        self.list(parent, n, u, rows)
    }

    fn part(&mut self, parent: NodeId, n: usize, u: &Use) -> Result<(), UiError> {
        let table = u.table.clone();
        match u.part.as_str() {
            "menu" | "tabs" => {
                let ids: Vec<String> = u.params.get("screens").map_or_else(Vec::new, |s| {
                    s.split(',').map(|s| s.trim().to_owned()).collect()
                });
                self.navigation(parent, &ids)?;
            }
            "table" => self.table(parent, n, u)?,
            "list" => {
                let rows = self.app.shown(u);
                self.list(parent, n, u, rows)?;
            }
            "form" => self.form(parent, u)?,
            "detail" => self.detail(parent, u)?,
            "search" => {
                let field = TextField::new(Label::key("appkit.run.search"))
                    .text(&self.app.search)
                    .labelled();
                let id = self.ui.add(parent, field)?;
                self.built.targets.insert(id, Target::Search);
            }
            "filter" => self.filter(parent, n, u)?,
            "tiles" => self.tiles(parent, u)?,
            "chart" => self.chart(parent, u)?,
            "calendar" => self.calendar(parent, n, u)?,
            "scan" => self.scan(parent, u)?,
            "note" => {
                let text = u.params.get("text").cloned().unwrap_or_default();
                self.ui.add(
                    parent,
                    Text::new(Label::data(&text)).color(ColorRole::TextMuted),
                )?;
            }
            "stock_in" | "stock_out" => self.stock(parent, u)?,
            "delete_row" => self.delete(parent, table)?,
            "export_sheet" => {
                let export = Label::key("appkit.run.export");
                self.button(parent, export, Act::Export(table), false)?;
            }
            // (an app without the picker's right has no button that does nothing)
            "import_sheet" if self.app.intake.files => {
                let read = Label::key("appkit.run.import");
                self.button(parent, read, Act::Bring(Bring::Sheet(table)), false)?;
            }
            "count" | "sum" | "average" | "low_stock" | "stock_value" => {
                self.function(parent, u)?;
            }
            // next_number works when a row is kept
            _ => {}
        }
        Ok(())
    }

    /// Delete asks for a second press: the button says so.
    fn delete(&mut self, parent: NodeId, table: String) -> Result<(), UiError> {
        let sure = self.app.sure.as_deref() == Some(table.as_str());
        let key = if sure {
            "appkit.run.delete_sure"
        } else {
            "appkit.run.delete"
        };
        self.button(parent, Label::key(key), Act::Delete(table), false)?;
        Ok(())
    }

    fn filter(&mut self, parent: NodeId, n: usize, u: &Use) -> Result<(), UiError> {
        let field = u.fields.first().cloned().unwrap_or_default();
        let choices = self
            .app
            .plan
            .table(&u.table)
            .and_then(|t| t.field(&field))
            .map_or_else(Vec::new, |f| f.choices.clone());
        let now = self.app.filter.get(&u.table).cloned();
        let bar = self.row(parent)?;
        let all = Act::Filter {
            part: n,
            choice: None,
        };
        self.button(bar, Label::key("appkit.run.all"), all, now.is_none())?;
        for c in choices {
            let on = now.as_deref() == Some(c.as_str());
            let act = Act::Filter {
                part: n,
                choice: Some(c.clone()),
            };
            self.button(bar, Label::data(&c), act, on)?;
        }
        Ok(())
    }

    fn tiles(&mut self, parent: NodeId, u: &Use) -> Result<(), UiError> {
        // side by side, each with the same share
        let bar = self.ui.add(parent, Flex::row().gap(Space::S8))?;
        let lang = self.ui.translator().lang();
        for (part, value) in self.app.tiles(u, lang) {
            let tile = self.group(bar, Space::S4, Sizing::grow(1))?;
            self.ui.add(tile, Text::new(Label::data(&value)))?;
            let what =
                Text::new(Label::key(format!("appkit.run.fn.{part}"))).color(ColorRole::TextMuted);
            self.ui.add(tile, what)?;
        }
        Ok(())
    }

    fn chart(&mut self, parent: NodeId, u: &Use) -> Result<(), UiError> {
        let bars = self.app.chart(u);
        let top = bars.first().map_or(1.0, |b| b.1.max(1.0));
        for (group, value) in &bars {
            let line = format!("{group}: {}", crate::data::plain(*value));
            self.ui.add(parent, Text::new(Label::data(&line)))?;
            #[allow(clippy::cast_possible_truncation)]
            let share = (value / top).clamp(0.0, 1.0) as f32;
            self.ui
                .add(parent, Progress::new(Label::data(group)).value(share))?;
        }
        Ok(())
    }

    fn scan(&mut self, parent: NodeId, u: &Use) -> Result<(), UiError> {
        let bar = self.row(parent)?;
        let field = TextField::new(Label::key("appkit.run.code"))
            .text(&self.app.code)
            .labelled();
        let id = self.ui.add(bar, field)?;
        self.built.targets.insert(id, Target::Code);
        let (table, field) = (u.table.clone(), u.params.get("field").cloned());
        let field = field.unwrap_or_default();
        if self.app.intake.camera {
            let (table, field) = (table.clone(), field.clone());
            let act = Act::Bring(Bring::Scan { table, field });
            self.button(bar, Label::key("appkit.run.scan"), act, true)?;
        }
        let act = Act::FindCode { table, field };
        self.button(bar, Label::key("appkit.run.find"), act, false)?;
        Ok(())
    }

    fn stock(&mut self, parent: NodeId, u: &Use) -> Result<(), UiError> {
        let bar = self.row(parent)?;
        if self.built.node(&Target::Amount).is_none() {
            let field = TextField::new(Label::key("appkit.run.amount"))
                .text(&self.app.amount)
                .labelled();
            let id = self.ui.add(bar, field)?;
            self.built.targets.insert(id, Target::Amount);
        }
        let table = u.table.clone();
        let (key, act) = if u.part == "stock_in" {
            ("appkit.run.in", Act::In(table))
        } else {
            ("appkit.run.out", Act::Out(table))
        };
        let label = u
            .params
            .get("label")
            .map_or_else(|| Label::key(key), |l| Label::data(l));
        self.button(bar, label, act, false)?;
        Ok(())
    }

    /// A function part on its own line, unless a tiles part of the screen shows it.
    fn function(&mut self, parent: NodeId, u: &Use) -> Result<(), UiError> {
        let shown_in_tiles = self.app.parts().iter().any(|p| {
            p.part == "tiles"
                && p.params.get("show").is_some_and(|s| {
                    u.params
                        .get("id")
                        .is_some_and(|id| s.split(',').any(|x| x.trim() == id))
                })
        });
        if shown_in_tiles {
            return Ok(());
        }
        let lang = self.ui.translator().lang();
        if let Some(value) = self.app.result(u, lang) {
            let line = Label::key_with(
                format!("appkit.run.fn.{}.line", u.part),
                &[("value", &value)],
            );
            self.ui.add(parent, Text::new(line))?;
        }
        Ok(())
    }
}

fn note_label(note: &Note) -> Label {
    match note {
        Note::Saved => Label::key("appkit.run.note.saved"),
        Note::Deleted => Label::key("appkit.run.note.deleted"),
        Note::Sure => Label::key("appkit.run.note.sure"),
        Note::Unfit(name) => Label::key_with("appkit.run.note.unfit", &[("field", name)]),
        Note::NoRow => Label::key("appkit.run.note.no_row"),
        Note::NotEnough => Label::key("appkit.run.note.not_enough"),
        Note::Written(file) => Label::key_with("appkit.run.note.written", &[("file", file)]),
        Note::NoCode => Label::key("appkit.run.note.no_code"),
        Note::Failed => Label::key("appkit.run.note.failed"),
        Note::Added(n) => Label::key_count("appkit.run.note.added", "count", *n as i64),
        Note::NoSheet => Label::key("appkit.run.note.no_sheet"),
        Note::NoColumn(names) => Label::key_with("appkit.run.note.no_column", &[("fields", names)]),
        Note::NewCode(code) => Label::key_with("appkit.run.note.new_code", &[("code", code)]),
        Note::Camera(fault) => Label::key(match fault {
            CameraFault::Missing => "appkit.run.scan.missing",
            CameraFault::Busy => "appkit.run.scan.busy",
            CameraFault::Denied => "appkit.run.scan.denied",
            CameraFault::Broken => "appkit.run.scan.broken",
        }),
    }
}

/// The window's one column, with `end` left free at its end edge.
fn frame(end: Space) -> Flex {
    let end = Some(end);
    let padding = Padding {
        end,
        ..Padding::all(Space::S16)
    };
    Flex::column().gap(Space::S12).padding(padding)
}

/// Builds the whole window for `app`.
pub fn build(ui: &mut Ui, app: &App) -> Result<Built, UiError> {
    ui.clear();
    ui.set_root_flex(frame(Space::S16));
    let mut cx = Cx {
        ui,
        app,
        built: Built::default(),
    };
    if app.intake.scan.is_some() {
        cx.camera()?;
        return Ok(cx.built);
    }
    // the scroll bar has its place beside the parts, not on them
    cx.ui.set_root_flex(frame(Space::S4));
    let beside = Padding {
        end: Some(Space::S12),
        ..Padding::NONE
    };
    let root = cx.ui.root();
    let scroll = Scroll::new().flex(Flex::column().gap(Space::S12).padding(beside));
    let scroll = cx.ui.add_sized(root, scroll, Sizing::grow(1))?;
    let parts = app.parts().to_vec();
    let navigates = parts
        .iter()
        .any(|p| matches!(p.part.as_str(), "menu" | "tabs"));
    if !navigates && app.plan.screens.len() > 1 {
        let all: Vec<String> = app.plan.screens.iter().map(|s| s.id.clone()).collect();
        cx.navigation(scroll, &all)?;
    }
    if let Some(screen) = app.plan.screens.get(app.screen) {
        cx.ui.add(scroll, Text::new(words(&screen.title)))?;
    }
    for (n, u) in parts.iter().enumerate() {
        cx.part(scroll, n, u)?;
    }
    if !app.plan.documents.is_empty() {
        let bar = cx.row(scroll)?;
        for (n, d) in app.plan.documents.iter().enumerate() {
            let label = Label::key(format!("appkit.run.doc.{}", d.part));
            cx.button(bar, label, Act::Document(n), false)?;
        }
    }
    if let Some(note) = &app.note {
        let tone = match note {
            Note::Saved | Note::Deleted | Note::Written(_) | Note::Added(_) => ColorRole::Text,
            _ => ColorRole::Danger,
        };
        let long = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
        let note = Text::new(note_label(note)).spec(long).color(tone);
        cx.ui.add(root, note)?;
    }
    if let Some(new) = &app.intake.rows {
        cx.incoming(new)?;
    }
    Ok(cx.built)
}
