//! Labels: every user-visible text is a catalog key; values that are data (resolutions,
//! device names, numbers with units) are isolated so they keep their own direction.

use crate::text::{isolate, plain_name};
use std::borrow::Cow;
use ultar_i18n::{Arg, Translator};

/// An argument of a catalog message.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LabelArg {
    /// Text; it is direction-isolated when inserted.
    Text(String),
    /// A whole number (drives plural selection).
    Int(i64),
    /// A catalog key: its own text stands in the message ("Install Standard").
    Word(String),
}

/// A text shown by a widget.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Label {
    /// A catalog key with optional arguments.
    Key {
        /// The i18n key.
        key: String,
        /// Named arguments of the message.
        args: Vec<(String, LabelArg)>,
    },
    /// A value that is not translated (already stored direction-isolated).
    Data(String),
}

impl Label {
    /// A label from a catalog key.
    pub fn key(key: impl Into<String>) -> Label {
        Label::Key {
            key: key.into(),
            args: Vec::new(),
        }
    }

    /// A label from a catalog key with text arguments.
    pub fn key_with(key: impl Into<String>, args: &[(&str, &str)]) -> Label {
        Label::Key {
            key: key.into(),
            args: args
                .iter()
                .map(|(name, value)| ((*name).to_string(), LabelArg::Text(isolate(value))))
                .collect(),
        }
    }

    /// The same with the names of strangers among them – a file, a drive, a device, a network:
    /// everything in them is seen ([`plain_name`]).
    pub fn key_seen(key: impl Into<String>, names: &[(&str, &str)]) -> Label {
        let seen: Vec<_> = names.iter().map(|(n, v)| (*n, plain_name(v))).collect();
        let args: Vec<(&str, &str)> = seen.iter().map(|(n, v)| (*n, v.as_ref())).collect();
        Label::key_with(key, &args)
    }

    /// A label from a catalog key with one number argument.
    pub fn key_count(key: impl Into<String>, name: &str, count: i64) -> Label {
        Label::Key {
            key: key.into(),
            args: vec![(name.to_string(), LabelArg::Int(count))],
        }
    }

    /// The same label with a whole number as one more argument (it drives the plural form; as
    /// a text argument "1" would read "1 pages").
    pub fn count(mut self, name: &str, count: i64) -> Label {
        if let Label::Key { args, .. } = &mut self {
            args.push((name.to_string(), LabelArg::Int(count)));
        }
        self
    }

    /// The same label with the text of another catalog key as one more argument.
    pub fn word(mut self, name: &str, key: &str) -> Label {
        if let Label::Key { args, .. } = &mut self {
            args.push((name.to_string(), LabelArg::Word(key.to_string())));
        }
        self
    }

    /// A label showing a data value such as `3840 × 2160` or a device name.
    pub fn data(value: &str) -> Label {
        Label::Data(if value.is_empty() {
            String::new()
        } else {
            isolate(value)
        })
    }

    /// The name of a file, a drive, a device, a network: everything in it is seen
    /// ([`plain_name`]).
    pub fn name(name: &str) -> Label {
        Label::data(&plain_name(name))
    }

    /// Values side by side ("App · size · place"): each keeps its own direction, and they follow
    /// one another as the interface runs. As one value the first letter of the first would decide
    /// the order of them all: a Latin name at the front turned an Arabic line around.
    pub fn line(parts: &[String]) -> Label {
        let parts = parts.iter().filter(|p| !p.is_empty());
        Label::Data(parts.map(|p| isolate(p)).collect::<Vec<_>>().join(" · "))
    }

    /// A shortcut named like the keys of the person's keyboard: `Ctrl+S` reads "Strg+S" in
    /// German, as in the manual. `combo` is written as in the code.
    pub fn shortcut(tr: &Translator, combo: &str) -> Label {
        Label::data(&combo.replace("Ctrl", &tr.t("ui.keys.ctrl")))
    }

    /// The catalog key, if the label has one.
    pub fn key_name(&self) -> Option<&str> {
        match self {
            Label::Key { key, .. } => Some(key),
            Label::Data(_) => None,
        }
    }

