//! The handbook: one Markdown file per language, made of sections with a stable id that is the
//! same in every language (format: `system/services/ultar-agentd/src/manual.rs`):
//!
//! ```text
//! ## fix-sound · No sound
//! <!-- such: sound, speaker, mute -->
//!
//! Paragraphs, lists …
//!
//! > Planned: what is planned and not built yet.
//! ```

/// The three handbooks: language and Markdown text (the files of the image, built in).
pub const SOURCES: [(&str, &str); 3] = [
    (
        "ar",
        include_str!("../../../rootfs/usr/share/ultar/handbuch/ar.md"),
    ),
    (
        "en",
        include_str!("../../../rootfs/usr/share/ultar/handbuch/en.md"),
    ),
    (
        "de",
        include_str!("../../../rootfs/usr/share/ultar/handbuch/de.md"),
    ),
];

/// The planned marker of each language.
pub const PLANNED: [(&str, &str); 3] = [
    ("de", "> Ziel:"),
    ("en", "> Planned:"),
    ("ar", "> \u{647}\u{62f}\u{641}:"),
];

/// The groups of the list, in order (catalog keys `manual.group.<id>`).
pub const GROUPS: [&str; 5] = ["start", "apps", "system", "helper", "fix"];

/// One section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// Stable id (`fix-sound`).
    pub id: &'static str,
    /// Title in its language.
    pub title: &'static str,
    /// The hidden search words.
    pub words: &'static str,
    /// The text below the heading.
    pub body: &'static str,
}

/// A block of a section's text as the reader shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// A paragraph (lines joined).
    Text(String),
    /// A heading inside the section (`### …`).
    Heading(String),
    /// A paragraph about something planned and not built yet (the marker taken off).
    Planned(String),
}

impl Section {
    /// The group the section belongs to (index into [`GROUPS`]).
    pub fn group(&self) -> usize {
        let id = self.id;
        if id.starts_with("fix-") {
            4
        } else if id.starts_with("app-") {
            1
        } else if ["helper", "mesh", "workshop"]
            .iter()
            .any(|p| id == *p || id.starts_with(&format!("{p}-")))
        {
            3
        } else if [
            "about",
            "help",
            "install",
            "first-start",
            "power",
            "people",
            "desktop",
            "shortcuts",
            "windows",
            "quick-settings",
            "search",
            "clipboard",
            "mobile",
            "accessibility",
        ]
        .contains(&id)
        {
            0
        } else {
            2
        }
    }

    /// The text as blocks: paragraphs, headings, planned paragraphs; Markdown marks of emphasis
    /// and code taken off (the reader shows plain text).
    pub fn blocks(&self, lang: &str) -> Vec<Block> {
        let marker = planned_marker(lang);
        let mut out = Vec::new();
        for para in self
            .body
            .split("\n\n")
            .map(str::trim)
            .filter(|p| !p.is_empty())
        {
            if let Some(rest) = para.strip_prefix(marker) {
                let text: Vec<&str> = rest
                    .lines()
                    .map(|l| l.trim_start_matches('>').trim())
                    .collect();
                out.push(Block::Planned(plain(&text.join(" "))));
            } else if let Some(h) = para.strip_prefix("### ") {
                out.push(Block::Heading(plain(h)));
            } else {
                // a list keeps its lines; a paragraph's lines are one text
                let list = para.lines().all(|l| {
                    let l = l.trim_start();
                    l.starts_with("- ")
                        || l.split_once(". ")
                            .is_some_and(|(n, _)| n.parse::<u32>().is_ok())
                });
                let sep = if list { "\n" } else { " " };
                let lines: Vec<&str> = para.lines().map(str::trim).collect();
                out.push(Block::Text(plain(&lines.join(sep))));
            }
        }
        out
    }
}

/// `text` without the Markdown marks the reader does not show (`**`, `` ` ``).
pub fn plain(text: &str) -> String {
    text.replace("**", "").replace('`', "")
}

/// The planned marker of `lang`.
pub fn planned_marker(lang: &str) -> &'static str {
    PLANNED
        .iter()
        .find(|(l, _)| *l == lang)
        .map_or("> Planned:", |(_, m)| m)
}

