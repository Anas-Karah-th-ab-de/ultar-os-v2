//! The handbook of the system: what the helper knows about using this system and about its
//! problems. One Markdown file per language (`rootfs/usr/share/ultar/handbuch/{de,en,ar}.md`,
//! copied into the image for people and built into this program for the helper), made of
//! sections with a stable id:
//!
//! ```text
//! ## fix-sound · Kein Ton
//! <!-- such: ton, lautsprecher, stumm, hören -->
//!
//! First paragraph: the short answer (the smallest help says only this).
//!
//! More paragraphs, steps …
//!
//! > Ziel: what is planned and not built yet.
//! ```
//!
//! The helper searches the sections by the words of a question (titles and the hidden search
//! words count more than the text), answers from the best one and names it. A paragraph that
//! starts with the planned marker of its language (`> Ziel:`, `> Planned:`, `> هدف:`) is said
//! to be planned, never as something the system does. The handbook is the system's own text
//! (signed with the image), so reading it does not taint a request.

use crate::msg::manual as msg;

/// The three handbooks: language and Markdown text.
pub const SOURCES: [(&str, &str); 3] = [
    (
        "de",
        include_str!("../../../../rootfs/usr/share/ultar/handbuch/de.md"),
    ),
    (
        "en",
        include_str!("../../../../rootfs/usr/share/ultar/handbuch/en.md"),
    ),
    (
        "ar",
        include_str!("../../../../rootfs/usr/share/ultar/handbuch/ar.md"),
    ),
];

/// Most characters of a section's text given to a model.
pub const MODEL_CHARS: usize = 1600;
/// Most characters of a section's short answer (its first paragraph).
pub const SHORT_CHARS: usize = 420;

/// One section of a handbook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// Language of the handbook it is in.
    pub lang: &'static str,
    /// Stable id, the same in every language (`fix-sound`).
    pub id: &'static str,
    /// Title in its language.
    pub title: &'static str,
    /// The hidden search words (comma separated in the file).
    pub words: &'static str,
    /// The text below the heading, without the search words.
    pub body: &'static str,
}

impl Section {
    /// The first paragraph: the short answer.
    pub fn short(&self) -> &'static str {
        self.body
            .split("\n\n")
            .map(str::trim)
            .find(|p| !p.is_empty())
            .unwrap_or("")
    }

    /// Whether a paragraph of the section is about something planned.
    pub fn has_planned(&self) -> bool {
        self.planned_count() > 0
    }

    /// Whether `paragraph` is about something planned.
    fn is_planned(&self, paragraph: &str) -> bool {
        paragraph
            .trim_start()
            .starts_with(planned_marker(self.lang))
    }

    /// How many paragraphs of the section are about something planned.
    pub fn planned_count(&self) -> usize {
        self.body.lines().filter(|l| self.is_planned(l)).count()
    }
}

/// The planned marker of `lang`.
pub fn planned_marker(lang: &str) -> &'static str {
    msg::PLANNED
        .iter()
        .find(|(l, _)| *l == lang)
        .map_or("> Planned:", |(_, m)| m)
}

/// The sections of one handbook, in order. Text before the first section (title, date) is
/// not a section.
pub fn parse(lang: &'static str, text: &'static str) -> Vec<Section> {
    let mut out = Vec::new();
    // every section starts at a line "## "
    let mut starts: Vec<usize> = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with("## ") {
            starts.push(at);
        }
        at += line.len();
    }
    starts.push(text.len());
    for pair in starts.windows(2) {
        let part = &text[pair[0]..pair[1]];
        let (head, after) = part.split_once('\n').unwrap_or((part, ""));
        let head = head.trim_start_matches("## ").trim();
        let Some((id, title)) = head.split_once(" · ") else {
            continue;
        };
        let after = after.trim_start_matches('\n');
        let (words, body) = match after.strip_prefix("<!-- such:") {
            Some(tail) => match tail.split_once("-->") {
                Some((words, body)) => (words.trim(), body.trim()),
                None => ("", after.trim()),
            },
            None => ("", after.trim()),
        };
        out.push(Section {
            lang,
            id: id.trim(),
            title: title.trim(),
            words,
            body,
        });
    }
    out
}

