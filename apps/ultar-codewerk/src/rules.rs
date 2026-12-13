//! The judge of a code project (WERKSTATT-PLAN §4 „Richter ist ein Programm“): which files the
//! helper may write and which words their Rust may use. It reads the source as words – comments
//! and the insides of strings are left out – so a forbidden word cannot hide in a macro: every
//! identifier a macro builds a path from stands in the source as it is.
//!
//! Two parts of a project are judged differently:
//! * **logic** – `src/lib.rs`, every other file below `src/` and all of `tests/`: plain Rust.
//!   `code_test` runs it in the Code-Werkstatt's own cell, so it may not reach files, the
//!   environment, other programs or the network, and may not name the window or the SDK.
//! * **window** – `src/main.rs` and `src/fenster/`: built, never run by the Code-Werkstatt; it
//!   runs only in the app's own cell, with the rights the person confirmed. It may keep files.
//!
//! For both: no `unsafe` (the compiler forbids it too, `Cargo.toml` is the service's), no
//! foreign functions, no inline assembly, no files pulled in by a macro, no other programs,
//! no network (an app of the workshop gets none).

/// Most files of a project.
pub const MAX_FILES: usize = 64;
/// Largest source file.
pub const MAX_FILE: usize = 64 * 1024;
/// Largest project (all sources).
pub const MAX_TOTAL: usize = 1024 * 1024;
/// Deepest path (`src/a/b/c.rs`).
const MAX_DEPTH: usize = 4;

/// Words no file may use.
const NEVER: &[&str] = &[
    "unsafe",
    "extern",
    "asm",
    "global_asm",
    "naked_asm",
    "include",
    "include_str",
    "include_bytes",
    "option_env",
    "no_mangle",
    "export_name",
    "link_section",
    "link_name",
    "link_args",
    "no_main",
    "proc_macro",
    "feature",
    "cfg_attr",
    "net",
    "os",
    "Command",
    "Stdio",
    "TcpStream",
    "TcpListener",
    "UdpSocket",
    "UnixStream",
    "UnixListener",
    "libc",
    "rustix",
    "nix",
];

/// Words only the window may use (it runs in the app's own cell, never in the workshop's).
const WINDOW_ONLY: &[&str] = &[
    "fs",
    "env",
    "process",
    "File",
    "OpenOptions",
    "read_dir",
    "remove_file",
    "remove_dir",
    "remove_dir_all",
    "set_permissions",
    "symlink",
    "hard_link",
    "fenster",
];

/// Whether a project-relative path is one the helper may write: `src/…` or `tests/…`, a
/// `.rs` file, lower-case words, at most four parts.
pub fn path_ok(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let word = |p: &str| {
        !p.is_empty()
            && p.len() <= 48
            && p.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            && !p.starts_with(|c: char| c.is_ascii_digit())
    };
    let Some((last, folders)) = parts.split_last() else {
        return false;
    };
    let Some(stem) = last.strip_suffix(".rs") else {
        return false;
    };
    parts.len() >= 2
        && parts.len() <= MAX_DEPTH
        && matches!(parts[0], "src" | "tests")
        && folders[1..].iter().all(|p| word(p))
        && word(stem)
}

/// Whether `path` belongs to the window part (see the module).
pub fn is_window(path: &str) -> bool {
    path == "src/main.rs" || path.starts_with("src/fenster/")
}

/// The words of Rust source: identifiers (a raw `r#x` as `x`) and single punctuation
/// characters, without comments and without what strings and characters hold.
pub fn words(source: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut lexer = Lexer {
        chars: source.chars().collect(),
        at: 0,
        line: 1,
    };
    while let Some(c) = lexer.peek(0) {
        let line = lexer.line;
        if c.is_whitespace() {
            lexer.bump();
        } else if lexer.comment() || lexer.literal() {
            continue;
        } else if c == '_' || c.is_alphanumeric() {
            out.push((line, lexer.ident()));
        } else {
            lexer.bump();
            out.push((line, c.to_string()));
        }
    }
    out
}

struct Lexer {
    chars: Vec<char>,
    at: usize,
    line: usize,
}