/// The sections of one handbook text, in order.
pub fn parse(text: &'static str) -> Vec<Section> {
    let mut starts: Vec<usize> = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with("## ") {
            starts.push(at);
        }
        at += line.len();
    }
    starts.push(text.len());
    let mut out = Vec::new();
    for pair in starts.windows(2) {
        let part = &text[pair[0]..pair[1]];
        let (head, after) = part.split_once('\n').unwrap_or((part, ""));
        let Some((id, title)) = head.trim_start_matches("## ").trim().split_once(" · ") else {
            continue;
        };
        let after = after.trim_start_matches('\n');
        let (words, body) = match after
            .strip_prefix("<!-- such:")
            .and_then(|t| t.split_once("-->"))
        {
            Some((words, body)) => (words.trim(), body.trim()),
            None => ("", after.trim()),
        };
        out.push(Section {
            id: id.trim(),
            title: title.trim(),
            words,
            body,
        });
    }
    out
}

/// The handbook in `lang` (`ar`, `en`, `de`; any other: English).
pub fn sections(lang: &str) -> Vec<Section> {
    let text = SOURCES
        .iter()
        .find(|(l, _)| *l == lang)
        .map_or(SOURCES[1].1, |(_, t)| t);
    parse(text)
}

/// `text` folded for the search: lower case, Arabic without its marks and with the letters
/// that are written alike made one (أ إ آ → ا, ة → ه, ى → ي) – as the helper searches.
pub fn fold(text: &str) -> String {
    text.chars()
        .filter(|c| !('\u{064B}'..='\u{0652}').contains(c) && *c != '\u{0640}')
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            c => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// The indices of the sections that match every word of `query` in their title, search words
/// or text; titles and search words first. An empty query matches every section.
pub fn search(sections: &[Section], query: &str) -> Vec<usize> {
    let words: Vec<String> = fold(query).split_whitespace().map(str::to_owned).collect();
    if words.is_empty() {
        return (0..sections.len()).collect();
    }
    let mut hits: Vec<(u8, usize)> = Vec::new();
    for (i, s) in sections.iter().enumerate() {
        let head = fold(&format!("{} {} {}", s.title, s.words, s.id));
        let body = fold(s.body);
        if !words.iter().all(|w| head.contains(w) || body.contains(w)) {
            continue;
        }
        let rank = u8::from(!words.iter().all(|w| head.contains(w)));
        hits.push((rank, i));
    }
    hits.sort();
    hits.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_handbook_has_the_same_sections_in_the_same_order() {
        let ids = |lang| sections(lang).iter().map(|s| s.id).collect::<Vec<_>>();
        let en = ids("en");
        assert!(en.len() > 40);
        assert_eq!(ids("ar"), en);
        assert_eq!(ids("de"), en);
        for s in sections("en") {
            assert!(s.group() < GROUPS.len());
        }
        assert!(
            sections("en").iter().any(|s| s.group() == 4),
            "the problems"
        );
    }

    #[test]
    fn the_german_handbook_uses_the_words_of_the_system() {
        let (_, text) = SOURCES.iter().find(|(lang, _)| *lang == "de").unwrap();
        // the hidden search words are those people type
        let shown = text.lines().filter(|line| !line.starts_with("<!--"));
        let other: Vec<_> = shown.filter_map(ultar_i18n::wording::avoided).collect();
        assert!(other.is_empty(), "{other:?}");
    }

    #[test]
    fn planned_paragraphs_are_blocks_of_their_own() {
        for (lang, _) in SOURCES {
            let help = sections(lang)
                .into_iter()
                .find(|s| s.id == "app-tasks")
                .unwrap();
            let blocks = help.blocks(lang);
            assert!(
                blocks.iter().any(|b| matches!(b, Block::Planned(_))),
                "{lang}"
            );
            assert!(blocks
                .iter()
                .all(|b| !matches!(b, Block::Text(t) if t.starts_with('>'))));
        }
    }

    #[test]
    fn the_search_finds_titles_words_and_text_and_tolerates_arabic_spelling() {
        let en = sections("en");
        let hits = search(&en, "no sound");
        assert_eq!(en[hits[0]].id, "fix-sound");
        assert!(search(&en, "").len() == en.len());
        assert!(search(&en, "qqqqzzzz").is_empty());
        let ar = sections("ar");
        // written with and without hamza, with and without ta marbuta
        let a = search(&ar, "اعادة التشغيل");
        let b = search(&ar, "إعادة التشغيل");
        assert_eq!(a, b);
        assert!(!a.is_empty());
    }
}
