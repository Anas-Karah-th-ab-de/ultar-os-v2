//! Templates: finished plans the helper starts an app from. A wish such as "an app for my
//! customer appointments" begins with the template closest to it; what the template lacks
//! the helper adds with [`crate::change`] – a field, a table, a screen, a part – and every
//! step is checked like any plan ([`crate::plan::fault`]). The names of tables, fields and
//! choices come from the kit's catalogue in the person's language (`appkit.tpl.*`); they are
//! data of the plan from then on and the person may rename them.

use crate::plan::{Field, FieldKind, Plan, Screen, Stock, Table, Use};
use std::collections::BTreeMap;
use ultar_i18n::Translator;

/// One template.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Template {
    /// Its stable name.
    pub id: &'static str,
    /// What it is for, for the helper's model.
    pub about: &'static str,
}

/// Every template of the kit.
pub const TEMPLATES: [Template; 5] = [
    Template {
        id: "stock",
        about: "stock list: articles with code, quantity, minimum, price and place; low stock, stock value, goods in and out, stock overview as PDF",
    },
    Template {
        id: "appointments",
        about: "customers and their appointments: a calendar of appointments by day, customers with phone and e-mail, done or not",
    },
    Template {
        id: "tasks",
        about: "tasks with due day, status (open, in progress, done) and priority; filter by status, count of tasks",
    },
    Template {
        id: "invoices",
        about: "invoices or receipts with running number, day, customer, amount and paid; sum of amounts, one invoice as PDF sheet",
    },
    Template {
        id: "contacts",
        about: "contacts or members with phone, e-mail, company, city and a note; search, list, details, list as PDF",
    },
];

/// The template called `id`.
pub fn find(id: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.id == id)
}

/// The templates in words for the helper's model: one line each.
pub fn describe() -> String {
    TEMPLATES
        .iter()
        .map(|t| format!("{}: {}\n", t.id, t.about))
        .collect()
}

/// Builds plans with names in one language.
struct Words<'a> {
    tr: &'a Translator,
    template: &'static str,
}

impl Words<'_> {
    fn name(&self, id: &str) -> String {
        self.tr
            .t(&format!("appkit.tpl.{}.{id}", self.template))
            .into_owned()
    }

    fn field(&self, id: &str, kind: FieldKind) -> Field {
        Field {
            id: id.to_owned(),
            name: self.name(id),
            kind,
            choices: Vec::new(),
            required: false,
        }
    }

    fn needed(&self, id: &str, kind: FieldKind) -> Field {
        Field {
            required: true,
            ..self.field(id, kind)
        }
    }

    fn choice(&self, id: &str, choices: &[&str]) -> Field {
        Field {
            choices: choices
                .iter()
                .map(|c| self.name(&format!("{id}.{c}")))
                .collect(),
            ..self.field(id, FieldKind::Choice)
        }
    }

    fn table(&self, id: &str, fields: Vec<Field>) -> Table {
        Table {
            id: id.to_owned(),
            name: self.name(id),
            fields,
            stock: None,
        }
    }
}

