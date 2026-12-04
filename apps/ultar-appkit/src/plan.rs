//! The plan of an app: its tables, its screens and the parts that stand on them. A plan is a
//! description (`app.uapp`, JSON) – the helper writes it, the kit checks it and runs it.

use crate::parts::{self, Kind, Needs};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most tables, fields of a table, screens, and parts of a screen.
pub const MAX: (usize, usize, usize, usize) = (20, 40, 30, 12);

/// What a field holds.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    /// Any text.
    Text,
    /// A number.
    Number,
    /// An amount of money.
    Money,
    /// A day.
    Date,
    /// Yes or no.
    Flag,
    /// One of the field's choices.
    Choice,
    /// A barcode, article or serial number: text that identifies the row.
    Code,
}

impl FieldKind {
    /// Whether the functions can compute with it.
    pub fn numeric(self) -> bool {
        matches!(self, Self::Number | Self::Money)
    }
}

/// One field of a table.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Field {
    /// Stable id inside its table.
    pub id: String,
    /// Its name as the person wrote it (data, shown as it is).
    pub name: String,
    /// What it holds.
    pub kind: FieldKind,
    /// The choices of a [`FieldKind::Choice`] field.
    #[serde(default)]
    pub choices: Vec<String>,
    /// A row needs it.
    #[serde(default)]
    pub required: bool,
}

/// Which fields of a table are its stock.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Stock {
    /// The quantity on hand.
    pub quantity: String,
    /// The quantity at which to reorder (none: the functions take 0).
    #[serde(default)]
    pub minimum: Option<String>,
}

/// One table.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Table {
    /// Stable id.
    pub id: String,
    /// Its name as the person calls it.
    pub name: String,
    /// Its fields, in order.
    pub fields: Vec<Field>,
    /// Its stock fields, when it is a stock list.
    #[serde(default)]
    pub stock: Option<Stock>,
}

impl Table {
    /// The field called `id`.
    pub fn field(&self, id: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.id == id)
    }
}

/// One part in use.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Use {
    /// The part ([`parts::PARTS`]).
    pub part: String,
    /// The table it works on (empty for a part that needs none).
    #[serde(default)]
    pub table: String,
    /// The fields it shows or computes with, in order (empty: all).
    #[serde(default)]
    pub fields: Vec<String>,
    /// Its settings by name.
    #[serde(default)]
    pub params: BTreeMap<String, String>,
}

/// One screen.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Screen {
    /// Stable id.
    pub id: String,
    /// Its title: a key of the kit's catalogue (`appkit.screen.*`) or the person's own words.
    pub title: String,
    /// The parts on it, from the top.
    pub parts: Vec<Use>,
}

/// The plan of one app.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Plan {
    /// The app's name as the person calls it.
    pub name: String,
    /// Its tables.
    pub tables: Vec<Table>,
    /// Its screens; the first one opens.
    pub screens: Vec<Screen>,
    /// Its standard documents.
    #[serde(default)]
    pub documents: Vec<Use>,
}

impl Plan {
    /// The table called `id`.
    pub fn table(&self, id: &str) -> Option<&Table> {
        self.tables.iter().find(|t| t.id == id)
    }
}

/// A stable id from a name: lower-case letters and digits of any script, the rest `_`.
pub fn id_of(name: &str) -> String {
    let id: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    id.trim_matches('_').chars().take(40).collect()
}

fn plain(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= 40
        && id.chars().all(|c| c.is_alphanumeric() || c == '_')
}

fn unique<'a>(ids: impl Iterator<Item = &'a str>) -> bool {
    let mut seen: Vec<&str> = ids.collect();
    let all = seen.len();
    seen.sort_unstable();
    seen.dedup();
    seen.len() == all
}

