//! Scripts (`#!`): the first line, read as Linux's `binfmt_script` reads it. Pure – also compiled and tested on
//! the host (`tools/fuzz/kern`).
//!
//! The interpreter gets its own name, at most one argument (the rest of the line as it stands), the script's
//! name **as the caller gave it** and the caller's arguments. That name is the script's `$0`: a program that is
//! one script under many names learns from it what it is to be. Ubuntu's Wine is one (`wineboot`, `winecfg` …
//! are links to `apploader`): with the resolved path `wineboot -i` asked Wine for an `apploader.exe` and ended
//! with code 1 (OFFEN-PLAN 3.16, 24.12.2026).

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// Bytes of a file's head that count (Linux: `BINPRM_BUF_SIZE`).
const HEAD: usize = 256;
/// Interpreters that are scripts themselves, one after the other, at most (as Linux; more is `ELOOP`).
pub const DEEPEST: usize = 5;

/// Whether the file `data` is a script.
pub fn is(data: &[u8]) -> bool {
    data.starts_with(b"#!")
}

/// What the first line of a script names.
#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    /// Path of the interpreter.
    pub interpreter: String,
    /// Its one argument.
    argument: Option<String>,
}

fn blank(b: &u8) -> bool {
    *b == b' ' || *b == b'\t'
}

impl Line {
    /// Reads the first line. `None`: it names no interpreter, or a name that does not end within [`HEAD`] (cut
    /// off it would be another program's).
    pub fn read(data: &[u8]) -> Option<Line> {
        let head = data[..data.len().min(HEAD)].strip_prefix(b"#!")?;
        let whole = head.iter().position(|&b| b == b'\n');
        let line = &head[..whole.unwrap_or(head.len())];
        let line = &line[line.iter().position(|b| !blank(b))?..];
        let end = line.iter().position(|b| blank(b) || *b == 0);
        if end.is_none() && whole.is_none() && data.len() >= HEAD {
            return None;
        }
        let (name, rest) = line.split_at(end.unwrap_or(line.len()));
        if name.is_empty() {
            return None;
        }
        let rest = &rest[..rest.iter().position(|&b| b == 0).unwrap_or(rest.len())];
        let argument = rest.iter().position(|b| !blank(b)).map(|from| {
            let to = rest.iter().rposition(|b| !blank(b)).map_or(rest.len(), |last| last + 1);
            String::from_utf8_lossy(&rest[from..to]).into_owned()
        });
        Some(Line { interpreter: String::from_utf8_lossy(name).into_owned(), argument })
    }

    /// The interpreter's arguments for the script `called` this way with `argv` (whose first is the name the
    /// caller made up; the interpreter does not get it).
    pub fn argv(&self, called: String, argv: Vec<String>) -> Vec<String> {
        let mut all = vec![self.interpreter.clone()];
        all.extend(self.argument.clone());
        all.push(called);
        all.extend(argv.into_iter().skip(1));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Option<(String, Option<String>)> {
        Line::read(text.as_bytes()).map(|l| (l.interpreter, l.argument))
    }

    fn line(interpreter: &str, argument: Option<&str>) -> Option<(String, Option<String>)> {
        Some((interpreter.into(), argument.map(Into::into)))
    }

    #[test]
    fn the_rest_of_the_line_is_one_argument() {
        assert_eq!(read("#!/bin/sh\necho"), line("/bin/sh", None));
        assert_eq!(read("#! \t/bin/sh -e  \n"), line("/bin/sh", Some("-e")));
        assert_eq!(read("#!/usr/bin/env -S python3 -u\n"), line("/usr/bin/env", Some("-S python3 -u")));
        assert_eq!(read("#!/bin/sh"), line("/bin/sh", None));
        assert_eq!(read("#!/bin/a\0b c\n"), line("/bin/a", None));
    }

    #[test]
    fn a_line_without_a_whole_name_is_no_script() {
        for text in ["#!", "#!\n", "#! \t \n/bin/sh", "echo", "#!\0/bin/sh\n"] {
            assert_eq!(read(text), None, "{text:?}");
        }
        let long = alloc::format!("#!/{}\n", "a".repeat(HEAD));
        assert_eq!(read(&long), None);
        // only the argument is cut off: the interpreter reads the script itself
        let cut = alloc::format!("#!/bin/sh {}\n", "a".repeat(HEAD));
        assert_eq!(read(&cut), line("/bin/sh", Some(&"a".repeat(HEAD - "#!/bin/sh ".len()))));
    }

    #[test]
    fn the_script_keeps_the_name_it_was_called_by() {
        let l = Line::read(b"#!/bin/sh -e\n").unwrap();
        let argv = l.argv("/usr/bin/wineboot".into(), vec!["made up".into(), "-i".into()]);
        assert_eq!(argv, ["/bin/sh", "-e", "/usr/bin/wineboot", "-i"]);
        assert_eq!(l.argv("x".into(), Vec::new()), ["/bin/sh", "-e", "x"]);
    }
}