fn part(part: &str, table: &str, fields: &[&str], params: &[(&str, &str)]) -> Use {
    Use {
        part: part.to_owned(),
        table: table.to_owned(),
        fields: fields.iter().map(|f| (*f).to_owned()).collect(),
        params: params
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn screen(id: &str, parts: Vec<Use>) -> Screen {
    Screen {
        id: id.to_owned(),
        title: format!("appkit.screen.{id}"),
        parts,
    }
}

fn stock(w: &Words) -> (Vec<Table>, Vec<Screen>, Vec<Use>) {
    use FieldKind::{Code, Money, Number, Text};
    let mut items = w.table(
        "items",
        vec![
            w.needed("name", Text),
            w.field("code", Code),
            w.field("quantity", Number),
            w.field("minimum", Number),
            w.field("price", Money),
            w.field("place", Text),
        ],
    );
    items.stock = Some(Stock {
        quantity: "quantity".to_owned(),
        minimum: Some("minimum".to_owned()),
    });
    let t = "items";
    let screens = vec![
        screen(
            "overview",
            vec![
                part("menu", "", &[], &[("screens", "overview,entry")]),
                part("count", t, &[], &[("id", "count")]),
                part("low_stock", t, &[], &[("id", "low")]),
                part(
                    "stock_value",
                    t,
                    &[],
                    &[("id", "value"), ("price", "price")],
                ),
                part("tiles", t, &[], &[("show", "count,low,value")]),
                part("search", t, &[], &[]),
                part(
                    "table",
                    t,
                    &["name", "code", "quantity", "minimum", "place"],
                    &[],
                ),
            ],
        ),
        screen(
            "entry",
            vec![
                part("menu", "", &[], &[("screens", "overview,entry")]),
                part("scan", t, &[], &[("field", "code")]),
                part("list", t, &["name", "quantity"], &[]),
                part("form", t, &[], &[]),
                part("stock_in", t, &[], &[]),
                part("stock_out", t, &[], &[]),
                part("import_sheet", t, &[], &[]),
                part("delete_row", t, &[], &[]),
            ],
        ),
    ];
    let docs = vec![part("pdf_stock", t, &[], &[]), part("sheet", t, &[], &[])];
    (vec![items], screens, docs)
}

fn appointments(w: &Words) -> (Vec<Table>, Vec<Screen>, Vec<Use>) {
    use FieldKind::{Date, Flag, Text};
    let customers = w.table(
        "customers",
        vec![
            w.needed("name", Text),
            w.field("phone", Text),
            w.field("email", Text),
            w.field("note", Text),
        ],
    );
    let visits = w.table(
        "visits",
        vec![
            w.needed("day", Date),
            w.field("time", Text),
            w.needed("customer", Text),
            w.field("topic", Text),
            w.field("done", Flag),
        ],
    );
    let docs = vec![part(
        "pdf_list",
        "visits",
        &["day", "time", "customer", "topic"],
        &[],
    )];
    (vec![customers, visits], appointment_screens(), docs)
}

fn appointment_screens() -> Vec<Screen> {
    let menu = || part("menu", "", &[], &[("screens", "calendar,entry,customers")]);
    vec![
        screen(
            "calendar",
            vec![
                menu(),
                part("calendar", "visits", &["day", "customer"], &[]),
                part(
                    "table",
                    "visits",
                    &["day", "time", "customer", "topic", "done"],
                    &[("sort", "day")],
                ),
            ],
        ),
        screen(
            "entry",
            vec![
                menu(),
                part("list", "visits", &["customer", "day"], &[("sort", "day")]),
                part("form", "visits", &[], &[]),
                part("delete_row", "visits", &[], &[]),
            ],
        ),
        screen(
            "customers",
            vec![
                menu(),
                part("search", "customers", &[], &[]),
                part("list", "customers", &["name", "phone"], &[("sort", "name")]),
                part("form", "customers", &[], &[]),
                part("delete_row", "customers", &[], &[]),
            ],
        ),
    ]
}

fn tasks(w: &Words) -> (Vec<Table>, Vec<Screen>, Vec<Use>) {
    use FieldKind::{Date, Text};
    let t = "tasks";
    let table = w.table(
        t,
        vec![
            w.needed("title", Text),
            w.field("due", Date),
            w.choice("status", &["open", "doing", "done"]),
            w.choice("priority", &["high", "normal", "low"]),
            w.field("note", Text),
        ],
    );
    let menu = || part("menu", "", &[], &[("screens", "overview,entry")]);
    let screens = vec![
        screen(
            "overview",
            vec![
                menu(),
                part("count", t, &[], &[("id", "count")]),
                part("tiles", t, &[], &[("show", "count")]),
                part("filter", t, &["status"], &[]),
                part("list", t, &["title", "due"], &[("sort", "due")]),
            ],
        ),
        screen(
            "entry",
            vec![
                menu(),
                part("list", t, &["title", "status"], &[]),
                part("form", t, &[], &[]),
                part("delete_row", t, &[], &[]),
            ],
        ),
    ];
    let docs = vec![part(
        "pdf_list",
        t,
        &["title", "due", "status", "priority"],
        &[],
    )];
    (vec![table], screens, docs)
}

fn invoices(w: &Words) -> (Vec<Table>, Vec<Screen>, Vec<Use>) {
    use FieldKind::{Code, Date, Flag, Money, Text};
    let t = "invoices";
    let table = w.table(
        t,
        vec![
            w.field("number", Code),
            w.needed("day", Date),
            w.needed("customer", Text),
            w.field("item", Text),
            w.needed("amount", Money),
            w.field("paid", Flag),
        ],
    );
    let menu = || part("menu", "", &[], &[("screens", "overview,entry")]);
    let screens = vec![
        screen(
            "overview",
            vec![
                menu(),
                part("count", t, &[], &[("id", "count")]),
                part("sum", t, &["amount"], &[("id", "total")]),
                part("tiles", t, &[], &[("show", "count,total")]),
                part("search", t, &[], &[]),
                part(
                    "table",
                    t,
                    &["number", "day", "customer", "amount", "paid"],
                    &[("sort", "day")],
                ),
            ],
        ),
        screen(
            "entry",
            vec![
                menu(),
                part("list", t, &["number", "customer"], &[]),
                part(
                    "next_number",
                    t,
                    &[],
                    &[("field", "number"), ("prefix", "R-")],
                ),
                part("form", t, &[], &[]),
                part("delete_row", t, &[], &[]),
            ],
        ),
    ];
    let docs = vec![
        part("pdf_row", t, &[], &[]),
        part(
            "pdf_list",
            t,
            &["number", "day", "customer", "amount", "paid"],
            &[],
        ),
        part("sheet", t, &[], &[]),
    ];
    (vec![table], screens, docs)
}

fn contacts(w: &Words) -> (Vec<Table>, Vec<Screen>, Vec<Use>) {
    use FieldKind::Text;
    let t = "contacts";
    let table = w.table(
        t,
        vec![
            w.needed("name", Text),
            w.field("phone", Text),
            w.field("email", Text),
            w.field("company", Text),
            w.field("city", Text),
            w.field("note", Text),
        ],
    );
    let menu = || part("menu", "", &[], &[("screens", "search,entry")]);
    let screens = vec![
        screen(
            "search",
            vec![
                menu(),
                part("search", t, &[], &[]),
                part("list", t, &["name", "phone"], &[("sort", "name")]),
                part("detail", t, &[], &[]),
            ],
        ),
        screen(
            "entry",
            vec![
                menu(),
                part("list", t, &["name", "company"], &[]),
                part("form", t, &[], &[]),
                part("delete_row", t, &[], &[]),
            ],
        ),
    ];
    let docs = vec![
        part("pdf_list", t, &["name", "phone", "email", "city"], &[]),
        part("sheet", t, &[], &[]),
    ];
    (vec![table], screens, docs)
}

/// A new plan called `name` from the template `id`, its tables and fields named in the
/// language of `tr` (`None`: there is no such template).
pub fn make(id: &str, name: &str, tr: &Translator) -> Option<Plan> {
    let template = find(id)?;
    let w = Words {
        tr,
        template: template.id,
    };
    let (tables, screens, documents) = match template.id {
        "stock" => stock(&w),
        "appointments" => appointments(&w),
        "tasks" => tasks(&w),
        "invoices" => invoices(&w),
        _ => contacts(&w),
    };
    Some(Plan {
        name: name.trim().to_owned(),
        tables,
        screens,
        documents,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;

    #[test]
    fn every_template_is_a_sound_plan_in_every_language() {
        for lang in [Lang::Ar, Lang::En, Lang::De] {
            let tr = crate::i18n::translator(lang);
            for t in TEMPLATES {
                let plan = make(t.id, "Test", &tr).unwrap();
                assert_eq!(crate::plan::fault(&plan), None, "{} {lang:?}", t.id);
                for table in &plan.tables {
                    assert!(!table.name.starts_with("appkit."), "{}", table.name);
                    for f in &table.fields {
                        assert!(!f.name.starts_with("appkit."), "{} {}", t.id, f.name);
                        assert!(f.choices.iter().all(|c| !c.starts_with("appkit.")));
                    }
                }
            }
        }
        assert!(make("shop", "x", &crate::i18n::translator(Lang::En)).is_none());
        assert_eq!(describe().lines().count(), TEMPLATES.len());
    }
}