impl Lexer {
    fn peek(&self, n: usize) -> Option<char> {
        self.chars.get(self.at + n).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.at += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    /// Skips a comment (nested block comments too); `false` when none starts here.
    fn comment(&mut self) -> bool {
        match (self.peek(0), self.peek(1)) {
            (Some('/'), Some('/')) => {
                while self.peek(0).is_some_and(|c| c != '\n') {
                    self.bump();
                }
                true
            }
            (Some('/'), Some('*')) => {
                let mut depth = 0usize;
                while let Some(c) = self.bump() {
                    if c == '/' && self.peek(0) == Some('*') {
                        self.bump();
                        depth += 1;
                    } else if c == '*' && self.peek(0) == Some('/') {
                        self.bump();
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// Skips a string, byte string, raw string or character literal; `false` when none starts
    /// here (a lifetime `'a` is not a literal).
    fn literal(&mut self) -> bool {
        let prefix = match (self.peek(0), self.peek(1), self.peek(2)) {
            (Some('b' | 'c'), Some('r'), Some('"' | '#')) => 2,
            (Some('r'), Some('"' | '#'), _) => 1,
            (Some('b' | 'c'), Some('"'), _) | (Some('b'), Some('\''), _) => 1,
            (Some('"' | '\''), _, _) => 0,
            _ => return false,
        };
        let raw = prefix > 0 && self.peek(prefix - 1) == Some('r');
        if raw {
            return self.raw(prefix);
        }
        let quote = self.peek(prefix).unwrap_or('"');
        if quote == '\'' && !self.is_char(prefix) {
            return false;
        }
        for _ in 0..=prefix {
            self.bump();
        }
        while let Some(c) = self.bump() {
            if c == '\\' {
                self.bump();
            } else if c == quote {
                break;
            }
        }
        true
    }

    /// Whether the `'` at `n` opens a character literal (not a lifetime or a label).
    fn is_char(&self, n: usize) -> bool {
        matches!(
            (self.peek(n + 1), self.peek(n + 2)),
            (Some('\\'), _) | (Some(_), Some('\''))
        )
    }

    fn raw(&mut self, prefix: usize) -> bool {
        for _ in 0..prefix {
            self.bump();
        }
        let mut hashes = 0;
        while self.peek(0) == Some('#') {
            self.bump();
            hashes += 1;
        }
        if self.peek(0) != Some('"') {
            // `r#ident`: a raw identifier, not a string – the caller reads the word
            return hashes == 0;
        }
        self.bump();
        while let Some(c) = self.bump() {
            if c == '"' && (0..hashes).all(|k| self.peek(k) == Some('#')) {
                for _ in 0..hashes {
                    self.bump();
                }
                break;
            }
        }
        true
    }

    fn ident(&mut self) -> String {
        let mut word = String::new();
        while let Some(c) = self.peek(0).filter(|c| *c == '_' || c.is_alphanumeric()) {
            word.push(c);
            self.bump();
        }
        word
    }
}

/// One finding of the judge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The file.
    pub file: String,
    /// The line.
    pub line: usize,
    /// What is wrong, in words for the model.
    pub what: String,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.what)
    }
}

fn forbidden(word: &str, window: bool) -> Option<&'static str> {
    if NEVER.contains(&word) {
        return Some("is not allowed in an app of the workshop (no unsafe, no foreign code, no other programs, no network)");
    }
    if !window && (WINDOW_ONLY.contains(&word) || word.starts_with("ultar_")) {
        return Some("is only allowed in the window (src/main.rs, src/fenster/): the logic stays plain Rust so code_test can run it");
    }
    None
}

/// What the judge finds in one file's source.
pub fn judge(file: &str, source: &str) -> Vec<Finding> {
    let window = is_window(file);
    let words = words(source);
    let mut out = Vec::new();
    for (i, (line, word)) in words.iter().enumerate() {
        let word = word.strip_prefix("r#").unwrap_or(word);
        let next = words.get(i + 1).map(|(_, w)| w.as_str());
        let why = forbidden(word, window).or_else(|| {
            // `env!` reads the building machine; `#[path]` pulls in any file; `mod main` the window
            let attribute = i >= 2 && words[i - 1].1 == "[" && words[i - 2].1 == "#";
            match (word, next) {
                ("env", Some("!")) => Some("env! is not allowed (it reads the building machine)"),
                ("path" | "link", _) if attribute => Some("this attribute is not allowed"),
                ("main", _) if !window && i > 0 && words[i - 1].1 == "mod" => {
                    Some("the logic may not take in the window")
                }
                _ => None,
            }
        });
        if let Some(why) = why {
            out.push(Finding {
                file: file.to_owned(),
                line: *line,
                what: format!("`{word}` {why}"),
            });
        }
    }
    out
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