/// The sections of the handbook in `lang` (the English one for an unknown language).
pub fn sections(lang: &str) -> Vec<Section> {
    let (lang, text) = SOURCES
        .iter()
        .find(|(l, _)| *l == lang)
        .copied()
        .unwrap_or(SOURCES[1]);
    parse(lang, text)
}

/// The section `id` in `lang`.
pub fn section(id: &str, lang: &str) -> Option<Section> {
    sections(lang).into_iter().find(|s| s.id == id)
}

/// The language a request is written in: Arabic letters → `ar`; more German than English
/// signs → `de`; otherwise `en`.
pub fn language_of(text: &str) -> &'static str {
    language_signs(text).unwrap_or("en")
}

/// The name of the language to answer `text` in, for a model; `None` when its signs do not
/// decide, or it names a language itself („Schreib Sami auf Englisch“).
pub(crate) fn language_name(text: &str) -> Option<&'static str> {
    let named = |w: &String| msg::LANGUAGES.contains(&w.as_str());
    if words(text).iter().any(named) {
        return None;
    }
    Some(match language_signs(text)? {
        "ar" => "Arabic",
        "de" => "German",
        _ => "English",
    })
}

/// The language the signs of `text` show, `None` when they do not decide between German and
/// English (as in „Passwort vergessen“ or "Bluetooth"). A name in Latin letters leaves an Arabic
/// text one, an Arabic word a German question („Was heißt مرحبا?“).
fn language_signs(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    let words = lower.split(|c: char| !c.is_alphanumeric() && c != '\'');
    let words: Vec<&str> = words.filter(|w| !w.is_empty()).collect();
    let is_arabic = |w: &&&str| w.contains(|c: char| ('\u{0600}'..='\u{06FF}').contains(&c));
    let arabic = words.iter().filter(is_arabic).count();
    let (german, english) = german_or_english(words.iter().copied());
    if arabic > 0 && (german + english == 0 || 2 * arabic >= words.len()) {
        return Some("ar");
    }
    if lower.contains(['ä', 'ö', 'ü', 'ß']) {
        return Some("de");
    }
    match german.cmp(&english) {
        std::cmp::Ordering::Greater => Some("de"),
        std::cmp::Ordering::Less => Some("en"),
        std::cmp::Ordering::Equal => None,
    }
}

/// How many of `words` (in small letters) only German has, and how many only English.
pub(crate) fn german_or_english<'a>(words: impl Iterator<Item = &'a str>) -> (usize, usize) {
    let is_umlaut = |c| matches!(c, 'ä' | 'ö' | 'ü' | 'ß');
    words.fold((0, 0), |(german, english), w| {
        let de = msg::GERMAN_SIGNS.contains(&w) || msg::GERMAN_TELLS.contains(&w);
        let en = msg::ENGLISH_SIGNS.contains(&w) || msg::ENGLISH_TELLS.contains(&w);
        let de = de || w.contains(is_umlaut);
        (german + usize::from(de), english + usize::from(en))
    })
}

/// `text` folded for search: lower case, umlauts and Arabic letter forms unified, Arabic
/// marks dropped.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => out.push('a'),
            'ö' => out.push('o'),
            'ü' => out.push('u'),
            'ß' => out.push_str("ss"),
            'أ' | 'إ' | 'آ' | 'ٱ' => out.push('ا'),
            'ة' => out.push('ه'),
            'ى' | 'ئ' => out.push('ي'),
            'ؤ' => out.push('و'),
            // tashkeel, superscript alef, tatweel
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' => {}
            c => out.push(c),
        }
    }
    out
}

