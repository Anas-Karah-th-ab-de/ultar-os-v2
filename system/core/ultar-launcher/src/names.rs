//! What the launcher's questions call an app: its name first, its id behind it.
//!
//! The `name` of a manifest is a text key of the app's own catalogue (`docs/archiv/APP-RULES.md` §3), which
//! nobody but the app reads. Its words stand in the same signed manifest, as
//! `[form] names = { ar = "…", en = "…" }`; the package tools write them from that catalogue
//! (`tools/release/app-names.py`). An app from another system names itself in plain text.
//!
//! A name is the publisher's word and proves nothing: two apps may have the same. So the id stands
//! behind it in every question, and a name cannot be mistaken for the rest of the question –
//! brackets, quotation marks and invisible characters are taken out of it.

use std::collections::BTreeMap;

/// Longest name shown, in characters.
const MAX_NAME: usize = 48;
/// Most languages read from a manifest.
const MAX_LANGUAGES: usize = 64;

/// An app or language pack as a question names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    /// Its name, from its signed manifest.
    pub name: String,
    /// Its id, or the tag of the language.
    pub id: String,
}

/// The names a manifest gives its app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// By language tag.
    by_language: BTreeMap<String, String>,
    /// For every language: the manifest's `name` where it is no text key.
    plain: Option<String>,
}

/// Characters with which a name could pretend to be more than a name.
fn misleads(c: char) -> bool {
    let quotes = "\"“”„‟«»‹›「」『』";
    let brackets = "()[]{}<>（）［］｛｝＜＞〈〉《》【】";
    let invisible = matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{feff}'
        | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
        | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}');
    invisible || c.is_control() || quotes.contains(c) || brackets.contains(c)
}

/// `text` as a name; `None`: nothing of a name is left.
fn clean(text: &str) -> Option<String> {
    let kept: String = text.chars().filter(|c| !misleads(*c)).collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(MAX_NAME).collect();
    let name = name.trim_end().to_owned();
    name.chars().any(char::is_alphanumeric).then_some(name)
}

/// Whether a manifest's `name` is a text key (`app.camera.name`).
fn is_key(name: &str) -> bool {
    let word = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-".contains(&c);
    let part = |p: &str| !p.is_empty() && p.bytes().all(word);
    name.contains('.') && name.split('.').all(part)
}

impl Names {
    /// The names in the manifest `table`; what is no name there is left out.
    pub fn of(table: &toml::Table) -> Self {
        let names = table.get("form").and_then(|form| form.get("names"));
        let names = names.and_then(toml::Value::as_table).into_iter().flatten();
        let by_language = names
            .take(MAX_LANGUAGES)
            .filter(|(tag, _)| ultar_i18n::langinfo::valid_tag(tag))
            .filter_map(|(tag, name)| Some((tag.clone(), clean(name.as_str()?)?)))
            .collect();
        let name = table.get("name").and_then(toml::Value::as_str);
        let plain = name.filter(|n| !is_key(n)).and_then(clean);
        Self { by_language, plain }
    }

    /// The one name of something that has the same in every language.
    pub fn plain(name: &str) -> Self {
        Self {
            plain: clean(name),
            ..Self::default()
        }
    }

    /// The plain name, if there is one.
    pub fn in_every_language(self) -> Option<String> {
        self.plain
    }

    /// The app `id` for a person who reads `lang`: the name in this language, in English, in
    /// Arabic, the plain one, one in any language, and for a manifest without any the last part
    /// of the id, as the app grid shows it.
    pub fn named(&self, lang: &str, id: &str) -> Named {
        let main = lang.split('-').next().unwrap_or(lang);
        let known = [lang, main, "en", "ar"];
        let known = known.iter().find_map(|l| self.by_language.get(*l));
        let any = || self.by_language.values().next();
        let name = known.or(self.plain.as_ref()).or_else(any).cloned();
        Named {
            name: name.unwrap_or_else(|| last_part(id)),
            id: id.to_owned(),
        }
    }
}

/// `km-code-craft.appbuilder` → `Appbuilder`.
fn last_part(id: &str) -> String {
    let last = id.rsplit('.').next().unwrap_or(id);
    let mut chars = last.chars();
    let first = chars.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(manifest: &str) -> Names {
        Names::of(&manifest.parse().unwrap())
    }

    #[test]
    fn a_name_comes_in_the_persons_language_with_the_id_beside_it() {
        let names = names(
            "name = \"app.appbuilder.name\"\n[form]\nnames = { ar = \"منشئ التطبيقات\", \
             en = \"App Builder\", de = \"App-Builder\", \"pt-BR\" = \"Construtor\" }\n",
        );
        let id = "km-code-craft.appbuilder";
        for (lang, name) in [
            ("ar", "منشئ التطبيقات"),
            ("en", "App Builder"),
            ("de", "App-Builder"),
            ("de-AT", "App-Builder"),
            ("pt-BR", "Construtor"),
            ("fa", "App Builder"),
        ] {
            let named = names.named(lang, id);
            assert_eq!((named.name.as_str(), named.id.as_str()), (name, id));
        }
    }

    #[test]
    fn a_manifest_without_names_still_gives_one() {
        // a text key is no name
        let key = names("name = \"app.appbuilder.name\"\n");
        let id = "km-code-craft.appbuilder";
        assert_eq!(key.named("de", id).name, "Appbuilder");
        // an app from another system has a plain one
        let plain = names("name = \"Notepad++ v8.7\"\n");
        assert_eq!(plain.named("ar", "foreign.exe-npp").name, "Notepad++ v8.7");
        assert_eq!(plain, Names::plain("Notepad++ v8.7"));
        // only in a language the person does not read
        let one = names("[form]\nnames = { fr = \"Bloc-notes\" }\n");
        assert_eq!(one.named("de", "acme.notes").name, "Bloc-notes");
    }

    #[test]
    fn a_name_cannot_pretend_to_be_another_app() {
        let of = |name: &str| Names::plain(name).named("en", "evil.app").name;
        assert_eq!(of("Settings” (settings)"), "Settings settings");
        assert_eq!(of("Files\u{202e}\u{2066}\u{200b}\n"), "Files");
        assert_eq!(of("  Two\t \u{a0} words "), "Two words");
        assert_eq!(of("()\u{feff} … !"), "App", "nothing of a name is left");
        assert_eq!(of(&"n".repeat(500)).chars().count(), MAX_NAME);
        // the joiners of Arabic script stay
        assert_eq!(of("برنامه\u{200c}ها"), "برنامه\u{200c}ها");
        let odd = "name = 4\n[form]\nnames = { en = 7, \"../x\" = \"No\", ar = \"«»\" }\n";
        assert_eq!(names(odd), Names::default());
    }
}
