//! Where documents live: a `files://<area>/<path>` URI names a file below the cell's granted
//! areas; nothing outside is reachable (no `..`, no absolute parts). New documents go to
//! `documents` with a `.docx` ending.

use std::path::{Path, PathBuf};

/// Longest URI taken.
pub const MAX_URI: usize = 4096;
/// The area new documents are saved in.
pub const NEW_IN: &str = "documents";

/// The block (from 0) an address names behind the file (`…#b12`): where the person was when they
/// handed the document over from another device. `None`: none.
pub fn block_of(uri: &str) -> Option<usize> {
    let (_, place) = uri.split_once('#')?;
    place.strip_prefix('b')?.parse().ok()
}

/// The path of the file a `files://` URI names below `areas`, whatever place in it follows (`#…`;
/// a `#` of a name is written `%23`); `None` for anything else.
pub fn path_of(uri: &str, areas: &Path) -> Option<PathBuf> {
    if uri.len() > MAX_URI || uri.chars().any(char::is_control) {
        return None;
    }
    let rest = uri.strip_prefix("files://")?;
    let rest = rest.split_once('#').map_or(rest, |(file, _)| file);
    let mut path = areas.to_path_buf();
    let mut parts = 0;
    for raw in rest.split('/').filter(|p| !p.is_empty()) {
        let part = decode(raw)?;
        if part == "." || part == ".." || part.contains('/') || part.contains('\0') {
            return None;
        }
        path.push(part);
        parts += 1;
    }
    (parts >= 2).then_some(path)
}

/// The `files://` URI of a file below `areas` (the inverse of [`path_of`]); `None` for a
/// path outside.
pub fn uri_of(path: &Path, areas: &Path) -> Option<String> {
    let rel = path.strip_prefix(areas).ok()?;
    let mut uri = String::from("files:/");
    for part in rel.components() {
        let s = part.as_os_str().to_str()?;
        uri.push('/');
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                uri.push(char::from(b));
            } else {
                uri.push_str(&format!("%{b:02X}"));
            }
        }
    }
    (rel.components().count() >= 2).then_some(uri)
}

/// Where a new document called `name` is saved (in [`NEW_IN`]); `None` for a bad name.
pub fn new_path(name: &str, areas: &Path) -> Option<PathBuf> {
    with_ext(name, "docx", areas)
}

/// Like [`new_path`] with another ending (`pdf` for the export).
pub fn with_ext(name: &str, ext: &str, areas: &Path) -> Option<PathBuf> {
    let name = clean_name(name)?;
    let suffix = format!(".{ext}");
    let name = if name.to_ascii_lowercase().ends_with(&suffix) {
        name.to_owned()
    } else {
        format!("{name}{suffix}")
    };
    Some(areas.join(NEW_IN).join(name))
}

/// The file called `name` in [`NEW_IN`] (a picture to insert); `None` for a bad name.
pub fn existing(name: &str, areas: &Path) -> Option<PathBuf> {
    Some(areas.join(NEW_IN).join(clean_name(name)?))
}

fn clean_name(name: &str) -> Option<&str> {
    let name = name.trim();
    let bad = name.is_empty()
        || name.len() > 255
        || name == "."
        || name == ".."
        || name.contains(['/', '\\', '\0'])
        || name.chars().any(char::is_control);
    (!bad).then_some(name)
}

fn decode(part: &str) -> Option<String> {
    let raw = part.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = std::str::from_utf8(raw.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_files_uri_is_a_path_below_the_areas() {
        let a = Path::new("/areas");
        assert_eq!(
            path_of("files://documents/%D9%85%D8%B3%D8%AA%D9%86%D8%AF.docx", a),
            Some(PathBuf::from("/areas/documents/مستند.docx"))
        );
        assert_eq!(path_of("files://documents/../x", a), None);
        assert_eq!(path_of("file:///etc/passwd", a), None);
        assert_eq!(path_of("files://documents", a), None);
    }

    #[test]
    fn new_documents_go_to_documents_with_docx() {
        let a = Path::new("/areas");
        assert_eq!(
            new_path("مستند", a),
            Some(PathBuf::from("/areas/documents/مستند.docx"))
        );
        assert_eq!(
            new_path("a.docx", a),
            Some(PathBuf::from("/areas/documents/a.docx"))
        );
        assert_eq!(new_path("../x", a), None);
        assert_eq!(new_path("  ", a), None);
    }
}
