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
    /// The folder for documents (none: the app has no such area and asks for each place).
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
    /// So many rows of a sheet were added.
    Added(usize),
    /// The file holds no sheet that can be read, or the picker could not ask.
    NoSheet,
    /// No column of the sheet has the name of a field (the fields' names).
    NoColumn(String),
    /// No row has the code the camera read; the form holds it for a new row.
    NewCode(String),
    /// The camera gives no picture.
    Camera(CameraFault),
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
    /// A step of what comes in from outside: a sheet, the camera.
    Bring(Bring),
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
    /// What comes in from outside: a sheet, a code from the camera.
    pub intake: Intake,
    places: Places,
}

/// A file to be written: its name and what is in it (`None`: it could not be made).
type Paper = (String, Option<Vec<u8>>);

fn rows_file(dir: &Path, table: &str) -> PathBuf {
    dir.join(format!("rows-{table}.json"))
}

/// Today as (year, month, day) in the person's zone (`ULTAR_ZONE` of the app launcher).
pub fn today() -> (i32, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let unix = i64::try_from(secs).unwrap_or(0);
    let local = unix + i64::from(ultar_i18n::tz::session_offset(unix));
    civil(local.div_euclid(86_400))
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
            intake: Intake::default(),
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

    /// Writes a file into the app's folder of the documents; an app without that area asks the
    /// person for the place ([`Intake::save`]).
    fn write(&mut self, (name, bytes): Paper) -> Option<Note> {
        let Some(bytes) = bytes else {
            return Some(Note::Failed);
        };
        let Some(out) = &self.places.out else {
            if !self.intake.files {
                return Some(Note::Failed);
            }
            self.intake.save = Some((name, bytes));
            return None;
        };
        let file = out.join(&name);
        let part = out.join(format!(".{name}.part"));
        let written = std::fs::create_dir_all(out).is_ok()
            && std::fs::write(&part, bytes).is_ok()
            && std::fs::rename(&part, &file).is_ok();
        if written {
            return Some(Note::Written(name));
        }
        let _ = std::fs::remove_file(&part);
        Some(Note::Failed)
    }

    /// What a file is called that holds `what`: `Mein Lager - Artikel.xlsx`.
    fn file_name(&self, what: &str, end: &str) -> String {
        let kept = |c: char| c.is_alphanumeric() || "-_".contains(c);
        let plain = |text: &str| {
            let words = text.split(|c| !kept(c)).filter(|w| !w.is_empty());
            let words: Vec<&str> = words.collect();
            words.join(" ").chars().take(60).collect::<String>()
        };
        let parts = [plain(&self.plan.name), plain(what)];
        let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        format!("{}.{end}", parts.join(" - "))
    }

    /// Standard document `n`: its file name and what is in it, or what is missing for it.
    fn document(&self, n: usize, tr: &Translator) -> Result<Paper, Note> {
        let u = self.plan.documents.get(n).ok_or(Note::Failed)?;
        let table = self.table(&u.table).ok_or(Note::Failed)?;
        let rows = self.rows_of(&u.table);
        let (y, m, d) = today();
        let date = format!("{y:04}-{m:02}-{d:02}");
        let title = u
            .params
            .get("title")
            .cloned()
            .unwrap_or_else(|| self.plan.name.clone());
        let mut what = table.name.clone();
        let doc = match u.part.as_str() {
            "pdf_list" => report::list(table, rows, &u.fields, &title, &date, tr),
            "pdf_stock" => {
                what = tr.t("appkit.doc.stock").into_owned();
                report::stock(table, rows, &title, &date, tr)
            }
            "pdf_row" => {
                let row = self.chosen_row(&u.table).ok_or(Note::NoRow)?;
                let first = table.fields.iter().find_map(|f| row.get(&f.id));
                what = first.cloned().unwrap_or(what);
                report::row(table, row, &title, &date, tr)
            }
            "sheet" => return Ok((self.file_name(&what, "xlsx"), report::sheet(table, rows))),
            _ => return Err(Note::Failed),
        };
        Ok((self.file_name(&what, "pdf"), report::pdf(doc, &title)))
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

    /// Chooses the row that is shown at `row` of the screen's part `part`.
    fn choose_shown(&mut self, part: usize, row: usize) {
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
                self.choose_shown(part, row);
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
            Act::Document(n) => match self.document(n, tr) {
                Ok(paper) => self.write(paper),
                Err(note) => Some(note),
            },
            Act::Export(table) => {
                let rows = self.rows_of(&table);
                let of = self.table(&table);
                let name = self.file_name(of.map_or("", |t| &t.name), "xlsx");
                let bytes = of.and_then(|t| report::sheet(t, rows));
                self.write((name, bytes))
            }
            Act::Month(by) => {
                self.month = (self.month + by).clamp(-1200, 1200);
                None
            }
            Act::Bring(step) => self.bring(step),
        };
        self.note = note;
    }
}

#[path = "run_intake.rs"]
mod intake;
#[path = "run_show.rs"]
mod show;

pub use intake::{Bring, CameraFault, Intake};

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
