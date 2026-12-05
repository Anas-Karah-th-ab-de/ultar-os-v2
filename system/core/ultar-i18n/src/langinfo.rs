//! What a language is, as data: the built-in descriptions of Arabic, English and German and the
//! reader of a pack's `lang.toml`.
//!
//! ```text
//! tag = "fa"                 # BCP-47, equal to the pack's folder name
//! name = "فارسی"             # own name, for pickers
//! direction = "rtl"          # rtl | ltr – layout is mirrored for rtl
//! script = "Arab"            # ISO 15924: Arab, Latn, Cyrl, Hebr, Grek …
//! plural = "fa"              # rule id of the CLDR table (crate::plural::RULES)
//! digits = "latn"            # Ultar OS shows Western digits 0–9 (input in ٠–٩/۰–۹ is folded)
//! calendar = "gregorian"     # gregorian | hijri | persian
//! date = "yyyy/MM/dd"        # short date pattern
//! group = ","                # thousands separator
//! decimal = "."              # decimal separator
//! first_weekday = "sat"      # sat | sun | mon
//! locale = "fa_IR.UTF-8"     # POSIX locale for child processes
//! keyboard = "fa"            # keyboard layout id
//! version = "1"              # pack version
//! ```
//!
//! Only `tag`, `name`, `direction`, `script` and `plural` are required. An unknown key, a value
//! out of range or an unknown plural rule refuses the whole file.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::fmt;

use crate::calendar::WeekStart;
use crate::lang::Direction;
use crate::numbers::Separators;
use crate::plural::{self, PluralRule};

/// Largest `lang.toml` in bytes.
pub const MAX_LANG_TOML: usize = 8 * 1024;

/// The description of a language (`lang.toml`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LangInfo {
    /// BCP-47 tag.
    pub tag: &'static str,
    /// Own name of the language.
    pub name: &'static str,
    /// Base direction.
    pub direction: Direction,
    /// ISO 15924 script code.
    pub script: &'static str,
    /// Plural rule from the CLDR table.
    pub plural: &'static PluralRule,
    /// Digit system (`latn`).
    pub digits: &'static str,
    /// Calendar shown by default.
    pub calendar: &'static str,
    /// Short date pattern.
    pub date: &'static str,
    /// Number separators.
    pub separators: Separators,
    /// First day of the week.
    pub first_weekday: WeekStart,
    /// POSIX locale name.
    pub locale: &'static str,
    /// Keyboard layout id.
    pub keyboard: &'static str,
    /// Pack version (`builtin` for built-in descriptions).
    pub version: &'static str,
}

const COMMA_DOT: Separators = Separators {
    group: ',',
    decimal: '.',
};

/// Arabic (built in, reference language).
pub static ARABIC: LangInfo = LangInfo {
    tag: "ar",
    name: "العربية",
    direction: Direction::Rtl,
    script: "Arab",
    plural: &plural::RULES[0],
    digits: "latn",
    calendar: "gregorian",
    date: "d/M/yyyy",
    separators: COMMA_DOT,
    first_weekday: WeekStart::Saturday,
    locale: "ar_SY.UTF-8",
    keyboard: "ar",
    version: "builtin",
};

/// English (built in, first fallback).
pub static ENGLISH: LangInfo = LangInfo {
    tag: "en",
    name: "English",
    direction: Direction::Ltr,
    script: "Latn",
    plural: &plural::RULES[1],
    digits: "latn",
    calendar: "gregorian",
    date: "M/d/yyyy",
    separators: COMMA_DOT,
    first_weekday: WeekStart::Sunday,
    locale: "en_US.UTF-8",
    keyboard: "us",
    version: "builtin",
};

