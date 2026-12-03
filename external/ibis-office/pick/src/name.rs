//! Names: which ones may be a step of a place, which ones are shown, and which ones a file
//! may be saved under.

/// Longest file name taken when saving, in bytes.
pub const MAX_NAME: usize = 200;

/// `true` for a name that may be one step of a place: not empty, not `.`/`..`, without
/// `/`, NUL and control characters (a line break in a name would forge a second answer).
pub fn is_plain_name(name: &str) -> bool {
    !(name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\0'])
        || name.chars().any(char::is_control))
}

/// `true` for a name the dialog shows: plain and not hidden.
pub fn is_shown_name(name: &str) -> bool {
    is_plain_name(name) && !name.starts_with('.')
}

/// Why a file name is not taken when saving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameError {
    /// Nothing typed.
    Empty,
    /// More than [`MAX_NAME`] bytes.
    TooLong,
    /// `/`, NUL or a control character.
    Character,
    /// `.`, `..` or a leading dot (the file would be hidden from this dialog).
    Reserved,
    /// A folder has this name.
    Folder,
    /// Something that is neither a file nor a folder has this name (a link …).
    Taken,
}

impl NameError {
    /// i18n key of the message under the name field.
    pub fn key(self) -> &'static str {
        match self {
            NameError::Empty => "office-pick.bad_name.empty",
            NameError::TooLong => "office-pick.bad_name.too_long",
            NameError::Character => "office-pick.bad_name.character",
            NameError::Reserved => "office-pick.bad_name.reserved",
            NameError::Folder => "office-pick.bad_name.folder",
            NameError::Taken => "office-pick.bad_name.taken",
        }
    }
}

/// The file name the person typed, without the blanks around it, if it may be saved under.
pub fn check_name(typed: &str) -> Result<&str, NameError> {
    let name = typed.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if name.contains(['/', '\0']) || name.chars().any(char::is_control) {
        return Err(NameError::Character);
    }
    if name.starts_with('.') {
        return Err(NameError::Reserved);
    }
    if name.len() > MAX_NAME {
        return Err(NameError::TooLong);
    }
    Ok(name)
}

/// `true` when `name` ends in `.<ending>` (letters compared without case) and has
/// something before it.
pub fn has_ending(name: &str, ending: &str) -> bool {
    let (n, e) = (name.as_bytes(), ending.as_bytes());
    n.len() > e.len() + 1
        && n[n.len() - e.len() - 1] == b'.'
        && n[n.len() - e.len()..].eq_ignore_ascii_case(e)
}

/// `name` with the first of `endings` added unless it already has one of them (no endings:
/// unchanged).
pub fn with_ending(name: &str, endings: &[String]) -> String {
    match endings.first() {
        Some(first) if !endings.iter().any(|e| has_ending(name, e)) => format!("{name}.{first}"),
        _ => name.to_owned(),
    }
}
