//! The running app: a plan, its rows and what the person does on its screens. Pure logic –
//! the window ([`crate::window`], feature `gui`) only shows it and hands the presses over.
//!
//! Rows are kept per table in the app's own data area (`rows-<table>.json`); rows that came
//! with the package (an app made from a sheet) are the start when the data area has none.
//! Documents and sheets are written to the person's documents, into a folder named after the
//! app, and only when the app was given that area.

use crate::data::{self, Row};
use crate::plan::{FieldKind, Plan, Table, Use};
use crate::report;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use ultar_i18n::Translator;

/// Where the app keeps and writes things.
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// The app's own data area (rows).
    pub data: PathBuf,
    /// The package's folder (`/app`): the plan and the starting rows.
    pub seed: PathBuf,
    /// The folder for documents (none: the app may not write documents).
    pub out: Option<PathBuf>,
}

/// What the app tells after a press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// The row was kept.
    Saved,
    /// The row was removed.
    Deleted,
    /// Press delete again to remove the row.
    Sure,
    /// A field is missing or does not fit (its name).
    Unfit(String),
    /// No row is chosen.
    NoRow,
    /// Not that much in stock, or the amount is no number.
    NotEnough,
    /// A file was written (its name).
    Written(String),
    /// Nothing found for this code.
    NoCode,
    /// Writing failed (or the app may not write documents).
    Failed,
}

/// A press of the person.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Act {
    /// Opens screen `n`.
    Screen(usize),
    /// Chooses row `n` of what the part `part` of the current screen shows.
    Choose {
        /// The part's place on the screen.
        part: usize,
        /// The row's place in what it shows.
        row: usize,
    },
    /// Empties the form of a table for a new row.
    New(String),
    /// Keeps the form of a table (a new row, or the chosen one changed).
    Save(String),
    /// Adds the amount to the chosen row's stock.
    In(String),
    /// Takes the amount from the chosen row's stock.
    Out(String),
    /// Removes the chosen row (the second press).
    Delete(String),
    /// Chooses the row whose field holds the typed code.
    FindCode {
        /// The table.
        table: String,
        /// The code field.
        field: String,
    },
    /// Narrows by a choice of the filter part `part` (none: all).
    Filter {
        /// The filter part's place on the screen.
        part: usize,
        /// The choice.
        choice: Option<String>,
    },
    /// Writes standard document `n`.
    Document(usize),
    /// Writes the rows of a table as a sheet.
    Export(String),
    /// Moves the calendar by months.
    Month(i32),
}

/// The running app.
#[derive(Debug, Clone)]
pub struct App {
    /// The plan.
    pub plan: Plan,
    /// The rows of each table.
    pub rows: BTreeMap<String, Vec<Row>>,
    /// The screen shown.
    pub screen: usize,
    /// The chosen row of each table.
    pub chosen: BTreeMap<String, usize>,
    /// What the search field holds.
    pub search: String,
    /// The chosen choice of each filter (by table).
    pub filter: BTreeMap<String, String>,
    /// The form of each table, field by field.
    pub form: BTreeMap<String, Row>,
    /// The amount for goods in and out.
    pub amount: String,
    /// The typed code.
    pub code: String,
    /// Months from today the calendar shows.
    pub month: i32,
    /// A delete that waits for its second press (the table).
    pub sure: Option<String>,
    /// What the last press told.
    pub note: Option<Note>,
    places: Places,
}

fn rows_file(dir: &Path, table: &str) -> PathBuf {
    dir.join(format!("rows-{table}.json"))
}

/// Today as (year, month, day), from the clock (UTC).
pub fn today() -> (i32, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    civil(i64::try_from(secs / 86_400).unwrap_or(0))
}