/// German as known before its pack is read (the pack's `lang.toml` replaces it).
pub static GERMAN: LangInfo = LangInfo {
    tag: "de",
    name: "Deutsch",
    direction: Direction::Ltr,
    script: "Latn",
    plural: &plural::RULES[1],
    digits: "latn",
    calendar: "gregorian",
    date: "d.M.yyyy",
    separators: Separators {
        group: '.',
        decimal: ',',
    },
    first_weekday: WeekStart::Monday,
    locale: "de_DE.UTF-8",
    keyboard: "de",
    version: "builtin",
};

/// Why a `lang.toml` was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LangTomlError {
    /// Larger than [`MAX_LANG_TOML`].
    TooLarge,
    /// A line is not `key = "value"`.
    Syntax(usize),
    /// A key the format does not know.
    UnknownKey(String),
    /// A key appears twice.
    Duplicate(String),
    /// A required key is missing.
    Missing(&'static str),
    /// A value is out of range.
    BadValue(String),
}

impl LangTomlError {
    /// Message key that describes this error in the catalogs.
    pub const fn message_key(&self) -> &'static str {
        match self {
            LangTomlError::TooLarge => "i18n.pack.too_large",
            LangTomlError::Syntax(_) => "i18n.pack.syntax",
            LangTomlError::UnknownKey(_) => "i18n.pack.unknown_key",
            LangTomlError::Duplicate(_) => "i18n.pack.duplicate",
            LangTomlError::Missing(_) => "i18n.pack.missing",
            LangTomlError::BadValue(_) => "i18n.pack.bad_value",
        }
    }
}

impl fmt::Display for LangTomlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LangTomlError::TooLarge => f.write_str("lang.toml too large"),
            LangTomlError::Syntax(line) => write!(f, "lang.toml line {line}: not key = \"value\""),
            LangTomlError::UnknownKey(key) => write!(f, "lang.toml: unknown key {key}"),
            LangTomlError::Duplicate(key) => write!(f, "lang.toml: {key} given twice"),
            LangTomlError::Missing(key) => write!(f, "lang.toml: {key} missing"),
            LangTomlError::BadValue(key) => write!(f, "lang.toml: bad value of {key}"),
        }
    }
}

const KEYS: [&str; 14] = [
    "tag",
    "name",
    "direction",
    "script",
    "plural",
    "digits",
    "calendar",
    "date",
    "group",
    "decimal",
    "first_weekday",
    "locale",
    "keyboard",
    "version",
];

/// `true` for a BCP-47-like tag: ASCII letters, digits and `-`, starting with a letter, at most
/// 35 characters, no empty subtag (`fa`, `ku-Arab`, `xx-long`).
pub fn valid_tag(tag: &str) -> bool {
    tag.len() <= 35
        && tag.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && tag
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn unquote(raw: &str) -> Option<String> {
    let inner = raw.trim().strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let rest = chars.as_str().trim();
                return (rest.is_empty() || rest.starts_with('#')).then_some(out);
            }
            '\\' => out.push(chars.next()?),
            other => out.push(other),
        }
    }
    None
}

fn leak(text: String) -> &'static str {
    text.leak()
}

/// The values of a `lang.toml`, in the order of [`KEYS`].
type Values = [Option<String>; KEYS.len()];

fn read_values(text: &str) -> Result<Values, LangTomlError> {
    if text.len() > MAX_LANG_TOML {
        return Err(LangTomlError::TooLarge);
    }
    let mut values: Values = Default::default();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let syntax = || LangTomlError::Syntax(index + 1);
        let (key, raw) = line.split_once('=').ok_or_else(syntax)?;
        let key = key.trim();
        let slot = KEYS
            .iter()
            .position(|k| *k == key)
            .ok_or_else(|| LangTomlError::UnknownKey(String::from(key)))?;
        let value = unquote(raw).ok_or_else(syntax)?;
        if values[slot].replace(value).is_some() {
            return Err(LangTomlError::Duplicate(String::from(key)));
        }
    }
    Ok(values)
}

