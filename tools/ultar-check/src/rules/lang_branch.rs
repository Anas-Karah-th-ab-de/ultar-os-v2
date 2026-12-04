//! Rule `lang-branch` (R10 of the UI plan): no branching on a concrete language outside
//! `ultar-i18n`. Direction, script, plural rules and formats come from the language's
//! `lang.toml` (`lang.direction()`, `lang.is_arabic_script()`, `lang.pick(…)`), so a language
//! added as a pack behaves right without a build.
//!
//! Flagged: `Lang::Ar`, `Lang::En` or `Lang::De` of `ultar_i18n` in a `match` pattern, an
//! `if let`, a comparison (`==`, `!=`) or `matches!`, in code (not tests) of a crate that
//! depends on `ultar-i18n` and has no `Lang` type of its own.
//!
//! [`EXCEPTIONS`] names the places left from before the rule, each with its reason. It is a
//! ratchet: a place may only get fewer findings, and a lower count is reported as a note.

use super::{Context, Outcome, Rule};
use crate::error::CheckError;
use crate::finding::{Finding, Message};
use crate::msg::Key;
use crate::scan::{any_ident_at, ident_at, path_sep_at, punct_at, SourceFile, Token};
use std::collections::BTreeMap;
use std::path::Path;

/// The crate that owns the languages.
const OWNER: &str = "system/core/ultar-i18n/";
/// Dependency name that marks a crate as a user of `ultar_i18n::Lang`.
const DEPENDENCY: &str = "ultar-i18n";
/// The constants of `ultar_i18n::Lang`.
const CONSTANTS: [&str; 3] = ["Ar", "En", "De"];
/// Tokens a pattern may contain between the constant and `=>`.
const PATTERN_PUNCT: [char; 5] = [')', ',', '|', '(', ':'];
/// Most tokens looked at around a constant.
const REACH: usize = 24;

/// Tolerated findings: path, count, reason. May only shrink.
pub const EXCEPTIONS: [(&str, u32, &str); 1] = [(
    "platform/ultar-compositor/src/msg.rs",
    14,
    "operator texts of the compositor program as Rust tables (ar/de lines, English for every \
     other language); moving them into a catalog of their own is open",
)];

/// Runs the rule.
pub fn check(context: &Context<'_>) -> Result<Outcome, CheckError> {
    let mut crates = Crates::default();
    let mut counts: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    for file in context.files.iter().filter(|f| !f.is_under(&[OWNER])) {
        if !crates.uses_i18n_lang(context.root, file, context.files) {
            continue;
        }
        let lines = branch_lines(&file.code, imports_other_lang(&file.code));
        if !lines.is_empty() {
            counts.insert(&file.path, lines);
        }
    }
    let mut outcome = Outcome::default();
    for (path, lines) in counts {
        let allowed = EXCEPTIONS
            .iter()
            .find(|(p, _, _)| *p == path)
            .map_or(0, |(_, count, _)| *count);
        let found = u32::try_from(lines.len()).unwrap_or(u32::MAX);
        if found > allowed {
            for line in lines {
                let message = Message::plain(Key::LangBranch);
                outcome
                    .findings
                    .push(Finding::error(Rule::LangBranch, path, line, message));
            }
        } else if found < allowed {
            let args = [path.to_string(), found.to_string()];
            outcome
                .notes
                .push(Message::new(Key::LangBranchLower, &args));
        }
    }
    Ok(outcome)
}

/// Which crates use `ultar_i18n::Lang` (by their manifest), cached per crate folder.
#[derive(Default)]
struct Crates {
    known: BTreeMap<String, bool>,
}

impl Crates {
    fn uses_i18n_lang(&mut self, root: &Path, file: &SourceFile, all: &[SourceFile]) -> bool {
        let Some(dir) = crate_dir(root, &file.path) else {
            return false;
        };
        if let Some(known) = self.known.get(&dir) {
            return *known;
        }
        let manifest = std::fs::read_to_string(root.join(&dir).join("Cargo.toml"));
        let depends = manifest.is_ok_and(|text| text.contains(DEPENDENCY));
        let prefix = format!("{dir}/");
        let own_lang = all
            .iter()
            .filter(|f| f.path.starts_with(&prefix))
            .any(|f| defines_lang(&f.code));
        let uses = depends && !own_lang;
        self.known.insert(dir, uses);
        uses
    }
}