fn table_fault(t: &Table) -> Option<String> {
    if !plain(&t.id) || t.fields.is_empty() || t.fields.len() > MAX.1 {
        return Some(format!(
            "table {}: a plain id and 1 to {} fields",
            t.id, MAX.1
        ));
    }
    if !unique(t.fields.iter().map(|f| f.id.as_str())) || t.fields.iter().any(|f| !plain(&f.id)) {
        return Some(format!("table {}: field ids are plain and unique", t.id));
    }
    if let Some(f) = t
        .fields
        .iter()
        .find(|f| f.kind == FieldKind::Choice && f.choices.is_empty())
    {
        return Some(format!(
            "field {} of {} is a choice without choices",
            f.id, t.id
        ));
    }
    let stock = t.stock.as_ref()?;
    let numeric = |id: &str| t.field(id).is_some_and(|f| f.kind.numeric());
    let minimum = stock.minimum.as_deref();
    if !numeric(&stock.quantity) || minimum.is_some_and(|m| !numeric(m)) {
        return Some(format!(
            "table {}: the stock fields are number fields of the table",
            t.id
        ));
    }
    None
}

fn needs_fault(plan: &Plan, u: &Use, needs: Needs) -> Option<String> {
    if needs == Needs::Nothing {
        return None;
    }
    let Some(table) = plan.table(&u.table) else {
        return Some(format!(
            "{} needs a table; there is no table {}",
            u.part, u.table
        ));
    };
    if let Some(missing) = u.fields.iter().find(|f| table.field(f).is_none()) {
        return Some(format!(
            "{}: table {} has no field {missing}",
            u.part, table.id
        ));
    }
    // a part with no named fields works on all fields of its table
    let named: Vec<&Field> = table
        .fields
        .iter()
        .filter(|f| u.fields.is_empty() || u.fields.contains(&f.id))
        .collect();
    let has = |want: &dyn Fn(FieldKind) -> bool| named.iter().any(|f| want(f.kind));
    let ok = match needs {
        Needs::Nothing | Needs::Table => true,
        Needs::Number => has(&FieldKind::numeric),
        Needs::Date => has(&|k| k == FieldKind::Date),
        Needs::Choice => has(&|k| k == FieldKind::Choice),
        Needs::Stock => table.stock.is_some(),
    };
    (!ok).then(|| format!("{} cannot work on these fields of {}", u.part, table.id))
}

fn use_fault(plan: &Plan, u: &Use, document: bool) -> Option<String> {
    let Some(part) = parts::find(&u.part) else {
        return Some(format!("no such part: {}", u.part));
    };
    if (part.kind == Kind::Document) != document {
        return Some(format!(
            "{} belongs {}",
            part.id,
            if document {
                "on a screen"
            } else {
                "to the documents"
            }
        ));
    }
    if let Some(p) = u.params.keys().find(|p| !part.params.contains(&p.as_str())) {
        return Some(format!("{} has no setting {p}", part.id));
    }
    if let Some(list) = u.params.get("screens") {
        let known = |id: &str| plan.screens.iter().any(|s| s.id == id.trim());
        if let Some(missing) = list.split(',').find(|id| !known(id)) {
            return Some(format!(
                "{}: there is no screen {}",
                part.id,
                missing.trim()
            ));
        }
    }
    needs_fault(plan, u, part.needs)
}

/// Why `plan` cannot be used, in words for the helper's model (`None`: it is sound).
pub fn fault(plan: &Plan) -> Option<String> {
    if plan.name.trim().is_empty() {
        return Some("the app needs a name".to_owned());
    }
    if plan.tables.is_empty() || plan.tables.len() > MAX.0 {
        return Some(format!("an app has 1 to {} tables", MAX.0));
    }
    if plan.screens.is_empty() || plan.screens.len() > MAX.2 {
        return Some(format!("an app has 1 to {} screens", MAX.2));
    }
    if !unique(plan.tables.iter().map(|t| t.id.as_str()))
        || !unique(plan.screens.iter().map(|s| s.id.as_str()))
    {
        return Some("table ids and screen ids are unique".to_owned());
    }
    if let Some(why) = plan.tables.iter().find_map(table_fault) {
        return Some(why);
    }
    for s in &plan.screens {
        if !plain(&s.id) || s.parts.is_empty() || s.parts.len() > MAX.3 {
            return Some(format!(
                "screen {}: a plain id and 1 to {} parts",
                s.id, MAX.3
            ));
        }
        if let Some(why) = s.parts.iter().find_map(|u| use_fault(plan, u, false)) {
            return Some(format!("screen {}: {why}", s.id));
        }
    }
    plan.documents.iter().find_map(|u| use_fault(plan, u, true))
}
