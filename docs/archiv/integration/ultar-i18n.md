# ultar-i18n – texts, languages, numbers and dates

> **Archive (as of 2026-12-24) – not maintained.** Current documents: [docs/README.md](../../README.md)

Status: 2026-12-05 · checked against `main` 4eee87dd · Evidence: Linux (crate tests, full run recorded 2026-11-22; CI step "i18n check")

## Purpose

The one place for translated texts and language rules of Ultar OS: message catalogs in Arabic (reference and
default language), English and German, plural rules, digits and number formats, Gregorian and Hijri dates, Arabic
search folding, collation and the base direction of a text. Every system service, shell and app takes its texts
from here by key.

## Structure

Crate `system/core/ultar-i18n` (version 0.9.0, zero dependencies, `#![forbid(unsafe_code)]`), area system core.

### Features

- `std` (default): `Lang::from_env()`, module `check_dir`, binary `ultar-i18n-check`.
- Without `std` the library is `#![no_std]` + `alloc` (kernel / boot chain): `default-features = false`.

### Catalog format (`locales/*.ftl`, also for app catalogs)

```
# comment
key.with.namespace = text with {placeholder}
multi = first line
    indented continuation (joined with a newline)
count.files = {count ->
    [zero] لا ملفات
    [one] ملف واحد
   *[other] {count} ملف
}
brace = literal {"{"} brace
```
- Keys: ASCII letter first, then letters/digits/`_`/`-`/`.`. `{$name}` (Fluent style) is accepted too.
- Variant keys: plural categories (`zero one two few many other`), exact numbers (`[0]`, win over
  categories) or names (`[wifi]`, matched against `Arg::Str`). Exactly one default `*[...]`.
- Nesting of selections is limited to 4. Duplicate keys and empty values are errors.

### Public API (summary)

| Item | Purpose |
|---|---|
| `Lang {Ar, En, De}` | `parse("ar_SY.UTF-8")`, `FromStr`, `code()`, `locale()`, `native_name()`, `direction()`, `index()`, `from_candidates(iter)`, `from_env()` (std; default **Arabic**), `Lang::ALL` |
| `Direction {Rtl, Ltr}`, `direction(lang)` | `is_rtl()`, `opposite()`, `html_dir()` |
| `Side {Start, End}` → `PhysicalSide {Left, Right}` | `side.resolve(direction)`, `resolve_for(lang)`, `PhysicalSide::to_logical` |
| `Catalog` | `parse(src)`, `parse_namespaced(ns, src)`, `merge`, `insert`, `get`, `contains`, `keys`, `iter`, `keys_with_prefix`, `len`, `is_empty` |
| `Message`, `pattern::{Part, Select, Variant, VariantKey}` | `format(lang, args)`, `format_into`, `as_static_text`, `placeholders`, `plural_categories` |
| `Arg {Str, Int, Grouped}` | `From<&str>` and `From<i8..i64, u8..u32>`; `Grouped` writes `1,234,567` |
| `Translator` | `new(lang)` (embedded catalogs), `empty(lang)`, `set_lang`, `t(key) -> Cow<str>`, `t_args(key, &[("name", Arg)]) -> String`, `try_t`, `has`, `lookup`, `add_catalog`, `add_source`, `add_namespaced_source`, `catalog(lang)`, `direction()`, `side(Side)` |
| `plural` | `category(lang, n)`, `categories(lang)`, `PluralCategory` |
| `numbers` | `to_western_digits`, `western_digit`, `normalize_number_input`, `parse_int`, `format_int/uint/fixed`, `group_digits`, `separators(lang)` |
| `calendar` | `Date`, `HijriDate` (tabular civil), `to_hijri`/`to_gregorian`, `Weekday`, `WeekStart` (`default_for(lang)`, `days()`, `parse`), `Date::from_unix_seconds(secs, offset)` |
| `datefmt` | `month_name` (`MonthNames::Levantine`/`Alternative`), `hijri_month_name`, `weekday_name`, `weekday_short_name`, `format_date_numeric/long/with_weekday`, `format_hijri_long`, `format_time` (`ClockStyle`) |
| `units` | `format_size(bytes, &tr)`, `format_percent(n, &tr)` |
| `arabic` | `normalize_for_search`, `search_matches`, `is_tashkeel`, `is_ignorable`, `fold_letter`, `decompose_presentation_form` |
| `collation` | `collation_key`, `compare`, `sort` |
| `bidi` | `contains_rtl`, `first_strong_direction`, `direction_of(text, fallback)`, `is_rtl_char`, `is_ltr_char` |
| `check` | `missing_keys(reference, other)`, `placeholder_mismatches`, `incomplete_plurals(catalog, lang)`, `compare_catalogs` |
| `check_dir` (std) | `check_directory(path)`, `check_sources`, `Report`, `Problem::describe(&tr)`, `CheckError` |
| Errors | `ParseError {line, kind, key}`, `ParseErrorKind`, `NumberError`, `DateError`, `UnknownLangError`, `CheckError` – all implement `Error` + `Display` and have `message_key()` (catalog keys `i18n.*`) for user-facing text |
| `tz` (std) | offset of a time zone from UTC: from the zone file (TZif, `/usr/share/zoneinfo/<name>`) when the system has one, otherwise from a short table (zones without summer time, plus Beirut and Berlin by their rules); setting `datetime.timezone.name`, default `Asia/Damascus` |