fn one_char(key: &str, value: Option<String>, default: char) -> Result<char, LangTomlError> {
    let Some(value) = value else {
        return Ok(default);
    };
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Ok(c),
        _ => Err(LangTomlError::BadValue(String::from(key))),
    }
}

impl LangInfo {
    /// Reads a `lang.toml`. The strings live for the rest of the program (a language is
    /// registered once per process).
    pub fn parse(text: &str) -> Result<LangInfo, LangTomlError> {
        let [tag, name, direction, script, plural_id, digits, calendar, date, group, decimal, week, locale, keyboard, version] =
            read_values(text)?;
        let bad = |key: &str| LangTomlError::BadValue(String::from(key));
        let tag = tag.ok_or(LangTomlError::Missing("tag"))?;
        if !valid_tag(&tag) {
            return Err(bad("tag"));
        }
        let name = name.ok_or(LangTomlError::Missing("name"))?;
        if name.trim().is_empty() || name.chars().count() > 64 {
            return Err(bad("name"));
        }
        let direction = match direction
            .ok_or(LangTomlError::Missing("direction"))?
            .as_str()
        {
            "rtl" => Direction::Rtl,
            "ltr" => Direction::Ltr,
            _ => return Err(bad("direction")),
        };
        let script = script.ok_or(LangTomlError::Missing("script"))?;
        let script_ok = script.len() == 4 && script.bytes().all(|b| b.is_ascii_alphabetic());
        if !script_ok {
            return Err(bad("script"));
        }
        let plural_id = plural_id.ok_or(LangTomlError::Missing("plural"))?;
        let plural = plural::rule(&plural_id).ok_or_else(|| bad("plural"))?;
        let first_weekday = match week {
            None => WeekStart::Monday,
            Some(id) => WeekStart::from_id(&id).ok_or_else(|| bad("first_weekday"))?,
        };
        let separators = Separators {
            group: one_char("group", group, ',')?,
            decimal: one_char("decimal", decimal, '.')?,
        };
        let locale = locale.unwrap_or_else(|| format!("{}.UTF-8", tag.replace('-', "_")));
        Ok(LangInfo {
            keyboard: leak(keyboard.unwrap_or_else(|| tag.clone())),
            tag: leak(tag),
            name: leak(name),
            direction,
            script: leak(script),
            plural,
            digits: leak(digits.unwrap_or_else(|| String::from("latn"))),
            calendar: leak(calendar.unwrap_or_else(|| String::from("gregorian"))),
            date: leak(date.unwrap_or_else(|| String::from("d/M/yyyy"))),
            separators,
            first_weekday,
            locale: leak(locale),
            version: leak(version.unwrap_or_else(|| String::from("1"))),
        })
    }

    /// Moves the description to the heap for the rest of the program.
    pub fn leak(self) -> &'static LangInfo {
        Box::leak(Box::new(self))
    }

    /// Writes the description as `lang.toml` text (what `ultar-i18n new` puts into a pack).
    pub fn to_toml(&self) -> String {
        let week = self.first_weekday.first_day().id();
        let dir = self.direction.html_dir();
        let pairs: [(&str, &str); 6] = [
            ("tag", self.tag),
            ("name", self.name),
            ("direction", dir),
            ("script", self.script),
            ("plural", self.plural.id),
            ("digits", self.digits),
        ];
        let mut out = String::new();
        let mut push = |key: &str, value: &str| {
            let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
            out.push_str(&format!("{key} = \"{escaped}\"\n"));
        };
        for (key, value) in pairs {
            push(key, value);
        }
        push("calendar", self.calendar);
        push("date", self.date);
        push("group", self.separators.group.encode_utf8(&mut [0; 4]));
        push("decimal", self.separators.decimal.encode_utf8(&mut [0; 4]));
        push("first_weekday", week);
        push("locale", self.locale);
        push("keyboard", self.keyboard);
        push("version", self.version);
        out
    }
}

#[cfg(test)]
#[path = "langinfo_tests.rs"]
mod tests;
