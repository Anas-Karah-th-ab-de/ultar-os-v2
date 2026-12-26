//! The texts: every key in Arabic, English and German, the same placeholders, every key
//! the code names in the catalogs and no key left over.

use std::path::Path;
use ultar_i18n::Lang;
use ultar_office_pick::i18n::translator;

/// The catalog source of a language: built in (Arabic, English) or the file of the German pack.
fn source(lang: Lang) -> &'static str {
    ultar_office_pick::i18n::source(lang).unwrap_or(include_str!("../locales/de.ftl"))
}

const LANGS: [Lang; 3] = [Lang::Ar, Lang::En, Lang::De];

/// The entries of a catalog: key and text.
fn entries(lang: Lang) -> Vec<(&'static str, &'static str)> {
    source(lang)
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with(' '))
        .filter_map(|l| l.split_once(" = "))
        .collect()
}

fn keys(lang: Lang) -> Vec<&'static str> {
    entries(lang).into_iter().map(|(k, _)| k).collect()
}

#[test]
fn every_text_is_there_in_arabic_english_and_german() {
    let ar = keys(Lang::Ar);
    assert!(ar.len() > 50);
    assert_eq!(ar, keys(Lang::En));
    assert_eq!(ar, keys(Lang::De));
    assert!(ar.iter().all(|k| k.starts_with("office-pick.")));
    for lang in LANGS {
        let tr = translator(lang);
        for (i, (k, text)) in entries(lang).into_iter().enumerate() {
            assert!(!text.trim().is_empty(), "{k} in {lang:?} is empty");
            assert_eq!(tr.t(k), text, "{k} in {lang:?}");
            // the same placeholders as the Arabic reference
            let reference = entries(Lang::Ar)[i].1;
            for hole in ["{count}", "{name}"] {
                assert_eq!(
                    text.contains(hole),
                    reference.contains(hole),
                    "{hole} of {k}"
                );
            }
            let arabic = text.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c));
            assert_eq!(arabic, lang == Lang::Ar, "{k} in {lang:?}: {text}");
        }
    }
}

/// The menus and dialogs of the office itself (`i18n/de`: key, tab, text) are the system's texts
/// too: they say „du“ and „Verwalter“ like the rest.
#[test]
fn the_german_texts_of_the_office_use_the_words_of_the_system() {
    let mut read = 0;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../i18n/de");
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        let table = std::fs::read_to_string(&path).unwrap();
        for (key, text) in table.lines().filter_map(|line| line.split_once('\t')) {
            let other = ultar_i18n::wording::avoided(text);
            assert_eq!(other, None, "{}: {key}: {text}", path.display());
            read += 1;
        }
    }
    assert!(read > 10_000, "only {read} texts found");
}

#[test]
fn the_code_and_the_catalogs_name_the_same_keys() {
    let catalog = keys(Lang::Ar);
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut used = Vec::new();
    for file in [
        "name.rs",
        "place.rs",
        "kind.rs",
        "update.rs",
        "view/mod.rs",
        "view/places.rs",
        "view/folder.rs",
        "view/bar.rs",
    ] {
        let text = std::fs::read_to_string(src.join(file)).unwrap();
        for piece in text.split('"').filter(|p| p.starts_with("office-pick.")) {
            used.push(piece.to_owned());
        }
    }
    assert!(used.len() > 50);
    for k in &used {
        assert!(catalog.contains(&k.as_str()), "{k} is not in the catalogs");
    }
    for k in &catalog {
        assert!(
            used.iter().any(|u| u == k),
            "{k} is in the catalogs but not used"
        );
    }
}
