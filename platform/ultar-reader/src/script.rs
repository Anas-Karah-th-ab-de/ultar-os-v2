//! Which voice speaks which piece of a line: Arabic letters the Arabic voice, Latin letters the
//! voice of the system's language (English where the system is Arabic). Digits, spaces and signs
//! belong to the piece they stand in, so a version number is not torn apart.

use ultar_i18n::Lang;

/// A piece of a line in one language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The words.
    pub text: String,
    /// The language tag of the voice (`ar`, `de`, `en`, …).
    pub lang: String,
}

fn is_arabic(c: char) -> bool {
    matches!(c,
        '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{08A0}'..='\u{08FF}'
        | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

/// The tag of the voice for letters like `c` (`None`: no letter, it stays with its piece).
fn voice(c: char, ui: Lang) -> Option<&'static str> {
    if !c.is_alphabetic() {
        return None;
    }
    if is_arabic(c) {
        return Some("ar");
    }
    Some(match ui {
        ui if ui.is_arabic_script() => "en",
        ui => ui.code(),
    })
}

/// Signs that only steer the direction of text are not spoken.
pub fn steers(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// `line` in pieces of one language each, in the order they are spoken.
pub fn pieces(line: &str, ui: Lang) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut lead = String::new();
    for c in line.chars().filter(|c| !steers(*c)) {
        let own = voice(c, ui);
        match (out.last_mut(), own) {
            (Some(last), None) => last.text.push(c),
            (Some(last), Some(tag)) if last.lang == tag => last.text.push(c),
            (_, Some(tag)) => {
                let mut text = std::mem::take(&mut lead);
                text.push(c);
                out.push(Piece {
                    text,
                    lang: tag.to_owned(),
                });
            }
            (None, None) => lead.push(c),
        }
    }
    if out.is_empty() && !lead.trim().is_empty() {
        out.push(Piece {
            text: lead,
            lang: ui.code().to_owned(),
        });
    }
    out.retain(|p| !p.text.trim().is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(line: &str, ui: Lang) -> Vec<(String, String)> {
        let all = pieces(line, ui).into_iter();
        all.map(|p| (p.lang, p.text.trim().to_owned())).collect()
    }

    fn want(all: &[(&str, &str)]) -> Vec<(String, String)> {
        let one = |(l, t): &(&str, &str)| ((*l).to_owned(), (*t).to_owned());
        all.iter().map(one).collect()
    }

    #[test]
    fn every_script_gets_its_voice_and_numbers_stay_where_they_stand() {
        assert_eq!(
            split("افتح USB Audio 0 الآن", Lang::Ar),
            want(&[("ar", "افتح"), ("en", "USB Audio 0"), ("ar", "الآن")])
        );
        assert_eq!(
            split("Öffnen, Taste", Lang::De),
            want(&[("de", "Öffnen, Taste")])
        );
        assert_eq!(split("3 von 12", Lang::De), want(&[("de", "3 von 12")]));
        assert_eq!(split("42", Lang::Ar), want(&[("ar", "42")]));
        assert_eq!(
            split("\u{2068}ملف\u{2069}: a.txt", Lang::En),
            want(&[("ar", "ملف:"), ("en", "a.txt")])
        );
        assert!(split("  \u{200F} ", Lang::De).is_empty());
    }
}
