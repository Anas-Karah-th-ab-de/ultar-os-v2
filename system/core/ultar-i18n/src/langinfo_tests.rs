use super::*;

const PERSIAN: &str = "# Persian\ntag = \"fa\"\nname = \"فارسی\"\ndirection = \"rtl\"\nscript = \"Arab\"\nplural = \"fa\"\nfirst_weekday = \"sat\"   # Saturday\n";

#[test]
fn reads_a_minimal_pack_description() {
    let info = LangInfo::parse(PERSIAN).unwrap();
    assert_eq!(info.tag, "fa");
    assert_eq!(info.name, "فارسی");
    assert_eq!(info.direction, Direction::Rtl);
    assert_eq!(info.script, "Arab");
    assert_eq!(info.plural.id, "fa");
    assert_eq!(info.first_weekday, WeekStart::Saturday);
    assert_eq!(info.locale, "fa.UTF-8");
    assert_eq!(info.keyboard, "fa");
    assert_eq!(info.separators, COMMA_DOT);
}

#[test]
fn round_trips_through_to_toml() {
    for info in [&ARABIC, &ENGLISH, &GERMAN] {
        let text = info.to_toml();
        let back = LangInfo::parse(&text).unwrap();
        assert_eq!(back.tag, info.tag);
        assert_eq!(back.name, info.name);
        assert_eq!(back.direction, info.direction);
        assert_eq!(back.plural.id, info.plural.id);
        assert_eq!(back.separators, info.separators);
        assert_eq!(back.first_weekday, info.first_weekday);
        assert_eq!(back.locale, info.locale);
    }
}

#[test]
fn refuses_bad_files() {
    let with = |extra: &str| LangInfo::parse(&format!("{PERSIAN}{extra}\n"));
    assert_eq!(
        with("colour = \"red\"").unwrap_err(),
        LangTomlError::UnknownKey("colour".into())
    );
    assert_eq!(
        with("tag = \"fa\"").unwrap_err(),
        LangTomlError::Duplicate("tag".into())
    );
    assert_eq!(
        with("group = \"ab\"").unwrap_err().message_key(),
        "i18n.pack.bad_value"
    );
    assert_eq!(with("version = 1").unwrap_err(), LangTomlError::Syntax(8));
    let friday = PERSIAN.replace("\"sat\"", "\"fri\"");
    assert_eq!(
        LangInfo::parse(&friday).unwrap_err(),
        LangTomlError::BadValue("first_weekday".into())
    );
    let no_plural = PERSIAN.replace("plural = \"fa\"\n", "");
    assert_eq!(
        LangInfo::parse(&no_plural).unwrap_err(),
        LangTomlError::Missing("plural")
    );
    let bad_rule = PERSIAN.replace("plural = \"fa\"", "plural = \"klingon\"");
    assert_eq!(
        LangInfo::parse(&bad_rule).unwrap_err(),
        LangTomlError::BadValue("plural".into())
    );
    let bad_dir = PERSIAN.replace("\"rtl\"", "\"up\"");
    assert!(LangInfo::parse(&bad_dir).is_err());
    let big = "#".repeat(MAX_LANG_TOML + 1);
    assert_eq!(LangInfo::parse(&big).unwrap_err(), LangTomlError::TooLarge);
}

#[test]
fn tags_are_checked() {
    for good in ["fa", "ku-Arab", "xx-long", "zh-Hant-TW"] {
        assert!(valid_tag(good), "{good}");
    }
    for bad in ["", "-fa", "fa-", "f a", "../x", "fa--IR", "1fa"] {
        assert!(!valid_tag(bad), "{bad}");
    }
}
