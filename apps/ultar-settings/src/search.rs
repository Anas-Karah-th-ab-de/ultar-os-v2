//! The search of Settings (UI plan L6, §3.4): finds areas by their name, their group and
//! their synonyms (`app.settings.synonyms.<area>` of the catalog: other words people use,
//! Arabic without vowel marks and in its spelling variants – "واي فاي", "وايفاي", "الشبكة
//! اللاسلكية"), and the rows the pages show. Text is compared after [`fold`]: lower case,
//! no Arabic vowel marks or tatweel, one form of alef, ya, ta marbuta and hamza carriers, and
//! once more with letters and digits only ("وايفاي" finds "واي فاي", "wifi" finds "Wi-Fi").

use crate::areas::{PageKind, AREAS, GROUPS};
use crate::state::State;
use ultar_i18n::Translator;

/// Most rows a search lists (the areas are always all listed).
pub const MAX_ROWS: usize = 30;

/// One row found: the area that shows it and the setting's key and label key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowHit {
    /// Index into [`AREAS`].
    pub area: usize,
    /// The setting's key (the page highlights its row).
    pub key: String,
    /// The catalog key of its label.
    pub label: String,
}

/// What a search found, grouped.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hits {
    /// Areas, in the order of `order`.
    pub areas: Vec<usize>,
    /// Rows of the areas' pages.
    pub rows: Vec<RowHit>,
}

impl Hits {
    /// Nothing found.
    pub fn is_empty(&self) -> bool {
        self.areas.is_empty() && self.rows.is_empty()
    }
}

/// `true` for Arabic vowel marks, Quranic marks and the tatweel (dropped by [`fold`]).
fn is_mark(c: char) -> bool {
    matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' | '\u{06D6}'..='\u{06ED}')
}

/// One form for letters written in several ways.
fn one_form(c: char) -> char {
    match c {
        // alef with hamza above/below, with madda, wasla → alef
        '\u{0623}' | '\u{0625}' | '\u{0622}' | '\u{0671}' => '\u{0627}',
        // alef maqsura, ya with hamza → ya
        '\u{0649}' | '\u{0626}' => '\u{064A}',
        // ta marbuta → ha
        '\u{0629}' => '\u{0647}',
        // waw with hamza → waw
        '\u{0624}' => '\u{0648}',
        other => other,
    }
}

/// The text as searches compare it.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().filter(|c| !is_mark(*c)) {
        for lower in c.to_lowercase() {
            out.push(one_form(lower));
        }
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    words.join(" ")
}

/// Only the letters and digits of folded text ("wi-fi" and "wi fi" are "wifi").
fn letters(folded: &str) -> String {
    folded.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Byte offsets where a word of folded text begins (after a space or a sign).
fn word_starts(folded: &str) -> impl Iterator<Item = usize> + '_ {
    let mut before = None;
    folded.char_indices().filter_map(move |(at, c)| {
        let starts = c.is_alphanumeric() && !before.is_some_and(char::is_alphanumeric);
        before = Some(c);
        starts.then_some(at)
    })
}

/// A prepared query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    folded: String,
    joined: String,
}

impl Query {
    /// `None` for a query of only spaces or marks.
    pub fn new(text: &str) -> Option<Query> {
        let folded = fold(text);
        let joined = letters(&folded);
        (!joined.is_empty()).then_some(Query { folded, joined })
    }

    /// `true` when `text` contains the query (also when spaces differ).
    pub fn matches(&self, text: &str) -> bool {
        let folded = fold(text);
        if folded.contains(&self.folded) {
            return true;
        }
        // "wi fi" and "wi-fi" are "wifi", but only from the start of a word: "ssh" is not in
        // "press shortcut"
        let found = word_starts(&folded).any(|at| letters(&folded[at..]).starts_with(&self.joined));
        found
    }
}

/// The synonyms of an area (comma-separated in the catalog; none when it has no entry).
pub fn synonyms(tr: &Translator, area: &str) -> Vec<String> {
    let key = format!("app.settings.synonyms.{area}");
    if !tr.has(&key) {
        return Vec::new();
    }
    let list = tr.t(&key);
    list.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `true` when area `index` is found by `query`: its name, its group's heading, a synonym, or
/// a row its page shows.
pub fn area_matches(tr: &Translator, state: &State, index: usize, query: &Query) -> bool {
    let Some(area) = AREAS.get(index) else {
        return false;
    };
    let own = query.matches(&tr.t(&area.label_key()));
    let group =
        crate::areas::group_of(index).is_some_and(|g| query.matches(&tr.t(&GROUPS[g].label_key())));
    let synonym = synonyms(tr, area.id).iter().any(|s| query.matches(s));
    own || group || synonym || !rows_of(tr, state, index, query).is_empty()
}

/// The rows of area `index` whose label is found by `query` (only rows the page shows).
fn rows_of(tr: &Translator, state: &State, index: usize, query: &Query) -> Vec<RowHit> {
    let Some(PageKind::Panel(id)) = AREAS.get(index).map(|a| a.page) else {
        return Vec::new();
    };
    state
        .shown_rows(id)
        .into_iter()
        .filter(|(_, item)| query.matches(&tr.t(&item.label.key)))
        .map(|(_, item)| RowHit {
            area: index,
            key: item.key.clone(),
            label: item.label.key.clone(),
        })
        .collect()
}

/// Searches the areas of `order` (the ones the sidebar offers, in its order).
pub fn find(tr: &Translator, state: &State, order: &[usize], text: &str) -> Hits {
    let Some(query) = Query::new(text) else {
        return Hits::default();
    };
    let mut hits = Hits::default();
    for &index in order {
        let rows = rows_of(tr, state, index, &query);
        let named = {
            let area = &AREAS[index];
            query.matches(&tr.t(&area.label_key()))
                || synonyms(tr, area.id).iter().any(|s| query.matches(s))
                || crate::areas::group_of(index)
                    .is_some_and(|g| query.matches(&tr.t(&GROUPS[g].label_key())))
        };
        if named {
            hits.areas.push(index);
        }
        let room = MAX_ROWS.saturating_sub(hits.rows.len());
        hits.rows.extend(rows.into_iter().take(room));
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_is_compared_without_marks_and_in_one_form() {
        // "وَايْ فَايْ" with vowel marks, alef with hamza, ta marbuta
        assert_eq!(
            fold("\u{0648}\u{064E}\u{0627}\u{064A}\u{0652}"),
            "\u{0648}\u{0627}\u{064A}"
        );
        assert_eq!(
            fold("\u{0623}\u{0645}\u{0627}\u{0646}"),
            fold("\u{0627}\u{0645}\u{0627}\u{0646}")
        );
        assert_eq!(
            fold("\u{0634}\u{0628}\u{0643}\u{0629}"),
            "\u{0634}\u{0628}\u{0643}\u{0647}"
        );
        assert_eq!(fold("  Wi-Fi   Network "), "wi-fi network");
    }

    #[test]
    fn a_query_matches_across_spaces() {
        let q = Query::new("\u{0648}\u{0627}\u{064A}\u{0641}\u{0627}\u{064A}").unwrap();
        assert!(q.matches("\u{0648}\u{0627}\u{064A} \u{0641}\u{0627}\u{064A}"));
        let q = Query::new("wifi").unwrap();
        assert!(q.matches("Wi fi"));
        assert!(q.matches("Wi-Fi"));
        assert!(!q.matches("Bluetooth"));
        assert_eq!(Query::new("  \u{064E} "), None);
    }
}
