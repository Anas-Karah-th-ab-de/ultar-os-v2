//! Extending a plan: the steps the helper takes when a template lacks something the person
//! wants – another field, a table, a screen, a part on a screen, a document. A list of steps
//! is applied to a copy of the plan and kept only when the whole result is sound
//! ([`crate::plan::fault`]); otherwise nothing changes and the reason comes back in words.
//!
//! Only parts of the catalogue ([`crate::parts`]) can be added: what no part can do is not
//! written as code here (that is stage W3 of the workshop), and the refusal says so.

use crate::plan::{fault, id_of, Field, FieldKind, Plan, Screen, Stock, Table, Use};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Most steps of one change.
pub const MAX_STEPS: usize = 24;

/// A field as a step names it: the id is made from the name when it is left out.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct NewField {
    /// Its name as the person calls it.
    pub name: String,
    /// What it holds.
    pub kind: FieldKind,
    /// Its id (empty: made from the name).
    #[serde(default)]
    pub id: String,
    /// The choices of a choice field.
    #[serde(default)]
    pub choices: Vec<String>,
    /// A row needs it.
    #[serde(default)]
    pub required: bool,
}

impl NewField {
    fn field(&self) -> Field {
        let id = if self.id.trim().is_empty() {
            id_of(&self.name)
        } else {
            self.id.trim().to_owned()
        };
        Field {
            id,
            name: self.name.trim().to_owned(),
            kind: self.kind,
            choices: self.choices.iter().map(|c| c.trim().to_owned()).collect(),
            required: self.required,
        }
    }
}

/// One step.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Step {
    /// Renames the app.
    Rename {
        /// The new name.
        name: String,
    },
    /// Adds a table.
    AddTable {
        /// Its name.
        name: String,
        /// Its id (empty: made from the name).
        #[serde(default)]
        id: String,
        /// Its fields.
        fields: Vec<NewField>,
    },
    /// Adds a field at the end of a table (parts that show all fields show it too).
    AddField {
        /// The table.
        table: String,
        /// The field.
        field: NewField,
    },
    /// Removes a field (refused while a part or the stock still names it).
    RemoveField {
        /// The table.
        table: String,
        /// The field's id.
        field: String,
    },
    /// Sets the choices of a choice field.
    SetChoices {
        /// The table.
        table: String,
        /// The field's id.
        field: String,
        /// The choices.
        choices: Vec<String>,
    },
    /// Makes a table a stock list.
    SetStock {
        /// The table.
        table: String,
        /// The quantity field.
        quantity: String,
        /// The minimum field.
        #[serde(default)]
        minimum: Option<String>,
    },
    /// Adds a screen; menus and tabs that list screens list it too.
    AddScreen {
        /// Its title in the person's words.
        title: String,
        /// Its id (empty: made from the title).
        #[serde(default)]
        id: String,
        /// The parts on it, from the top.
        parts: Vec<Use>,
    },
    /// Removes a screen (also from menus and tabs).
    RemoveScreen {
        /// The screen's id.
        screen: String,
    },
    /// Adds a part to a screen (at the end, or before position `at`).
    AddPart {
        /// The screen's id.
        screen: String,
        /// The part.
        #[serde(flatten)]
        part: Use,
        /// Where (none: at the end).
        #[serde(default)]
        at: Option<usize>,
    },
    /// Removes the first part of that name from a screen.
    RemovePart {
        /// The screen's id.
        screen: String,
        /// The part's name.
        part: String,
    },
    /// Adds a standard document.
    AddDocument {
        /// The document part.
        #[serde(flatten)]
        part: Use,
    },
}

fn table_mut<'a>(plan: &'a mut Plan, id: &str) -> Result<&'a mut Table, String> {
    plan.tables
        .iter_mut()
        .find(|t| t.id == id)
        .ok_or_else(|| format!("there is no table {id}"))
}

fn screen_mut<'a>(plan: &'a mut Plan, id: &str) -> Result<&'a mut Screen, String> {
    plan.screens
        .iter_mut()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("there is no screen {id}"))
}

/// The `screens` setting of every menu and tabs part, changed by `edit`.
fn navigation(plan: &mut Plan, edit: impl Fn(Vec<String>) -> Vec<String>) {
    for screen in &mut plan.screens {
        for u in &mut screen.parts {
            if matches!(u.part.as_str(), "menu" | "tabs") {
                if let Some(list) = u.params.get_mut("screens") {
                    let ids = list.split(',').map(|s| s.trim().to_owned()).collect();
                    *list = edit(ids).join(",");
                }
            }
        }
    }
}

