//! Where the service works in its cell: the person's documents (projects and rebuild orders,
//! named as `files://documents/<path>`), its own data area (build folders) and the toolchain.
//! Nothing on the way to a named place may be a link – a link could make a build read a file
//! from elsewhere or write a package elsewhere.

use std::path::{Path, PathBuf};

/// The only area places are taken from.
pub const AREA: &str = "documents";
/// The folder of code projects below the documents (shared with the App-Builder).
pub const APPS: &str = "Apps";
/// The folder of rebuild orders below the documents.
pub const ORDERS: &str = "Werkstatt";

/// The service's places in the cell.
#[derive(Debug, Clone)]
pub struct Place {
    /// Where the cell binds the person's areas (`ULTAR_AREAS`, `/areas`).
    pub areas: PathBuf,
    /// The app's own data area (`ULTAR_APP_DATA`, `/data`): build folders, never sources.
    pub data: PathBuf,
    /// The Rust toolchain with the app SDK (`ULTAR_RUST`, `/app/rust`).
    pub rust: PathBuf,
    /// The program a test runs in (`ULTAR_CODEWERK_ZELLE`, `/app/ultar-codewerk-zelle`).
    pub cell: PathBuf,
}

fn decode(part: &str) -> Option<String> {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The folders of `files://documents/<a>/<b>…` (decoded), when every part is a plain name.
pub fn in_documents(place: &str) -> Option<Vec<String>> {
    let rest = place.strip_prefix("files://")?.strip_prefix(AREA)?;
    let rest = rest.strip_prefix('/')?;
    let mut parts = Vec::new();
    for raw in rest.split('/').filter(|p| !p.is_empty()) {
        let part = decode(raw)?;
        let plain = !part.is_empty()
            && part != "."
            && part != ".."
            && part.len() <= 255
            && !part.contains(['/', '\\', '\0'])
            && !part.chars().any(char::is_control);
        if !plain {
            return None;
        }
        parts.push(part);
    }
    (!parts.is_empty() && parts.len() <= 32).then_some(parts)
}

fn encode(part: &str) -> String {
    let mut out = String::with_capacity(part.len());
    for b in part.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl Place {
    /// The documents folder in the cell.
    pub fn documents(&self) -> PathBuf {
        self.areas.join(AREA)
    }

    /// The path `place` names, when nothing on the way from the documents is a link.
    pub fn path_of(&self, place: &str) -> Option<PathBuf> {
        let mut path = self.documents();
        for part in in_documents(place)? {
            path.push(part);
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if meta.file_type().is_symlink() {
                return None;
            }
        }
        Some(path)
    }

    /// The `files://documents/…` place of `path` (a path below the documents).
    pub fn place_of(&self, path: &Path) -> Option<String> {
        let rest = path.strip_prefix(self.documents()).ok()?;
        let parts: Option<Vec<String>> = rest
            .components()
            .map(|c| c.as_os_str().to_str().map(encode))
            .collect();
        Some(format!("files://{AREA}/{}", parts?.join("/")))
    }
}

/// A free folder below `parent` named after `word` (`word`, `word-2`, …).
pub fn free_folder(parent: &Path, word: &str) -> Option<PathBuf> {
    (1..1000)
        .map(|n| match n {
            1 => parent.join(word),
            _ => parent.join(format!("{word}-{n}")),
        })
        .find(|d| std::fs::symlink_metadata(d).is_err())
}

/// The word of an id from a name: lower-case latin letters and digits joined by `-`, starting
/// with a letter; `fallback` when the name has none (a name in Arabic script).
pub fn slug(name: &str, fallback: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let mut out: String = out.trim_matches('-').chars().take(40).collect();
    out = out.trim_end_matches('-').to_owned();
    if out.is_empty() {
        out = fallback.to_owned();
    }
    if !out.starts_with(|c: char| c.is_ascii_lowercase()) {
        out = format!("app-{out}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_plain_folders_of_the_documents() {
        assert_eq!(
            in_documents("files://documents/Apps/Meine%20App"),
            Some(vec!["Apps".into(), "Meine App".into()])
        );
        for bad in [
            "files://downloads/x",
            "files://documents/",
            "files://documents/../x",
            "files://documents/a/%2E%2E",
            "files://documents/a%2Fb",
            "/etc/passwd",
        ] {
            assert_eq!(in_documents(bad), None, "{bad}");
        }
    }

    #[test]
    fn slugs_are_words() {
        assert_eq!(slug("Meine Kasse 2", "app"), "meine-kasse-2");
        assert_eq!(slug("حسابات", "app"), "app");
        assert_eq!(slug("2024 Liste", "x"), "app-2024-liste");
    }
}
