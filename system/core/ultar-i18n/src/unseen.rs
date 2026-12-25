//! Characters nobody sees: marks of direction, characters without width, control characters.
//!
//! A translated text may need them. In a name – of a file, a drive, a device, a network – they
//! make it read as another one: `Bild\u{202E}gpj.exe` looks like `Bildexe.jpg`, and a printer
//! `Kasse\u{200B}` like the `Kasse` beside it. Whoever gave the name does not decide how it is
//! read: every surface and every service shows a stranger's name with [`plain_name`].

use alloc::borrow::Cow;
use alloc::string::String;

/// What stands in a name in the place of a character nobody sees.
const SEEN: char = '\u{FFFD}';

/// Whether nobody sees `c`, whatever stands beside it: a mark of direction, a character without
/// width or without a picture, the end of a line, a control character. (Unicode's "default
/// ignorable" ones; not the two joiners and not what gives the character before it another form:
/// [`plain_name`] looks at what stands there.)
pub fn is_unseen(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{115F}'..='\u{1160}' | '\u{17B4}'..='\u{17B5}'
            | '\u{180E}' | '\u{200B}' | '\u{200E}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{3164}' | '\u{FEFF}' | '\u{FFA0}'
            | '\u{FFF0}'..='\u{FFFB}' | '\u{1BCA0}'..='\u{1BCA3}' | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E00FF}')
}

/// Whether a joiner (U+200C, U+200D) behind `before` has work to do: in a script that joins its
/// letters – Persian is written with them – and in a picture made of several. Behind a letter of
/// ours it only makes two names look the same.
fn joins(before: Option<char>) -> bool {
    before.is_some_and(|c| c > '\u{58F}' && !('\u{2000}'..='\u{206F}').contains(&c))
}

/// The characters of `name`, each with whether nobody sees it there.
fn judged(name: &str) -> impl Iterator<Item = (char, bool)> + '_ {
    let (mut before, mut flag) = (None, false);
    name.chars().map(move |c| {
        // the flag of Scotland is a black one with such signs behind it
        let sign = flag && ('\u{E0020}'..='\u{E007F}').contains(&c);
        flag = sign || c == '\u{1F3F4}';
        let hidden = match c {
            '\u{200C}' | '\u{200D}' => !joins(before),
            _ => is_unseen(c) && !sign,
        };
        before = Some(c);
        (c, hidden)
    })
}

/// Whether everything in `name` is seen.
pub fn is_plain_name(name: &str) -> bool {
    !judged(name).any(|(_, hidden)| hidden)
}

/// `name` without what nobody sees in it: the start for a new name the person types.
pub fn without_unseen(name: &str) -> String {
    let seen = judged(name).filter(|(_, hidden)| !hidden);
    seen.map(|(c, _)| c).collect()
}

/// A name as it stands in a list, a question or a message: what nobody sees in it shows as
/// `\u{FFFD}`. A name without such characters stays as it is, in every script. Only for names: a
/// translated text, and one that was put together, needs its marks.
pub fn plain_name(name: &str) -> Cow<'_, str> {
    if is_plain_name(name) {
        return Cow::Borrowed(name);
    }
    let shown = judged(name).map(|(c, hidden)| if hidden { SEEN } else { c });
    Cow::Owned(shown.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_nobody_sees_in_a_name_is_seen() {
        for (name, shown) in [
            // the order of the letters: overrides, embeddings, isolates, marks
            ("Bild\u{202E}gpj.exe", "Bild\u{FFFD}gpj.exe"),
            ("a\u{202B}b\u{202C}", "a\u{FFFD}b\u{FFFD}"),
            ("\u{2067}a\u{2069}", "\u{FFFD}a\u{FFFD}"),
            (
                "\u{200F}Bild.jpg\u{200F}.exe",
                "\u{FFFD}Bild.jpg\u{FFFD}.exe",
            ),
            ("صورة\u{200E}.jpg", "صورة\u{FFFD}.jpg"),
            ("\u{61C}a", "\u{FFFD}a"),
            // no width: two names that look the same
            ("Kasse\u{200B}", "Kasse\u{FFFD}"),
            ("Kas\u{AD}se", "Kas\u{FFFD}se"),
            ("\u{FEFF}Kasse", "\u{FFFD}Kasse"),
            ("Kas\u{2060}se", "Kas\u{FFFD}se"),
            ("Kas\u{200D}se", "Kas\u{FFFD}se"),
            ("\u{200C}كاسة", "\u{FFFD}كاسة"),
            ("\u{3164}", "\u{FFFD}"),
            ("Kasse\u{E0041}", "Kasse\u{FFFD}"),
            // control characters, the end of a line
            ("Kasse\u{7}", "Kasse\u{FFFD}"),
            ("Kasse\n1", "Kasse\u{FFFD}1"),
            ("Kasse\u{2028}1\u{85}", "Kasse\u{FFFD}1\u{FFFD}"),
        ] {
            assert_eq!(plain_name(name), shown, "{name:?}");
            assert!(!is_plain_name(name), "{name:?}");
            // what is seen now stays as it is
            assert_eq!(plain_name(shown), shown);
            assert_eq!(without_unseen(name), shown.replace(SEEN, ""));
        }
    }

    #[test]
    fn a_name_in_any_script_stays_as_it_is() {
        for name in [
            "",
            "STICK 32",
            "هاتف أحمد",
            "طابعة المكتب (٢)",
            "مُحَمَّد – ـــ",
            // the joiner of Persian, within a word and behind a letter that stands alone
            "می\u{200C}خواهم",
            "۱۴۰۵ ه\u{200D}.ش",
            "අ\u{DCA}\u{200D}ර",
            "Büro – Straße 1",
            // pictures: put together, with a colour, with a form, the flag of Scotland
            "👩\u{200D}💻",
            "👍🏽 1\u{FE0F}\u{20E3} ❤\u{FE0F}",
            "🏴\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F}",
            "שלום 日本",
        ] {
            assert!(matches!(plain_name(name), Cow::Borrowed(n) if n == name));
            assert_eq!(without_unseen(name), name);
        }
    }
}
