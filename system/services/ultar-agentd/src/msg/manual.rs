//! The words of the handbook search (`manual.rs`): planned markers, the signs of a
//! language and words that say nothing about the topic.

/// The start of a paragraph about something planned, per language.
pub const PLANNED: [(&str, &str); 3] = [("de", "> Ziel:"), ("en", "> Planned:"), ("ar", "> هدف:")];

/// Words that show a request is German.
pub const GERMAN_SIGNS: [&str; 30] = [
    "ich",
    "wie",
    "was",
    "warum",
    "wo",
    "mein",
    "meine",
    "meinen",
    "nicht",
    "kein",
    "keine",
    "geht",
    "ist",
    "der",
    "die",
    "das",
    "und",
    "mit",
    "auf",
    "ein",
    "eine",
    "kann",
    "mache",
    "funktioniert",
    "startet",
    "bekomme",
    "lässt",
    "sich",
    "es",
    "mir",
];

/// Words that show a request is English.
pub const ENGLISH_SIGNS: [&str; 26] = [
    "i", "how", "what", "why", "where", "my", "not", "no", "doesn't", "is", "the", "and", "with",
    "on", "a", "can", "do", "does", "work", "works", "won't", "can't", "to", "it", "get", "me",
];

/// Words of a German answer that no English one has.
#[rustfmt::skip]
pub const GERMAN_TELLS: [&str; 32] = [
    "der", "das", "den", "dem", "des", "ein", "eine", "einen", "ist", "sind", "ich", "sie", "ihr",
    "ihre", "haben", "habe", "wurde", "wird", "und", "oder", "nicht", "kein", "keine", "zu", "von",
    "im", "mit", "auf", "für", "jetzt", "noch", "ab",
];

/// Words of an English answer that no German one has.
#[rustfmt::skip]
pub const ENGLISH_TELLS: [&str; 32] = [
    "the", "a", "is", "are", "you", "your", "have", "has", "been", "and", "or", "not", "no", "to",
    "of", "for", "with", "on", "off", "now", "it", "this", "there", "from", "turned", "set",
    "taken", "opened", "deleted", "my", "i", "current",
];

/// Words that name a language or a translation (as `manual::words` makes them): such a request
/// says itself in which language to answer.
#[rustfmt::skip]
pub const LANGUAGES: [&str; 45] = [
    "english", "englisch", "englische", "englischen", "englischer", "german", "deutsch",
    "deutsche", "deutschen", "deutscher", "arabic", "arabisch", "arabische", "arabischen",
    "french", "franzosisch", "spanish", "spanisch", "turkish", "turkisch", "russian", "russisch",
    "chinese", "chinesisch", "japanese", "japanisch", "language", "sprache", "translate",
    "translation", "ubersetz", "ubersetze", "ubersetzen", "ubersetzung", "انجليزيه", "انجليزي",
    "المانيه", "عربيه", "عربي", "فرنسيه", "تركيه", "اسبانيه", "لغه", "ترجم", "ترجمه",
];

/// Words that say nothing about the topic (folded, as `manual::words` makes them).
pub const STOP: &[&str] = &[
    // de
    "ich", "du", "mein", "meine", "meinen", "meinem", "mir", "mich", "wie", "was", "wo", "wann",
    "der", "die", "das", "den", "dem", "des", "ein", "eine", "einen", "einem", "ist", "sind",
    "und", "oder", "mit", "auf", "im", "am", "zu", "zum", "zur", "von", "vom", "fur", "es", "sich",
    "kann", "bitte", "man", "mache", "machen", "tun", "habe", "hat", "dass", "will", "mochte",
    "brauche", "soll", "wird", // en
    "i", "my", "me", "the", "an", "is", "are", "to", "of", "on", "in", "it", "how", "what", "do",
    "does", "can", "this", "that", "for", "and", "or", "please", "you", "take", "get", "make",
    "use", "want", "need", "would", "should", "could", // ar (folded)
    "كيف", "ما", "ماذا", "هل", "في", "من", "علي", "الي", "عن", "مع", "انا", "هذا", "هذه", "او",
    "لي", "عندي", "اريد",
];

/// Arabic prefixes joined to a word with the article (و/ب/ف/ك + ال, ل + ل).
pub const AR_JOINED: [&str; 5] = ["وال", "بال", "فال", "كال", "لل"];
/// The Arabic article.
pub const AR_ARTICLE: &str = "ال";