fn no_part(part: &str) -> String {
    format!(
        "no such part: {part}; only the parts of the catalogue can be used (app_templates lists them), a function no part has cannot be added"
    )
}

fn apply(plan: &mut Plan, step: Step) -> Result<(), String> {
    match step {
        Step::Rename { name } => plan.name = name.trim().to_owned(),
        Step::AddTable { name, id, fields } => {
            let id = if id.trim().is_empty() {
                id_of(&name)
            } else {
                id.trim().to_owned()
            };
            plan.tables.push(Table {
                id,
                name: name.trim().to_owned(),
                fields: fields.iter().map(NewField::field).collect(),
                stock: None,
            });
        }
        Step::AddField { table, field } => table_mut(plan, &table)?.fields.push(field.field()),
        Step::RemoveField { table, field } => {
            let named = plan
                .screens
                .iter()
                .flat_map(|s| &s.parts)
                .chain(&plan.documents);
            if named
                .filter(|u| u.table == table)
                .any(|u| u.fields.contains(&field) || u.params.values().any(|v| *v == field))
            {
                return Err(format!("a part still names the field {field} of {table}"));
            }
            let t = table_mut(plan, &table)?;
            let before = t.fields.len();
            t.fields.retain(|f| f.id != field);
            if t.fields.len() == before {
                return Err(format!("table {table} has no field {field}"));
            }
        }
        Step::SetChoices {
            table,
            field,
            choices,
        } => {
            let t = table_mut(plan, &table)?;
            let f = t
                .fields
                .iter_mut()
                .find(|f| f.id == field)
                .ok_or_else(|| format!("table {table} has no field {field}"))?;
            f.kind = FieldKind::Choice;
            f.choices = choices.iter().map(|c| c.trim().to_owned()).collect();
        }
        Step::SetStock {
            table,
            quantity,
            minimum,
        } => table_mut(plan, &table)?.stock = Some(Stock { quantity, minimum }),
        Step::AddScreen { title, id, parts } => {
            let id = if id.trim().is_empty() {
                id_of(&title)
            } else {
                id.trim().to_owned()
            };
            if let Some(u) = parts.iter().find(|u| crate::parts::find(&u.part).is_none()) {
                return Err(no_part(&u.part));
            }
            let new = id.clone();
            navigation(plan, |mut ids| {
                ids.push(new.clone());
                ids
            });
            plan.screens.push(Screen {
                id,
                title: title.trim().to_owned(),
                parts,
            });
        }
        Step::RemoveScreen { screen } => {
            let before = plan.screens.len();
            plan.screens.retain(|s| s.id != screen);
            if plan.screens.len() == before {
                return Err(format!("there is no screen {screen}"));
            }
            navigation(plan, |ids| {
                ids.into_iter().filter(|i| *i != screen).collect()
            });
        }
        Step::AddPart { screen, part, at } => {
            if crate::parts::find(&part.part).is_none() {
                return Err(no_part(&part.part));
            }
            let s = screen_mut(plan, &screen)?;
            let at = at.unwrap_or(s.parts.len()).min(s.parts.len());
            s.parts.insert(at, part);
        }
        Step::RemovePart { screen, part } => {
            let s = screen_mut(plan, &screen)?;
            let at = s
                .parts
                .iter()
                .position(|u| u.part == part)
                .ok_or_else(|| format!("screen {screen} has no part {part}"))?;
            s.parts.remove(at);
        }
        Step::AddDocument { part } => {
            if crate::parts::find(&part.part).is_none() {
                return Err(no_part(&part.part));
            }
            plan.documents.push(part);
        }
    }
    Ok(())
}

/// The plan after `steps`, when every step applies and the result is sound; otherwise the
/// reason in words (with the number of the step that failed) and `plan` is left as it was.
pub fn change(plan: &Plan, steps: Vec<Step>) -> Result<Plan, String> {
    if steps.is_empty() || steps.len() > MAX_STEPS {
        return Err(format!("a change has 1 to {MAX_STEPS} steps"));
    }
    let mut next = plan.clone();
    for (n, step) in steps.into_iter().enumerate() {
        apply(&mut next, step).map_err(|why| format!("step {}: {why}", n + 1))?;
    }
    match fault(&next) {
        Some(why) => Err(why),
        None => Ok(next),
    }
}

