//! What an entry is called in the kind column, and the order of the entries.

use crate::name::has_ending;
use crate::place::{Entry, Kind};
use crate::state::{Sort, SortBy};

/// The columns of the entries, start to end: i18n key of the header and what it sorts by.
pub const COLUMNS: [(&str, SortBy); 2] = [
    ("office-pick.col.name", SortBy::Name),
    ("office-pick.col.kind", SortBy::Kind),
];

/// The kinds of entries the dialog has a word for, in the order the kind column sorts them.
const KINDS: [(&str, &[&str]); 5] = [
    (
        "office-pick.kind.document",
        &["docx", "docm", "doc", "dotx", "odt", "rtf", "txt"],
    ),
    (
        "office-pick.kind.sheet",
        &["xlsx", "xlsm", "xls", "xltx", "ods", "csv"],
    ),
    (
        "office-pick.kind.slides",
        &["pptx", "pptm", "ppt", "potx", "odp"],
    ),
    (
        "office-pick.kind.picture",
        &["png", "jpg", "jpeg", "gif", "bmp", "webp", "svg"],
    ),
    ("office-pick.kind.pdf", &["pdf"]),
];

/// Place of an entry's kind in the kind column's order.
fn kind_rank(e: &Entry) -> usize {
    match e.kind {
        Kind::Folder => 0,
        Kind::File => KINDS
            .iter()
            .position(|(_, endings)| endings.iter().any(|x| has_ending(&e.name, x)))
            .map_or(KINDS.len() + 1, |i| i + 1),
    }
}

/// i18n key of what an entry is (the kind column).
pub fn kind_key(e: &Entry) -> &'static str {
    match kind_rank(e) {
        0 => "office-pick.kind.folder",
        rank => KINDS
            .get(rank - 1)
            .map_or("office-pick.kind.file", |(key, _)| key),
    }
}

/// Orders `entries` (they come by name from the folder): folders first, then as `sort` says.
pub fn arrange(entries: &mut [Entry], sort: Sort) {
    entries.sort_by(|a, b| {
        let by_name =
            || ultar_i18n::collation::compare(&a.name, &b.name).then_with(|| a.name.cmp(&b.name));
        let inner = match sort.by {
            SortBy::Name => by_name(),
            SortBy::Kind => kind_rank(a).cmp(&kind_rank(b)).then_with(by_name),
        };
        let inner = if sort.ascending {
            inner
        } else {
            inner.reverse()
        };
        a.kind.cmp(&b.kind).then(inner)
    });
}