/// The folder of the crate a file belongs to (nearest folder with a `Cargo.toml`).
fn crate_dir(root: &Path, path: &str) -> Option<String> {
    let mut dir = Path::new(path).parent();
    while let Some(d) = dir {
        if d.as_os_str().is_empty() {
            return None;
        }
        if root.join(d).join("Cargo.toml").is_file() {
            return d.to_str().map(str::to_string);
        }
        dir = d.parent();
    }
    None
}

/// Whether the tokens declare a type named `Lang` (`enum Lang`, `struct Lang`).
pub fn defines_lang(tokens: &[Token]) -> bool {
    (0..tokens.len()).any(|i| {
        (ident_at(tokens, i, "enum") || ident_at(tokens, i, "struct"))
            && ident_at(tokens, i + 1, "Lang")
    })
}

/// Crates whose `Lang` is the one of `ultar-i18n` (the toolkit re-exports it).
const I18N_PATHS: [&str; 3] = ["ultar_i18n", "ultar_ui", "crate"];

/// Whether a `use` statement brings in a `Lang` of another crate (for example the keyboard
/// layouts of `ultar_ime`); then only constants written with `ultar_i18n::` are looked at.
pub fn imports_other_lang(tokens: &[Token]) -> bool {
    let mut i = 0;
    while i < tokens.len() {
        if ident_at(tokens, i, "use") && !tokens[i].in_test {
            let end = (i..tokens.len())
                .find(|&j| punct_at(tokens, j, ';'))
                .unwrap_or(tokens.len());
            let names_lang = (i..end).any(|j| ident_at(tokens, j, "Lang"));
            let from_i18n = I18N_PATHS.iter().any(|p| ident_at(tokens, i + 1, p));
            if names_lang && !from_i18n {
                return true;
            }
            i = end;
        }
        i += 1;
    }
    false
}

/// Lines (outside tests) where a `Lang` constant decides a branch, one entry per line. With
/// `qualified_only`, a constant counts only when written as `ultar_i18n::Lang::…`.
pub fn branch_lines(tokens: &[Token], qualified_only: bool) -> Vec<u32> {
    let mut lines: Vec<u32> = Vec::new();
    for i in 0..tokens.len() {
        let constant = ident_at(tokens, i, "Lang")
            && path_sep_at(tokens, i + 1)
            && CONSTANTS.iter().any(|c| ident_at(tokens, i + 3, c));
        if !constant || tokens[i].in_test {
            continue;
        }
        let start = path_start(tokens, i);
        if qualified_only && !(start..i).any(|j| ident_at(tokens, j, "ultar_i18n")) {
            continue;
        }
        let decides = compared(tokens, start, i + 4)
            || (start > 0 && ident_at(tokens, start - 1, "let"))
            || in_pattern(tokens, start, i + 4)
            || in_matches(tokens, start);
        if decides && lines.last() != Some(&tokens[i].line) {
            lines.push(tokens[i].line);
        }
    }
    lines
}

/// First token of a path such as `ultar_i18n::Lang::Ar`.
fn path_start(tokens: &[Token], mut i: usize) -> usize {
    while i >= 3 && path_sep_at(tokens, i - 2) && any_ident_at(tokens, i - 3) {
        i -= 3;
    }
    i
}

fn compared(tokens: &[Token], start: usize, after: usize) -> bool {
    let op_before = start >= 2
        && punct_at(tokens, start - 1, '=')
        && (punct_at(tokens, start - 2, '=') || punct_at(tokens, start - 2, '!'));
    let op_after = (punct_at(tokens, after, '=') || punct_at(tokens, after, '!'))
        && punct_at(tokens, after + 1, '=');
    op_before || op_after
}

/// Whether the constant stands in a `match` arm pattern: after `{`, `,`, `|` or `(` and followed,
/// through pattern tokens only, by `=>`.
fn in_pattern(tokens: &[Token], start: usize, after: usize) -> bool {
    let opens = start > 0
        && ['{', ',', '|', '(']
            .iter()
            .any(|c| punct_at(tokens, start - 1, *c));
    if !opens {
        return false;
    }
    let mut i = after;
    while i < tokens.len() && i < after + REACH {
        if punct_at(tokens, i, '=') && punct_at(tokens, i + 1, '>') {
            return true;
        }
        let pattern_token =
            any_ident_at(tokens, i) || PATTERN_PUNCT.iter().any(|c| punct_at(tokens, i, *c));
        if !pattern_token {
            return false;
        }
        i += 1;
    }
    false
}