/// The steps written as JSON (a list, or one step); the reason in words when they cannot be
/// read.
pub fn read(text: &str) -> Result<Vec<Step>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("the steps are no JSON: {e}"))?;
    let list = match value {
        serde_json::Value::Array(list) => list,
        one => vec![one],
    };
    list.into_iter()
        .enumerate()
        .map(|(n, v)| serde_json::from_value(v).map_err(|e| format!("step {}: {e}", n + 1)))
        .collect()
}

/// The plan in a few lines for the helper's model: tables with their fields, screens with
/// their parts, documents.
pub fn summary(plan: &Plan) -> String {
    let mut out = format!("app {}\n", plan.name);
    for t in &plan.tables {
        let fields: Vec<String> = t
            .fields
            .iter()
            .map(|f| {
                let kind = serde_json::to_value(f.kind)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default();
                format!(
                    "{} ({kind}{})",
                    f.id,
                    if f.required { ", needed" } else { "" }
                )
            })
            .collect();
        out.push_str(&format!(
            "table {} \"{}\": {}\n",
            t.id,
            t.name,
            fields.join(", ")
        ));
    }
    for s in &plan.screens {
        let parts: Vec<String> = s.parts.iter().map(describe_use).collect();
        out.push_str(&format!("screen {}: {}\n", s.id, parts.join(", ")));
    }
    if !plan.documents.is_empty() {
        let docs: Vec<String> = plan.documents.iter().map(describe_use).collect();
        out.push_str(&format!("documents: {}\n", docs.join(", ")));
    }
    out
}

fn describe_use(u: &Use) -> String {
    let mut text = u.part.clone();
    if !u.table.is_empty() {
        text.push_str(&format!(" on {}", u.table));
    }
    if !u.fields.is_empty() {
        text.push_str(&format!(" [{}]", u.fields.join(" ")));
    }
    let params: BTreeMap<_, _> = u.params.iter().collect();
    if !params.is_empty() {
        let p: Vec<String> = params.iter().map(|(k, v)| format!("{k}={v}")).collect();
        text.push_str(&format!(" ({})", p.join(" ")));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;
    use ultar_i18n::Lang;

    fn tasks() -> Plan {
        templates::make("tasks", "Aufgaben", &crate::i18n::translator(Lang::De)).unwrap()
    }

    #[test]
    fn a_template_is_extended_step_by_step_and_menus_follow() {
        let steps = read(
            r#"[
              {"op":"add_field","table":"tasks","field":{"name":"Kosten","kind":"money"}},
              {"op":"add_screen","title":"Kosten","parts":[
                 {"part":"sum","table":"tasks","fields":["kosten"],"params":{"id":"k"}},
                 {"part":"tiles","table":"tasks","params":{"show":"k"}},
                 {"part":"chart","table":"tasks","fields":["kosten"],"params":{"by":"status"}}]},
              {"op":"add_part","screen":"overview","part":"search","table":"tasks","at":1}
            ]"#,
        )
        .unwrap();
        let plan = change(&tasks(), steps).unwrap();
        assert!(plan.table("tasks").unwrap().field("kosten").is_some());
        assert_eq!(plan.screens[0].parts[1].part, "search");
        let menu = &plan.screens[0].parts[0].params["screens"];
        assert_eq!(menu, "overview,entry,kosten");
        assert!(summary(&plan).contains("kosten (money)"));
    }

    #[test]
    fn a_bad_step_changes_nothing_and_says_why() {
        let plan = tasks();
        let missing = read(r#"{"op":"add_part","screen":"overview","part":"send_mail"}"#).unwrap();
        let why = change(&plan, missing).unwrap_err();
        assert!(why.contains("no such part: send_mail"), "{why}");
        let wrong = read(r#"{"op":"add_part","screen":"overview","part":"sum","table":"tasks","fields":["title"]}"#).unwrap();
        assert!(change(&plan, wrong).unwrap_err().contains("cannot work"));
        let named = read(r#"{"op":"remove_field","table":"tasks","field":"status"}"#).unwrap();
        assert!(change(&plan, named).unwrap_err().contains("still names"));
        let gone = read(r#"[{"op":"remove_screen","screen":"entry"}]"#).unwrap();
        let fewer = change(&plan, gone).unwrap();
        assert_eq!(fewer.screens[0].parts[0].params["screens"], "overview");
        assert!(read("not json").is_err());
        assert!(read(r#"{"op":"write_code"}"#).is_err());
        assert!(change(&plan, Vec::new()).is_err());
    }
}