/// The search words of `text`: folded, split, Arabic article and joined prefixes taken off,
/// words without meaning left out.
pub fn words(text: &str) -> Vec<String> {
    let folded = fold(text);
    let mut out: Vec<String> = folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let n = w.chars().count();
            for prefix in msg::AR_JOINED {
                if n > prefix.chars().count() + 2 {
                    if let Some(rest) = w.strip_prefix(prefix) {
                        return rest.to_owned();
                    }
                }
            }
            if n > 4 {
                if let Some(rest) = w.strip_prefix(msg::AR_ARTICLE) {
                    return rest.to_owned();
                }
            }
            w.to_owned()
        })
        .filter(|w| !msg::STOP.contains(&w.as_str()))
        .filter(|w| w.chars().count() >= 2)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Whether two search words count as the same: equal, or one a short ending away from the
/// other (Datei – Dateien, Drucker – drucken, verbindet – Verbindung), never two different
/// words that only start alike (Bilder – Bildschirm).
pub fn same_word(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (la, lb) = (a.chars().count(), b.chars().count());
    let shorter = la.min(lb);
    if shorter < 4 || la.abs_diff(lb) > 4 {
        return false;
    }
    let common = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    if shorter <= 5 {
        // a short word only grows by an ending
        common == shorter && la.abs_diff(lb) <= 3
    } else {
        common >= shorter - 2
    }
}

/// One section found for a question, with how well it fits.
#[derive(Clone, Debug)]
pub struct Hit {
    /// The section.
    pub section: Section,
    /// How well it fits (higher is better).
    pub score: f32,
    /// A word of the question is in its title or search words, not only in its text.
    pub strong: bool,
}

struct Indexed {
    section: Section,
    title: Vec<String>,
    keys: Vec<String>,
    body: Vec<String>,
}

fn has(list: &[String], word: &str) -> bool {
    list.iter().any(|w| same_word(w, word))
}

/// How well `word` is in `list`: 1 the same word, 2/3 a form of it, 0 not at all.
fn fit(list: &[String], word: &str) -> f32 {
    if list.iter().any(|w| w == word) {
        1.0
    } else if has(list, word) {
        2.0 / 3.0
    } else {
        0.0
    }
}

/// The sections that fit `question` in the handbook of `lang`, best first (at most `max`).
pub fn search_in(question: &str, lang: &str, max: usize) -> Vec<Hit> {
    let asked = words(question);
    if asked.is_empty() {
        return Vec::new();
    }
    let index: Vec<Indexed> = sections(lang)
        .into_iter()
        .map(|s| Indexed {
            title: words(s.title),
            keys: words(s.words),
            body: words(s.body),
            section: s,
        })
        .collect();
    let n = index.len() as f32;
    let mut hits: Vec<Hit> = Vec::new();
    // how rare a word is among the sections: rare words decide
    let weight: Vec<f32> = asked
        .iter()
        .map(|w| {
            let df = index
                .iter()
                .filter(|i| has(&i.title, w) || has(&i.keys, w) || has(&i.body, w))
                .count() as f32;
            (1.0 + n / (1.0 + df)).ln()
        })
        .collect();
    for item in index {
        let mut score = 0.0;
        let mut strong = false;
        for (w, rare) in asked.iter().zip(&weight) {
            // title and search words count three times the text; the same word more than a form
            let named = fit(&item.title, w).max(fit(&item.keys, w));
            let found = if named > 0.0 {
                strong = true;
                3.0 * named
            } else {
                fit(&item.body, w)
            };
            score += found * rare;
        }
        if score > 0.0 {
            hits.push(Hit {
                section: item.section,
                score,
                strong,
            });
        }
    }
    hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    hits.truncate(max);
    hits
}