/// Whether the constant is an argument of `matches!(…)`.
fn in_matches(tokens: &[Token], start: usize) -> bool {
    let mut depth = 0usize;
    let mut i = start;
    while i > 0 && start - i < REACH {
        i -= 1;
        if punct_at(tokens, i, ')') {
            depth += 1;
        } else if punct_at(tokens, i, '(') {
            if depth == 0 {
                return i >= 2
                    && punct_at(tokens, i - 1, '!')
                    && ident_at(tokens, i - 2, "matches");
            }
            depth -= 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(code: &str) -> Vec<u32> {
        let tokens = SourceFile::parse("platform/x/src/lib.rs", code).code;
        branch_lines(&tokens, imports_other_lang(&tokens))
    }

    #[test]
    fn branches_are_found() {
        assert_eq!(
            lines("fn f(l: Lang) { match l {\n Lang::Ar => 1,\n _ => 2 } }"),
            [2]
        );
        assert_eq!(lines("fn f(l: Lang) -> bool {\n l == Lang::Ar }"), [2]);
        assert_eq!(lines("fn f(l: Lang) -> bool {\n Lang::De != l }"), [2]);
        assert_eq!(
            lines("fn f(l: Lang) -> bool {\n matches!(l, Lang::En | Lang::De) }"),
            [2]
        );
        assert_eq!(lines("fn f(l: Lang) {\n if let Lang::Ar = l {} }"), [2]);
        assert_eq!(
            lines("fn f(k: K, l: Lang) { match (k, l) {\n (K::A, Lang::Ar) => 1,\n _ => 2 } }"),
            [2]
        );
        assert_eq!(
            lines("fn f(l: L) { match l {\n x => ultar_i18n::Lang::Ar, _ => ultar_i18n::Lang::En == l } }"),
            [2]
        );
    }

    #[test]
    fn values_are_not_branches() {
        assert!(lines("const S: [(Lang, &str); 2] = [(Lang::Ar, A), (Lang::En, B)];").is_empty());
        assert!(lines("fn f() { let t = Translator::new(Lang::En); }").is_empty());
        assert!(
            lines("fn f(w: &str) -> Lang { match w { \"en\" => Lang::En, _ => Lang::Ar } }")
                .is_empty()
        );
        assert!(lines("fn f(l: L) -> Lang { match l { L::Ar => ultar_i18n::Lang::Ar, L::En => ultar_i18n::Lang::En } }")
            .is_empty());
        assert!(
            lines("#[cfg(test)]\nmod tests { fn f(l: Lang) -> bool { l == Lang::Ar } }").is_empty()
        );
    }

    #[test]
    fn another_crates_lang_is_left_alone() {
        let ime = "use ultar_ime::{Act, Lang};\nfn f(l: Lang) -> u8 { match l {\n Lang::Ar => 1,\n _ => 2 } }";
        assert!(lines(ime).is_empty());
        let both = "use ultar_ime::Lang;\nfn f(l: ultar_i18n::Lang) -> bool {\n l == ultar_i18n::Lang::Ar }";
        assert_eq!(lines(both), [3]);
        assert_eq!(
            lines("use ultar_i18n::Lang;\nfn f(l: Lang) -> bool {\n l == Lang::Ar }"),
            [3]
        );
    }

    #[test]
    fn own_lang_types_are_recognised() {
        let parse = |code: &str| SourceFile::parse("a/src/msg.rs", code).code;
        assert!(defines_lang(&parse("pub enum Lang { Ar, En }")));
        assert!(defines_lang(&parse("pub struct Lang(u16);")));
        assert!(!defines_lang(&parse("use ultar_i18n::Lang;")));
    }

    #[test]
    fn exceptions_give_reasons() {
        for (path, count, reason) in EXCEPTIONS {
            assert!(
                path.ends_with(".rs") && count > 0 && reason.len() > 20,
                "{path}"
            );
        }
    }
}
