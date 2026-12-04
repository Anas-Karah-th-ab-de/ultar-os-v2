//! The command line: the contract with the platform layer of ibisOffice.
//!
//! ```text
//! ultar-office-pick open [--multiple] [--folders] [--ext docx,xlsx,…] [--start <folder>]
//!                        [--title-key <open|import|picture>]
//! ultar-office-pick save --name <suggestion> [--start <folder>]
//!                        [--format "<label>:<ext1>,<ext2>"]…
//! ```
//! An ending is written without the dot (`docx`; `.docx` and `*.docx` are read the same);
//! `*` stands for every file. A wrong command line ends the program with exit code 64.

use std::path::PathBuf;

/// The two commands, as printed with a wrong command line.
pub const SYNOPSIS: &str = "\
ultar-office-pick open [--multiple] [--folders] [--ext docx,xlsx] [--start DIR] [--title-key open|import|picture]
ultar-office-pick save --name NAME [--start DIR] [--format LABEL:ext1,ext2]...";
/// Exit code of a wrong command line (`EX_USAGE`).
pub const EXIT_USAGE: u8 = 64;
/// Most endings of one `--ext` list or one format.
pub const MAX_ENDINGS: usize = 64;
/// Most `--format` options.
pub const MAX_FORMATS: usize = 32;
/// Longest label of a format, in bytes.
pub const MAX_LABEL: usize = 120;
/// Longest ending, in bytes.
const MAX_ENDING: usize = 16;

/// What the dialog is headed with when it opens something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Title {
    /// "Open".
    #[default]
    Open,
    /// "Import".
    Import,
    /// "Insert picture".
    Picture,
}

/// `open`: choose what is there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Open {
    /// Several entries may be chosen.
    pub multiple: bool,
    /// Folders are chosen instead of files.
    pub folders: bool,
    /// Endings of the files shown (lower case, no dot); empty: every file.
    pub endings: Vec<String>,
    /// The heading.
    pub title: Title,
}

/// One format of `save`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Format {
    /// What the format is called (shown as the caller wrote it).
    pub label: String,
    /// Its endings (lower case, no dot), the first one is added to a name without one;
    /// empty: every file, nothing is added.
    pub endings: Vec<String>,
}

/// `save`: name a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Save {
    /// The suggested file name.
    pub name: String,
    /// The formats offered, in the caller's order.
    pub formats: Vec<Format>,
}

/// What is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Choose files or folders.
    Open(Open),
    /// Name the file to save.
    Save(Save),
}

/// The whole request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// Open or save.
    pub mode: Mode,
    /// The folder shown first (taken only below a granted area).
    pub start: Option<PathBuf>,
}

/// A wrong command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Usage {
    /// Neither `open` nor `save`.
    Command,
    /// An option the command does not have.
    Option(String),
    /// An option without its value.
    Value(String),
    /// A value that cannot be read (the option is named).
    Bad(String),
    /// `save` without `--name`.
    Name,
}

impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Usage::Command => f.write_str("usage: command"),
            Usage::Option(o) => write!(f, "usage: option {o}"),
            Usage::Value(o) => write!(f, "usage: value of {o}"),
            Usage::Bad(o) => write!(f, "usage: bad value of {o}"),
            Usage::Name => f.write_str("usage: --name"),
        }
    }
}

/// Reads a list of endings (`docx,xlsx`): `None` for a wrong one; `*` anywhere means every
/// file (an empty list).
pub fn endings(list: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut any = false;
    for raw in list.split(',') {
        let raw = raw.trim();
        if raw == "*" || raw == "*.*" {
            any = true;
            continue;
        }
        let e = raw.strip_prefix('*').unwrap_or(raw);
        let e = e.strip_prefix('.').unwrap_or(e).to_ascii_lowercase();
        let good = !e.is_empty()
            && e.len() <= MAX_ENDING
            && !e.starts_with('.')
            && !e.ends_with('.')
            && e.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'));
        if !good || out.len() == MAX_ENDINGS {
            return None;
        }
        if !out.contains(&e) {
            out.push(e);
        }
    }
    Some(if any { Vec::new() } else { out })
}

/// Reads one `--format` value: `<label>:<ext1>,<ext2>` (the label may hold colons itself).
pub fn format(value: &str) -> Option<Format> {
    let (label, list) = value.rsplit_once(':')?;
    let label = label.trim();
    let good =
        !label.is_empty() && label.len() <= MAX_LABEL && !label.chars().any(char::is_control);
    Some(Format {
        label: good.then(|| label.to_owned())?,
        endings: endings(list)?,
    })
}

/// The suggested name as it is put into the name field: the last step of what the caller
/// gave, without control characters. Whether it may be saved under is checked on "Save".
fn suggestion(raw: &str) -> String {
    let last = raw.rsplit('/').next().unwrap_or_default();
    last.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

fn open(mut args: impl Iterator<Item = String>) -> Result<Request, Usage> {
    let mut o = Open::default();
    let mut start = None;
    let mut any = false;
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| Usage::Value(arg.clone()));
        match arg.as_str() {
            "--multiple" => o.multiple = true,
            "--folders" => o.folders = true,
            "--ext" => {
                let more = endings(&value()?).ok_or_else(|| Usage::Bad(arg.clone()))?;
                // `*` in any list: every file
                if more.is_empty() {
                    any = true;
                }
                for e in more {
                    if !o.endings.contains(&e) {
                        o.endings.push(e);
                    }
                }
            }
            "--start" => start = Some(PathBuf::from(value()?)),
            "--title-key" => {
                o.title = match value()?.as_str() {
                    "open" => Title::Open,
                    "import" => Title::Import,
                    "picture" => Title::Picture,
                    _ => return Err(Usage::Bad(arg)),
                }
            }
            _ => return Err(Usage::Option(arg)),
        }
    }
    if any {
        o.endings.clear();
    }
    Ok(Request {
        mode: Mode::Open(o),
        start,
    })
}

fn save(mut args: impl Iterator<Item = String>) -> Result<Request, Usage> {
    let mut s = Save::default();
    let mut name = None;
    let mut start = None;
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| Usage::Value(arg.clone()));
        match arg.as_str() {
            "--name" => name = Some(suggestion(&value()?)),
            "--start" => start = Some(PathBuf::from(value()?)),
            "--format" => {
                let f = format(&value()?).ok_or_else(|| Usage::Bad(arg.clone()))?;
                if s.formats.len() == MAX_FORMATS {
                    return Err(Usage::Bad(arg));
                }
                s.formats.push(f);
            }
            _ => return Err(Usage::Option(arg)),
        }
    }
    s.name = name.ok_or(Usage::Name)?;
    Ok(Request {
        mode: Mode::Save(s),
        start,
    })
}

/// Reads the command line (without the program's name).
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Request, Usage> {
    let mut args = args.into_iter();
    match args.next().as_deref() {
        Some("open") => open(args),
        Some("save") => save(args),
        _ => Err(Usage::Command),
    }
}