### How other crates use it

```rust
let mut tr = Translator::new(Lang::from_env());            // system/CLI; kernel: Translator::new(Lang::Ar)
tr.add_namespaced_source(Lang::Ar, "apps.notes", include_str!("../locales/ar.ftl"))?;   // app catalogs
let title = tr.t("settings.display.title");
let line  = tr.t_args("count.files", &[("count", Arg::Int(n))]);
let edge  = Side::Start.resolve(tr.direction());           // UI code never says left/right
```
- Hardware/driver classes: `hw.class.<id>`, states `hw.state.<id>`; editions `edition.*`, form factors `form.*`.
- CI: `ultar-i18n-check <locales-dir>` – exit 0 clean, 1 problems, 2 usage/IO error; reference is `ar.ftl`.
- This crate reads no settings files; language, week start, 12/24 h, month-name style and Hijri display are
  passed in by the caller. The one exception is the module `tz`, which reads zone files.

### Embedded catalogs

`locales/ar.ftl`, `en.ftl`, `de.ftl`: 346 keys each.

## Behaviour and limits

Fallback chain of `t`/`t_args`: requested language → Arabic → the key itself. A missing argument is
rendered as `{name}`. Plural rules follow the language in which the message was found.

- The default language without any setting is Arabic.
- The old German-first crate `ultar-sprache` still exists and is still used by `ultar-shell` (the v1 shell),
  `ultar-apps`, `ultar-ctl` and `ultar-pkg` (command-line texts and phrase tables). Its phrase-replacement approach
  (translating German output after the fact) is intentionally not carried over; new code uses keys.
- The kernel (`kernel/ultar-kern`) does not use this crate; `no_std` is only verified by building
  `--no-default-features` on the host target.
- Arabic texts were written by an agent, not reviewed by a native speaker. Driver is rendered as «تعريف».
- Plural rules cover whole numbers only (no decimals); `Arg` has no float variant.
- Hijri is the tabular civil calendar; Umm al-Qura / moon sighting can differ by 1–2 days. No user
  offset (±days) yet.
- Collation is a compact own table (Arabic before Latin, ة after ه, hamza forms with their carrier,
  Latin-1 diacritics folded); it is not full UCA/CLDR. Digit strings sort character by character, not by value.
- `first_strong_direction` only picks a base direction; full BiDi reordering and shaping belong to `ultar-ui`.
- No currency formatting, no relative-time helper beyond the `time.minutes_ago` key.
- `Translator::new` parses all three embedded catalogs at construction (no lazy loading, no global instance).

## Verification

- Tests in the tree: unit tests in `src/` (`parser_tests.rs`, `calendar_tests.rs`, `check_dir_tests.rs` and in
  the modules), `tests/api.rs`, `tests/check_bin.rs` (runs the binary), `tests/completeness.rs` – 123 test functions
  in total. Not run again on 2026-12-05.
- Last recorded full run: 2026-11-22 (117 passed at that time; `cargo fmt --check` and `cargo clippy --all-targets
  -- -D warnings` clean, also `--no-default-features --lib`).
- `tests/completeness.rs` fails when a key is missing in any direction or placeholders differ – verified
  once by hand by deleting a key and renaming a placeholder in `en.ftl` (2 tests failed), then restored.
- Hijri reference dates were cross-checked against an independent implementation of the standard
  tabular formula (Python, not part of the crate); the crate tests hold 10 fixed date pairs, a
  day-by-day round trip over ~1700 Hijri years and year lengths for 3000 years.
- CI (`.github/workflows/ci.yml`): step "i18n check (every key in every language)".
- `Lang::from_env()` is only tested indirectly through the binary tests.

## Open

- see OFFEN-PLAN B6 – Arabic texts to be proofread by the owner.
- see OFFEN-PLAN Abschnitt D.
