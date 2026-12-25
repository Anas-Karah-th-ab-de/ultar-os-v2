//! What the languages of subtitle tracks call themselves: a film names them by codes of two or
//! three letters.

/// The code of two letters, those of three, the name. Only languages whose letters the system's
/// own fonts have.
const NAMES: [(&str, &str, &str); 34] = [
    (
        "ar",
        "ara",
        "\u{627}\u{644}\u{639}\u{631}\u{628}\u{64a}\u{629}",
    ),
    ("bg", "bul", "Български"),
    ("bs", "bos", "Bosanski"),
    ("ca", "cat", "Català"),
    ("cs", "cze ces", "Čeština"),
    ("da", "dan", "Dansk"),
    ("de", "ger deu", "Deutsch"),
    ("el", "gre ell", "Ελληνικά"),
    ("en", "eng", "English"),
    ("es", "spa", "Español"),
    ("et", "est", "Eesti"),
    ("fa", "per fas", "\u{641}\u{627}\u{631}\u{633}\u{6cc}"),
    ("fi", "fin", "Suomi"),
    ("fr", "fre fra", "Français"),
    ("hr", "hrv", "Hrvatski"),
    ("hu", "hun", "Magyar"),
    ("id", "ind", "Bahasa Indonesia"),
    ("it", "ita", "Italiano"),
    ("ku", "kur", "Kurdî"),
    ("lt", "lit", "Lietuvių"),
    ("lv", "lav", "Latviešu"),
    ("ms", "may msa", "Bahasa Melayu"),
    ("nl", "dut nld", "Nederlands"),
    ("no", "nor nob nno", "Norsk"),
    ("pl", "pol", "Polski"),
    ("pt", "por", "Português"),
    ("ro", "rum ron", "Română"),
    ("ru", "rus", "Русский"),
    ("sk", "slo slk", "Slovenčina"),
    ("sl", "slv", "Slovenščina"),
    ("sr", "srp", "Српски"),
    ("sv", "swe", "Svenska"),
    ("tr", "tur", "T\u{fc}rk\u{e7}e"),
    ("ur", "urd", "\u{627}\u{631}\u{62f}\u{648}"),
];

/// The name of the language `code` (`ger`, `de`, `de-AT`); a code that is not known stands for
/// itself, one that says "no language" for nothing.
pub fn name(code: &str) -> Option<&str> {
    let main = code.split(['-', '_']).next().unwrap_or(code).trim();
    let is = |(two, three, _): &&(&str, &str, &str)| {
        let mut all = three.split(' ').chain([*two]);
        all.any(|known| known.eq_ignore_ascii_case(main))
    };
    if let Some((_, _, name)) = NAMES.iter().find(is) {
        return Some(name);
    }
    let none = ["", "und", "mis", "mul", "zxx", "--"];
    (!none.contains(&main)).then_some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_becomes_the_languages_own_name() {
        for (code, wanted) in [
            ("ger", Some("Deutsch")),
            ("deu", Some("Deutsch")),
            ("de-AT", Some("Deutsch")),
            ("AR", Some("العربية")),
            ("nob", Some("Norsk")),
            ("jpn", Some("jpn")),
            ("und", None),
            ("", None),
        ] {
            assert_eq!(name(code), wanted, "{code}");
        }
        let mut codes: Vec<&str> = NAMES.iter().map(|n| n.0).collect();
        let sorted = codes.clone();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes, sorted);
    }
}