/// The day `days` after 1970-01-01 (H. Hinnant's civil-from-days).
pub fn civil(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        i32::try_from(y).unwrap_or(1970),
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

/// A sort key: days as `yyyymmdd`, numbers as numbers, the rest as lower-case text.
fn key(kind: Option<FieldKind>, value: &str) -> (u8, f64, String) {
    match kind {
        Some(FieldKind::Date) => data::date(value).map_or((1, 0.0, String::new()), |(y, m, d)| {
            (
                0,
                f64::from(y) * 10_000.0 + f64::from(m) * 100.0 + f64::from(d),
                String::new(),
            )
        }),
        Some(k) if k.numeric() => {
            data::number(value).map_or((1, 0.0, String::new()), |n| (0, n, String::new()))
        }
        _ => (0, 0.0, value.to_lowercase()),
    }
}

impl App {
    /// The app of `plan` with the rows kept in `places`.
    pub fn open(plan: Plan, places: Places) -> App {
        let rows = plan
            .tables
            .iter()
            .map(|t| {
                let kept = rows_file(&places.data, &t.id);
                let file = if kept.is_file() {
                    kept
                } else {
                    rows_file(&places.seed, &t.id)
                };
                (t.id.clone(), data::load(&file))
            })
            .collect();
        App {
            plan,
            rows,
            screen: 0,
            chosen: BTreeMap::new(),
            search: String::new(),
            filter: BTreeMap::new(),
            form: BTreeMap::new(),
            amount: String::new(),
            code: String::new(),
            month: 0,
            sure: None,
            note: None,
            places,
        }
    }

    /// The parts of the current screen.
    pub fn parts(&self) -> &[Use] {
        self.plan
            .screens
            .get(self.screen)
            .map_or(&[], |s| s.parts.as_slice())
    }

    fn table(&self, id: &str) -> Option<&Table> {
        self.plan.table(id)
    }

    /// The rows of `table` (none when it has none).
    pub fn rows_of(&self, table: &str) -> &[Row] {
        self.rows.get(table).map_or(&[], Vec::as_slice)
    }

    /// The indices of the rows the part `u` shows: narrowed by the screen's search and filter
    /// on its table, sorted by its `sort` setting.
    pub fn shown(&self, u: &Use) -> Vec<usize> {
        let rows = self.rows_of(&u.table);
        let searching = self
            .parts()
            .iter()
            .any(|p| p.part == "search" && p.table == u.table);
        let want = self.search.trim().to_lowercase();
        let filter = self
            .parts()
            .iter()
            .find(|p| p.part == "filter" && p.table == u.table);
        let mut out: Vec<usize> = (0..rows.len())
            .filter(|&i| {
                let row = &rows[i];
                let found = !searching
                    || want.is_empty()
                    || row.values().any(|v| v.to_lowercase().contains(&want));
                let kept = match (filter, self.filter.get(&u.table)) {
                    (Some(f), Some(choice)) => f
                        .fields
                        .first()
                        .is_some_and(|field| row.get(field) == Some(choice)),
                    _ => true,
                };
                found && kept
            })
            .collect();
        if let Some(by) = u.params.get("sort") {
            let kind = self
                .table(&u.table)
                .and_then(|t| t.field(by))
                .map(|f| f.kind);
            out.sort_by(|&a, &b| {
                let ka = key(kind, rows[a].get(by).map_or("", String::as_str));
                let kb = key(kind, rows[b].get(by).map_or("", String::as_str));
                ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        out
    }

    /// The fields the part `u` shows (all of its table when it names none).
    pub fn fields_of(&self, u: &Use) -> Vec<String> {
        match self.table(&u.table) {
            Some(t) if u.fields.is_empty() => t.fields.iter().map(|f| f.id.clone()).collect(),
            Some(t) => u
                .fields
                .iter()
                .filter(|f| t.field(f).is_some())
                .cloned()
                .collect(),
            None => Vec::new(),
        }
    }

    /// The chosen row of `table`.
    pub fn chosen_row(&self, table: &str) -> Option<&Row> {
        self.rows_of(table).get(*self.chosen.get(table)?)
    }

    /// The result of a function part, as shown (`None`: not a function that has one).
    pub fn result(&self, u: &Use) -> Option<String> {
        let rows = self.rows_of(&u.table);
        let table = self.table(&u.table)?;
        let first_number = || {
            self.fields_of(u)
                .into_iter()
                .find(|f| table.field(f).is_some_and(|f| f.kind.numeric()))
        };
        Some(match u.part.as_str() {
            "count" => rows.len().to_string(),
            "sum" => format!("{:.2}", data::sum(rows, &first_number()?)),
            "average" => format!("{:.2}", data::average(rows, &first_number()?)),
            "low_stock" => data::low_stock(table, rows).len().to_string(),
            "stock_value" => {
                let price = u.params.get("price")?;
                format!("{:.2}", data::stock_value(table, rows, price))
            }
            _ => return None,
        })
    }

    /// The function parts of this screen whose ids a tiles part lists, with their results.
    pub fn tiles(&self, u: &Use) -> Vec<(String, String)> {
        let ids: Vec<&str> = u
            .params
            .get("show")
            .map_or_else(Vec::new, |s| s.split(',').map(str::trim).collect());
        ids.iter()
            .filter_map(|id| {
                let f = self
                    .parts()
                    .iter()
                    .find(|p| p.params.get("id").map(String::as_str) == Some(id))?;
                Some((f.part.clone(), self.result(f)?))
            })
            .collect()
    }

    /// The bars of a chart part: the sum of its first number field per value of `by`
    /// (at most 12 groups, largest first).
    pub fn chart(&self, u: &Use) -> Vec<(String, f64)> {
        let Some(table) = self.table(&u.table) else {
            return Vec::new();
        };
        let Some(field) = self
            .fields_of(u)
            .into_iter()
            .find(|f| table.field(f).is_some_and(|f| f.kind.numeric()))
        else {
            return Vec::new();
        };
        let by = u.params.get("by").cloned().unwrap_or_default();
        let mut groups: BTreeMap<String, f64> = BTreeMap::new();
        for i in self.shown(u) {
            let row = &self.rows_of(&u.table)[i];
            let group = row.get(&by).cloned().unwrap_or_default();
            *groups.entry(group).or_default() +=
                row.get(&field).and_then(|v| data::number(v)).unwrap_or(0.0);
        }
        let mut bars: Vec<(String, f64)> = groups.into_iter().collect();
        bars.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        bars.truncate(12);
        bars
    }

    /// The month the calendar shows, as (year, month).
    pub fn calendar_month(&self) -> (i32, u32) {
        let (y, m, _) = today();
        let n = y * 12 + i32::try_from(m).unwrap_or(1) - 1 + self.month;
        (
            n.div_euclid(12),
            u32::try_from(n.rem_euclid(12)).unwrap_or(0) + 1,
        )
    }

    /// The rows of a calendar part in the month shown: (day, row index), by day.
    pub fn calendar(&self, u: &Use) -> Vec<(u32, usize)> {
        let (year, month) = self.calendar_month();
        let Some(table) = self.table(&u.table) else {
            return Vec::new();
        };
        let Some(field) = self
            .fields_of(u)
            .into_iter()
            .find(|f| table.field(f).is_some_and(|f| f.kind == FieldKind::Date))
        else {
            return Vec::new();
        };
        let mut days: Vec<(u32, usize)> = self
            .shown(u)
            .into_iter()
            .filter_map(|i| {
                let (y, m, d) = data::date(self.rows_of(&u.table)[i].get(&field)?)?;
                (y == year && m == month).then_some((d, i))
            })
            .collect();
        days.sort_unstable();
        days
    }

    fn keep(&mut self, table: &str) -> bool {
        let rows = self.rows_of(table).to_vec();
        std::fs::create_dir_all(&self.places.data).is_ok()
            && data::save(&rows_file(&self.places.data, table), &rows)
    }

    fn choose(&mut self, table: &str, index: usize) {
        self.chosen.insert(table.to_owned(), index);
        let row = self.rows_of(table).get(index).cloned().unwrap_or_default();
        self.form.insert(table.to_owned(), row);
    }

    /// Sets a field of a table's form.
    pub fn set_field(&mut self, table: &str, field: &str, value: &str) {
        let form = self.form.entry(table.to_owned()).or_default();
        form.insert(field.to_owned(), value.to_owned());
    }

    fn save(&mut self, table: &str) -> Note {
        let Some(t) = self.table(table).cloned() else {
            return Note::Failed;
        };
        let mut row: Row = self
            .form
            .get(table)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|(k, v)| t.field(k).is_some() && !v.trim().is_empty())
            .map(|(k, v)| (k, v.trim().to_owned()))
            .collect();
        let editing = self.chosen.get(table).copied();
        if editing.is_none() {
            let numbering = self
                .parts()
                .iter()
                .find(|p| p.part == "next_number" && p.table == table);
            if let Some(field) = numbering.and_then(|p| p.params.get("field")) {
                if !row.contains_key(field) {
                    let prefix = numbering
                        .and_then(|p| p.params.get("prefix"))
                        .cloned()
                        .unwrap_or_default();
                    let next = data::next_number(self.rows_of(table), field, &prefix);
                    row.insert(field.clone(), next);
                }
            }
        }
        if let Some(f) = data::unfit(&t, &row) {
            return Note::Unfit(f.name.clone());
        }
        let rows = self.rows.entry(table.to_owned()).or_default();
        let index = match editing.filter(|&i| i < rows.len()) {
            Some(i) => {
                rows[i] = row;
                i
            }
            None => {
                rows.push(row);
                rows.len() - 1
            }
        };
        self.choose(table, index);
        if self.keep(table) {
            Note::Saved
        } else {
            Note::Failed
        }
    }

    fn stock(&mut self, table: &str, sign: f64) -> Note {
        let Some(t) = self.table(table).cloned() else {
            return Note::Failed;
        };
        let Some(&index) = self.chosen.get(table) else {
            return Note::NoRow;
        };
        let Some(amount) = data::number(&self.amount).filter(|a| *a > 0.0) else {
            return Note::NotEnough;
        };
        let Some(row) = self.rows.get_mut(table).and_then(|r| r.get_mut(index)) else {
            return Note::NoRow;
        };
        if data::stock_move(&t, row, sign * amount).is_err() {
            return Note::NotEnough;
        }
        self.choose(table, index);
        if self.keep(table) {
            Note::Saved
        } else {
            Note::Failed
        }
    }

    fn delete(&mut self, table: &str) -> Note {
        let Some(&index) = self.chosen.get(table) else {
            return Note::NoRow;
        };
        if self.sure.as_deref() != Some(table) {
            self.sure = Some(table.to_owned());
            return Note::Sure;
        }
        if let Some(rows) = self.rows.get_mut(table).filter(|r| index < r.len()) {
            rows.remove(index);
        }
        self.chosen.remove(table);
        self.form.remove(table);
        if self.keep(table) {
            Note::Deleted
        } else {
            Note::Failed
        }
    }

    fn write(&self, name: &str, bytes: Option<Vec<u8>>) -> Note {
        let (Some(out), Some(bytes)) = (&self.places.out, bytes) else {
            return Note::Failed;
        };
        let file = out.join(name);
        let part = out.join(format!(".{name}.part"));
        let written = std::fs::create_dir_all(out).is_ok()
            && std::fs::write(&part, bytes).is_ok()
            && std::fs::rename(&part, &file).is_ok();
        if written {
            Note::Written(name.to_owned())
        } else {
            let _ = std::fs::remove_file(&part);
            Note::Failed
        }
    }

    fn file_name(&self, part: &str, table: &str, end: &str) -> String {
        let base = crate::plan::id_of(&self.plan.name);
        format!("{base}-{table}-{part}.{end}")
    }

    fn document(&self, n: usize, tr: &Translator) -> Note {
        let Some(u) = self.plan.documents.get(n) else {
            return Note::Failed;
        };
        let Some(table) = self.table(&u.table) else {
            return Note::Failed;
        };
        let rows = self.rows_of(&u.table);
        let (y, m, d) = today();
        let date = format!("{y:04}-{m:02}-{d:02}");
        let title = u
            .params
            .get("title")
            .cloned()
            .unwrap_or_else(|| self.plan.name.clone());
        let doc = match u.part.as_str() {
            "pdf_list" => report::list(table, rows, &u.fields, &title, &date, tr),
            "pdf_stock" => report::stock(table, rows, &title, &date, tr),
            "pdf_row" => match self.chosen_row(&u.table) {
                Some(row) => report::row(table, row, &title, &date, tr),
                None => return Note::NoRow,
            },
            "sheet" => {
                let name = self.file_name("sheet", &u.table, "xlsx");
                return self.write(&name, report::sheet(table, rows));
            }
            _ => return Note::Failed,
        };
        let name = self.file_name(&u.part, &u.table, "pdf");
        self.write(&name, report::pdf(doc, &title))
    }

    fn find_code(&mut self, table: &str, field: &str) -> Note {
        let code = self.code.trim().to_owned();
        let found = self
            .rows_of(table)
            .iter()
            .position(|r| r.get(field).is_some_and(|v| v.trim() == code));
        match found.filter(|_| !code.is_empty()) {
            Some(i) => {
                self.choose(table, i);
                Note::Saved
            }
            None => Note::NoCode,
        }
    }

    /// Does what the person pressed; `tr` names the documents' words.
    pub fn act(&mut self, act: Act, tr: &Translator) {
        let waiting = self.sure.take();
        let note = match act {
            Act::Screen(n) if n < self.plan.screens.len() => {
                self.screen = n;
                self.search.clear();
                None
            }
            Act::Screen(_) => None,
            Act::Choose { part, row } => {
                let Some(u) = self.parts().get(part).cloned() else {
                    return;
                };
                let rows = match u.part.as_str() {
                    "calendar" => self.calendar(&u).into_iter().map(|(_, i)| i).collect(),
                    _ => self.shown(&u),
                };
                if let Some(&index) = rows.get(row) {
                    self.choose(&u.table, index);
                }
                None
            }
            Act::New(table) => {
                self.chosen.remove(&table);
                self.form.remove(&table);
                None
            }
            Act::Save(table) => Some(self.save(&table)),
            Act::In(table) => Some(self.stock(&table, 1.0)),
            Act::Out(table) => Some(self.stock(&table, -1.0)),
            Act::Delete(table) => {
                self.sure = waiting;
                Some(self.delete(&table))
            }
            Act::FindCode { table, field } => Some(self.find_code(&table, &field)),
            Act::Filter { part, choice } => {
                if let Some(u) = self.parts().get(part).cloned() {
                    match choice {
                        Some(c) => self.filter.insert(u.table, c),
                        None => self.filter.remove(&u.table),
                    };
                }
                None
            }
            Act::Document(n) => Some(self.document(n, tr)),
            Act::Export(table) => {
                let rows = self.rows_of(&table);
                let bytes = self.table(&table).and_then(|t| report::sheet(t, rows));
                let name = self.file_name("sheet", &table, "xlsx");
                Some(self.write(&name, bytes))
            }
            Act::Month(by) => {
                self.month = (self.month + by).clamp(-1200, 1200);
                None
            }
        };
        self.note = note;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;

    #[test]
    fn days_from_the_epoch() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_434), (2025, 12, 12));
        assert_eq!(civil(-1), (1969, 12, 31));
        assert_eq!(civil(11_016), (2000, 2, 29));
    }

    #[test]
    fn stock_rows_are_kept_moved_and_removed() {
        let tmp = std::env::temp_dir().join(format!("appkit-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let tr = crate::i18n::translator(Lang::De);
        let plan = crate::templates::make("stock", "Lager", &tr).unwrap();
        let places = Places {
            data: tmp.join("data"),
            seed: tmp.join("app"),
            out: Some(tmp.join("out")),
        };
        let mut app = App::open(plan.clone(), places.clone());
        app.act(Act::Screen(1), &tr);
        app.act(Act::Save("items".into()), &tr);
        assert!(matches!(app.note, Some(Note::Unfit(_))), "a name is needed");
        app.set_field("items", "name", "Schraube");
        app.set_field("items", "quantity", "abc");
        app.act(Act::Save("items".into()), &tr);
        assert!(matches!(app.note, Some(Note::Unfit(_))), "no number");
        app.set_field("items", "quantity", "10");
        app.set_field("items", "minimum", "4");
        app.set_field("items", "code", "400638");
        app.act(Act::Save("items".into()), &tr);
        assert_eq!(app.note, Some(Note::Saved));
        app.amount = "7".into();
        app.act(Act::Out("items".into()), &tr);
        assert_eq!(app.rows_of("items")[0]["quantity"], "3");
        app.act(Act::Out("items".into()), &tr);
        assert_eq!(app.note, Some(Note::NotEnough));
        // kept in the data area: a new start sees the row
        let again = App::open(plan.clone(), places.clone());
        assert_eq!(again.rows_of("items").len(), 1);
        app.act(Act::Screen(0), &tr);
        let low = app
            .parts()
            .iter()
            .find(|p| p.part == "low_stock")
            .unwrap()
            .clone();
        assert_eq!(app.result(&low).as_deref(), Some("1"));
        app.act(Act::Document(0), &tr);
        assert!(matches!(app.note, Some(Note::Written(_))), "{:?}", app.note);
        app.act(Act::Screen(1), &tr);
        app.code = "400638".into();
        app.act(
            Act::FindCode {
                table: "items".into(),
                field: "code".into(),
            },
            &tr,
        );
        assert_eq!(app.note, Some(Note::Saved));
        app.act(Act::Delete("items".into()), &tr);
        assert_eq!(app.note, Some(Note::Sure));
        app.act(Act::Delete("items".into()), &tr);
        assert_eq!(app.note, Some(Note::Deleted));
        assert!(app.rows_of("items").is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn invoices_are_numbered_searched_and_filtered() {
        let tmp = std::env::temp_dir().join(format!("appkit-inv-{}", std::process::id()));
        let tr = crate::i18n::translator(Lang::En);
        let plan = crate::templates::make("invoices", "Bills", &tr).unwrap();
        let places = Places {
            data: tmp.join("data"),
            seed: tmp.join("app"),
            out: None,
        };
        let mut app = App::open(plan, places);
        app.act(Act::Screen(1), &tr);
        for (who, amount) in [("Ali", "10,50"), ("Bea", "4")] {
            app.act(Act::New("invoices".into()), &tr);
            app.set_field("invoices", "day", "2026-12-12");
            app.set_field("invoices", "customer", who);
            app.set_field("invoices", "amount", amount);
            app.act(Act::Save("invoices".into()), &tr);
            assert_eq!(app.note, Some(Note::Saved));
        }
        assert_eq!(app.rows_of("invoices")[1]["number"], "R-2");
        app.act(Act::Screen(0), &tr);
        let tiles = app
            .parts()
            .iter()
            .find(|p| p.part == "tiles")
            .unwrap()
            .clone();
        assert_eq!(app.tiles(&tiles)[1].1, "14.50");
        let table = app
            .parts()
            .iter()
            .find(|p| p.part == "table")
            .unwrap()
            .clone();
        app.search = "bea".into();
        assert_eq!(app.shown(&table), vec![1]);
        app.act(Act::Export("invoices".into()), &tr);
        assert_eq!(app.note, Some(Note::Failed), "no documents area given");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