/// The sections that fit `question`, in its language; when its signs do not decide between
/// German and English, the handbook with the better strong hit; when that handbook has
/// nothing, the others are searched too.
pub fn search(question: &str, max: usize) -> Vec<Hit> {
    let best = |hits: &[Hit]| {
        hits.iter()
            .filter(|h| h.strong)
            .map(|h| h.score)
            .fold(0.0_f32, f32::max)
    };
    let (lang, hits) = match language_signs(question) {
        Some(lang) => (lang, search_in(question, lang, max)),
        None => {
            let de = search_in(question, "de", max);
            let en = search_in(question, "en", max);
            if best(&de) > best(&en) {
                ("de", de)
            } else {
                ("en", en)
            }
        }
    };
    if best(&hits) > 0.0 {
        return hits;
    }
    SOURCES
        .iter()
        .map(|(l, _)| *l)
        .filter(|l| *l != lang)
        .map(|l| search_in(question, l, max))
        .find(|h| best(h) > 0.0)
        .unwrap_or(hits)
}

/// `text` cut after at most `max` characters, at the end of a paragraph where there is one.
fn bounded(text: &str, max: usize) -> (String, bool) {
    if text.chars().count() <= max {
        return (text.to_owned(), false);
    }
    let cut: String = text.chars().take(max).collect();
    let end = cut.rfind("\n\n").unwrap_or(cut.len());
    (cut[..end].trim_end().to_owned(), true)
}

/// What a model is told for `topic` (the person's question, or a section id): the best
/// section in the question's language, whole or cut at a paragraph, with its title to quote
/// and the other sections that fit. `None` when nothing in the handbook fits.
pub fn for_model(topic: &str) -> Option<String> {
    let topic = topic.trim();
    // a section id is answered in English: the model says it in the person's language
    let (best, others) = match section(topic, "en") {
        Some(section) => (section, Vec::new()),
        None => {
            let hits = search(topic, 3);
            let first = hits.first().filter(|h| h.strong)?.section.clone();
            let others: Vec<Section> = hits
                .into_iter()
                .skip(1)
                .filter(|h| h.strong)
                .map(|h| h.section)
                .collect();
            (first, others)
        }
    };
    let (body, cut) = bounded(best.body, MODEL_CHARS);
    let mut text = format!(
        "The system's handbook, section \"{}\" [{}] ({}):\n{}\n",
        best.title, best.id, best.lang, body
    );
    if cut {
        text.push_str("(the section goes on in the handbook)\n");
        // what is planned stands at its end, and a model that does not know it promises it
        let planned = best.body.split("\n\n").filter(|p| best.is_planned(p));
        for paragraph in planned.filter(|p| !body.contains(p.trim_end())) {
            text.push_str(paragraph.trim_end());
            text.push('\n');
        }
    }
    if best.has_planned() {
        text.push_str(&format!(
            "Paragraphs starting with \"{}\" are planned, not built yet: say so.\n",
            planned_marker(best.lang).trim_start_matches("> ")
        ));
    }
    if !others.is_empty() {
        let list: Vec<String> = others
            .iter()
            .map(|s| format!("\"{}\" [{}]", s.title, s.id))
            .collect();
        text.push_str(&format!("Other sections that fit: {}\n", list.join(", ")));
    }
    text.push_str("Answer from this section, name it, and do not add steps it does not have.");
    Some(text)
}

/// The short answer for a request without a model: the title and first paragraph of the
/// best section, only when a word of the request is in its title or search words.
pub fn short_answer(request: &str) -> Option<(String, String)> {
    let hit = search(request, 1).into_iter().next().filter(|h| h.strong)?;
    let (short, _) = bounded(hit.section.short(), SHORT_CHARS);
    Some((hit.section.title.to_owned(), short))
}

/// The ids and titles of every section in `lang`: the table of contents.
pub fn contents(lang: &str) -> Vec<(&'static str, &'static str)> {
    sections(lang)
        .into_iter()
        .map(|s| (s.id, s.title))
        .collect()
}
