//! The Store's catalogs (APP-RULES §2: every text over `tr`, Arabic first).
//!
//! Keys are in the `store.*` namespace (plus `app.store.*` for the manifest
//! name and description). The `ultar-ui` toolkit adds its own `ui.*` keys on
//! top when a `Ui` is built with one of these translators.

use ultar_i18n::{Lang, ParseError, Part, Translator};

/// The Store's catalogs for the translator: Arabic and English built in, every other language
/// from the part `ultar-store` of its language pack.
pub const PART: Part = ultar_i18n::part!();

/// Arabic: the reference text.
pub const AR: &str = include_str!("../locales/ar.ftl");
/// English.
pub const EN: &str = include_str!("../locales/en.ftl");
/// German.
pub const DE: &str = include_str!("../locales/de.ftl");

/// The sources with their language (compared by the tests; German comes from its pack).
pub const SOURCES: [(Lang, &str); 3] = [(Lang::Ar, AR), (Lang::En, EN), (Lang::De, DE)];

/// A translator carrying only the Store's texts.
pub fn translator(lang: Lang) -> Result<Translator, ParseError> {
    let mut translator = Translator::empty(lang);
    translator.add_part(&PART)?;
    Ok(translator)
}

/// A translator that also carries the base catalog (`system.*`, `unit.*`) of
/// `ultar-i18n` itself.
pub fn full_translator(lang: Lang) -> Result<Translator, ParseError> {
    let mut translator = Translator::new(lang);
    translator.add_part(&PART)?;
    Ok(translator)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::check;

    /// Every message with its whole text: that of a message with forms for one and for many goes
    /// on in the lines below its key.
    fn messages(text: &str) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let goes_on = line.starts_with([' ', '}']);
            if let Some((_, value)) = out.last_mut().filter(|_| goes_on) {
                *value = format!("{value}\n{line}");
            } else if let Some((key, value)) = line.split_once('=') {
                out.push((key.trim().to_string(), value.trim().to_string()));
            }
        }
        out
    }

    /// Every English key exists in Arabic with the same placeholders (and back).
    fn keys(text: &str) -> Vec<String> {
        messages(text).into_iter().map(|(key, _)| key).collect()
    }

    /// The names in braces; how many forms name the number is a matter of the language.
    fn placeholders(text: &str, key: &str) -> Vec<String> {
        let value = messages(text).into_iter().find(|(k, _)| k == key);
        let value = value.map(|(_, v)| v).unwrap_or_default();
        let name = |after: &str| {
            let after = after.trim_start_matches([' ', '$']);
            let end = after.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
            after[..end.unwrap_or(after.len())].to_string()
        };
        let mut out: Vec<String> = value.split('{').skip(1).map(name).collect();
        out.sort();
        if value.contains("->") {
            out.dedup();
        }
        out
    }

    #[test]
    fn catalogs_have_the_same_keys() {
        let ar = keys(AR);
        let en = keys(EN);
        let de = keys(DE);
        for k in &en {
            assert!(ar.contains(k), "{k} has no Arabic text");
            assert!(de.contains(k), "{k} has no German text");
        }
        for k in &ar {
            assert!(en.contains(k), "{k} has no English text");
            assert!(de.contains(k), "{k} has no German text");
        }
    }

    #[test]
    fn placeholders_agree_between_languages() {
        for key in keys(EN) {
            let named = placeholders(EN, &key);
            for other in [AR, DE] {
                assert_eq!(
                    named,
                    placeholders(other, &key),
                    "placeholders differ for {key}"
                );
            }
        }
        // (the check itself sees a name that is not there, also below the key)
        let forms = "a = {count ->\n    [one] {name}\n   *[other] {count} {name}\n}\nb = {x}\n";
        assert_eq!(placeholders(forms, "a"), ["count", "name"]);
        assert_eq!(placeholders(forms, "b"), ["x"]);
        assert_eq!(keys(forms), ["a", "b"]);
    }

    #[test]
    fn arabic_texts_are_arabic() {
        // Mirrors tools/design-conformance/static_checks.py: an Arabic value
        // may carry Latin brand words, but a value with NO Arabic at all that
        // also spells out a non-allowlisted Latin word is a finding.
        let latin_ok: std::collections::BTreeSet<&str> = [
            "Ultar", "Store", "Firefox", "Linux", "Windows", "Android", "PDF", "USB", "VPN",
            "Mesh", "KM", "Code", "Craft",
        ]
        .into_iter()
        .collect();
        let tr = translator(Lang::Ar).expect("arabic parses");
        for (key, value) in messages(AR) {
            if value.is_empty() {
                continue;
            }
            let body = value.replace("{server}", "").replace("{ext}", "");
            let has_arabic = body.chars().any(|c| ('؀'..='ۿ').contains(&c));
            let latin_words: Vec<String> = body
                .split(|c: char| !c.is_alphabetic())
                .filter(|w| w.chars().count() >= 4)
                .map(|w| (*w).to_string())
                .filter(|w| !w.chars().all(|c| c.is_uppercase()))
                .filter(|w| !latin_ok.contains(w.as_str()))
                .collect();
            assert!(
                has_arabic || latin_words.is_empty(),
                "{key} is not Arabic: {value}"
            );
            assert!(tr.t(&key) != key, "{key} does not resolve");
        }
    }

    #[test]
    fn translator_round_trip() {
        for (lang, source) in SOURCES {
            let mut tr = Translator::empty(lang);
            assert!(
                tr.add_source(lang, source).is_ok(),
                "{lang:?} does not parse"
            );
        }
        let tr = full_translator(Lang::Ar).expect("full translator");
        assert_eq!(tr.t("store.search.placeholder"), "ابحث عن تطبيق أو نوع ملف");
        let ar = ultar_i18n::Catalog::parse(AR).expect("ar catalog");
        let en = ultar_i18n::Catalog::parse(EN).expect("en catalog");
        assert!(check::missing_keys(&en, &ar).is_empty());
    }
}
