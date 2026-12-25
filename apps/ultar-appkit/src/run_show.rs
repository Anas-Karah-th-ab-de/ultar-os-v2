//! What the screens of the running app show besides rows: function results, tiles, charts
//! and the calendar.

use super::{today, App};
use crate::data;
use crate::plan::{FieldKind, Use};
use std::collections::BTreeMap;
use ultar_i18n::Lang;

impl App {
    /// The result of a function part, as shown to a person who reads `lang` (`None`: not a
    /// function that has one).
    pub fn result(&self, u: &Use, lang: Lang) -> Option<String> {
        let rows = self.rows_of(&u.table);
        let table = self.table(&u.table)?;
        let first_number = || {
            self.fields_of(u)
                .into_iter()
                .find(|f| table.field(f).is_some_and(|f| f.kind.numeric()))
        };
        Some(match u.part.as_str() {
            "count" => rows.len().to_string(),
            "sum" => data::amount(data::sum(rows, &first_number()?), lang),
            "average" => data::amount(data::average(rows, &first_number()?), lang),
            "low_stock" => data::low_stock(table, rows).len().to_string(),
            "stock_value" => {
                let price = u.params.get("price")?;
                data::amount(data::stock_value(table, rows, price), lang)
            }
            _ => return None,
        })
    }

    /// The function parts of this screen whose ids a tiles part lists, with their results.
    pub fn tiles(&self, u: &Use, lang: Lang) -> Vec<(String, String)> {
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
                Some((f.part.clone(), self.result(f, lang)?))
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
}
