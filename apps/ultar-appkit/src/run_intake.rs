//! What comes into the running app from outside: the rows of a sheet the person chose, and a code
//! the camera read – and the files that go out to a place the person chooses. The program asks the
//! launcher for the files and the camera service for the pictures; what they bring is judged here.

use super::{App, Note};
use crate::data::{self, Row};
use crate::incoming::{self, Fault, Incoming};

/// A step of a sheet or of the camera.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Bring {
    /// The person wants to read a sheet into this table.
    Sheet(String),
    /// The new rows of the sheet are added.
    Take,
    /// The sheet is put away, nothing is added.
    Leave,
    /// The camera is to read a code.
    Scan {
        /// The table.
        table: String,
        /// The code field.
        field: String,
    },
    /// The camera is not needed any more.
    EndScan,
}

/// Why the camera gives no picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraFault {
    /// No camera is connected.
    Missing,
    /// Another app uses it.
    Busy,
    /// The person did not allow it.
    Denied,
    /// It does not answer.
    Broken,
}

/// What comes in from outside, and what the app may ask for.
#[derive(Debug, Clone, Default)]
pub struct Intake {
    /// The app may ask for a file (the launcher's picker).
    pub files: bool,
    /// The app has a camera it may ask for.
    pub camera: bool,
    /// The table a sheet is to be chosen for; the program takes it and asks.
    pub sheet: Option<String>,
    /// The rows of a sheet that wait for a yes.
    pub rows: Option<Incoming>,
    /// A file a place is to be chosen for (its name, what is in it); the program takes it.
    pub save: Option<(String, Vec<u8>)>,
    /// Table and code field the camera reads for.
    pub scan: Option<(String, String)>,
}

impl App {
    /// Does a step; what it tells.
    pub(super) fn bring(&mut self, step: Bring) -> Option<Note> {
        match step {
            Bring::Sheet(table) => self.intake.sheet = Some(table),
            Bring::Leave => self.intake.rows = None,
            Bring::Take => return self.take_rows(),
            Bring::Scan { table, field } => self.intake.scan = Some((table, field)),
            Bring::EndScan => self.intake.scan = None,
        }
        None
    }

    /// The person chose `file` for `table`; `grid` is what is in it (`None`: no sheet). New rows
    /// wait for a yes ([`Bring::Take`]).
    pub fn sheet_read(&mut self, table: &str, file: &str, grid: Option<&[Vec<String>]>) {
        self.note = None;
        let (Some(t), Some(grid)) = (self.table(table), grid) else {
            self.note = Some(Note::NoSheet);
            return;
        };
        match incoming::read(t, self.rows_of(table), grid, file) {
            Ok(found) => self.intake.rows = Some(found),
            Err(Fault::Empty) => self.note = Some(Note::NoSheet),
            Err(Fault::NoColumn) => {
                let names: Vec<&str> = t.fields.iter().map(|f| f.name.as_str()).collect();
                self.note = Some(Note::NoColumn(names.join(", ")));
            }
        }
    }

    /// The field of `table` that counts on, and what stands before the number.
    fn counting(&self, table: &str) -> Option<(String, String)> {
        let mut parts = self.plan.screens.iter().flat_map(|s| &s.parts);
        let part = parts.find(|p| p.part == "next_number" && p.table == table)?;
        let of = |k: &str| part.params.get(k).cloned();
        Some((of("field")?, of("prefix").unwrap_or_default()))
    }

    /// Rows without a running number get the next ones.
    fn count_on(&self, table: &str, rows: &mut [Row]) {
        let Some((field, prefix)) = self.counting(table) else {
            return;
        };
        let highest = [
            data::next_number(self.rows_of(table), &field, &prefix),
            data::next_number(rows, &field, &prefix),
        ];
        let number = |n: &String| n.strip_prefix(&prefix)?.parse::<u64>().ok();
        let first = highest.iter().filter_map(number).max().unwrap_or(1);
        let without = rows.iter_mut().filter(|r| !r.contains_key(&field));
        for (next, row) in (first..).zip(without) {
            row.insert(field.clone(), format!("{prefix}{next}"));
        }
    }

    fn take_rows(&mut self) -> Option<Note> {
        let mut new = self.intake.rows.take()?;
        self.count_on(&new.table, &mut new.rows);
        let count = new.rows.len();
        let rows = self.rows.entry(new.table.clone()).or_default();
        let before = rows.len();
        rows.append(&mut new.rows);
        if self.keep(&new.table) {
            return Some(Note::Added(count));
        }
        // nothing was kept: the app shows what the next start will show
        if let Some(rows) = self.rows.get_mut(&new.table) {
            rows.truncate(before);
        }
        Some(Note::Failed)
    }

    /// The camera gives no picture: back to the screen, with the reason.
    pub fn camera_failed(&mut self, fault: CameraFault) {
        if self.intake.scan.take().is_some() {
            self.note = Some(Note::Camera(fault));
        }
    }

    /// The camera read `code`: the row that has it is chosen; without one the form is ready for a
    /// new row with this code.
    pub fn code_read(&mut self, code: &str) {
        let Some((table, field)) = self.intake.scan.take() else {
            return;
        };
        code.trim().clone_into(&mut self.code);
        self.note = Some(self.find_code(&table, &field));
        if self.note == Some(Note::NoCode) && !self.code.is_empty() {
            self.chosen.remove(&table);
            self.form.remove(&table);
            let code = self.code.clone();
            self.set_field(&table, &field, &code);
            self.note = Some(Note::NewCode(code));
        }
    }
}