    /// The text in the translator's language.
    pub fn resolve<'a>(&'a self, tr: &'a Translator) -> Cow<'a, str> {
        match self {
            Label::Data(value) => Cow::Borrowed(value),
            Label::Key { key, args } if args.is_empty() => tr.t(key),
            Label::Key { key, args } => {
                let said = |value: &'a LabelArg| match value {
                    LabelArg::Text(text) => Cow::Borrowed(text.as_str()),
                    LabelArg::Word(key) => tr.t(key),
                    LabelArg::Int(_) => Cow::Borrowed(""),
                };
                let texts: Vec<Cow<'_, str>> = args.iter().map(|(_, v)| said(v)).collect();
                let list = args.iter().zip(&texts).map(|((name, value), text)| {
                    let arg = match value {
                        LabelArg::Int(n) => Arg::Int(*n),
                        LabelArg::Text(_) | LabelArg::Word(_) => Arg::Str(text),
                    };
                    (name.as_str(), arg)
                });
                let list: Vec<(&str, Arg<'_>)> = list.collect();
                Cow::Owned(tr.t_args(key, &list))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_i18n::Lang;

    #[test]
    fn labels_resolve_through_the_catalog() {
        let mut tr = Translator::empty(Lang::Ar);
        tr.add_source(
            Lang::Ar,
            "a = مرحبا\nb = الدقة {value}\nc = {n ->\n    [one] ملف\n   *[other] {n} ملفات\n}\n",
        )
        .unwrap();
        tr.add_source(Lang::En, "a = Hello\n").unwrap();
        assert_eq!(Label::key("a").resolve(&tr), "مرحبا");
        assert_eq!(Label::key("a").key_name(), Some("a"));
        let with = Label::key_with("b", &[("value", "60 Hz")])
            .resolve(&tr)
            .into_owned();
        assert_eq!(with, "الدقة \u{2068}60 Hz\u{2069}");
        let word = Label::key("b").word("value", "a");
        assert_eq!(word.resolve(&tr), "الدقة مرحبا");
        assert_eq!(Label::key_count("c", "n", 5).resolve(&tr), "5 ملفات");
        assert_eq!(
            Label::data("Dell 24").resolve(&tr),
            "\u{2068}Dell 24\u{2069}"
        );
        assert_eq!(Label::data("").resolve(&tr), "");
        let parts = ["Doc", "", "48.0 KB", "هنا"].map(str::to_owned);
        assert_eq!(
            Label::line(&parts).resolve(&tr),
            "\u{2068}Doc\u{2069} · \u{2068}48.0 KB\u{2069} · \u{2068}هنا\u{2069}"
        );
        assert_eq!(Label::data("x").key_name(), None);
        // a name that hides something shows it, alone and within a text
        let strange = "60\u{202E}zH\u{200B}\u{7}";
        let seen = "60\u{FFFD}zH\u{FFFD}\u{FFFD}";
        assert_eq!(Label::name(strange), Label::data(seen));
        for (name, shown) in [(strange, seen), ("هاتف أحمد", "هاتف أحمد")] {
            let within = Label::key_seen("b", &[("value", name)]);
            assert_eq!(within, Label::key_with("b", &[("value", shown)]));
        }
        assert_eq!(Label::key("missing.key").resolve(&tr), "missing.key");
        tr.set_lang(Lang::En);
        assert_eq!(Label::key("a").resolve(&tr), "Hello");
    }

    /// Gerätelauf 25.12.2026: the German menus said "Ctrl+O", the manual and the keys "Strg".
    #[test]
    fn a_shortcut_bears_the_names_of_the_keys() {
        for (lang, catalog, shown) in [
            (Lang::De, include_str!("../../locales/de.ftl"), "Strg+O"),
            (Lang::En, include_str!("../../locales/en.ftl"), "Ctrl+O"),
            (Lang::Ar, include_str!("../../locales/ar.ftl"), "Ctrl+O"),
        ] {
            let mut tr = Translator::empty(lang);
            tr.add_source(lang, catalog).unwrap();
            assert_eq!(Label::shortcut(&tr, "Ctrl+O"), Label::data(shown));
            assert_eq!(Label::shortcut(&tr, "F5"), Label::data("F5"));
        }
    }
}
