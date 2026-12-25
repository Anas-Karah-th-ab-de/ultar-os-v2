//! Where PDF documents live: the cell binds each granted place of the user at
//! `/areas/<name>`; a `files://<area>/<path>` URI names a file below one of them, and its
//! `#page=N` (or `?page=N`) suffix names the page to open. Nothing outside the areas is
//! reachable (no `..`, no absolute parts). The recent files are a small list in `app:data`.

use std::path::{Path, PathBuf};

/// Longest URI taken.
pub const MAX_URI: usize = 4096;
/// Recent files kept.
pub const MAX_RECENT: usize = 16;
/// File name of the recent list below the data directory.
const RECENT_FILE: &str = "recents.txt";

/// Why a file could not be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// The system refused (permission, read-only place).
    Denied,
    /// The file or its folder does not exist.
    Missing,
    /// Any other input/output error.
    Io,
}

impl ReadError {
    /// The message key of the reason.
    pub fn key(self) -> &'static str {
        match self {
            ReadError::Denied => "pdf.error.denied",
            ReadError::Missing => "pdf.error.missing",
            ReadError::Io => "pdf.error.io",
        }
    }

    pub fn of(e: &std::io::Error) -> ReadError {
        match e.kind() {
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
                ReadError::Denied
            }
            std::io::ErrorKind::NotFound => ReadError::Missing,
            _ => ReadError::Io,
        }
    }
}

/// The path of the file a `files://` URI names below `areas`; `None` for anything else.
pub fn path_of(uri: &str, areas: &Path) -> Option<PathBuf> {
    if uri.len() > MAX_URI || uri.chars().any(char::is_control) {
        return None;
    }
    let rest = uri.strip_prefix("files://")?;
    let rest = rest.split(['#', '?']).next().unwrap_or("");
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
    // an area and at least one name in it
    (parts >= 2).then_some(path)
}

/// The (0-based) page a `#page=N` / `?page=N` suffix names; 0 when absent.
pub fn page_of(uri: &str) -> usize {
    for part in uri.split(['#', '?']).skip(1) {
        for kv in part.split('&') {
            if let Some(v) = kv.strip_prefix("page=") {
                if let Ok(n) = ultar_i18n::numbers::to_western_digits(v.trim()).parse::<usize>() {
                    return n.saturating_sub(1);
                }
            }
        }
    }
    0
}

/// The URI without its `#page=N` / `?page=N` suffix.
pub fn without_page(uri: &str) -> &str {
    uri.split(['#', '?']).next().unwrap_or(uri)
}

/// A percent-decoded name (the file name shown in titles and lists); undecodable text stays.
pub fn decode_name(raw: &str) -> String {
    let name = without_page(raw);
    let name = name.rsplit('/').next().unwrap_or(name);
    decode(name).unwrap_or_else(|| name.to_owned())
}

/// Percent-encodes a path part (everything but letters, digits and `-._~`).
fn encode(part: &str) -> String {
    let mut out = String::with_capacity(part.len());
    for b in part.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The `files://` URI for what the person typed in the open dialog: a URI stays as it is, a
/// path (`documents/a.pdf`, `/areas/documents/a.pdf`, or with Arabic digits) is made one.
/// `None` for an empty entry.
pub fn uri_of_entry(entry: &str) -> Option<String> {
    let entry = entry.trim();
    if entry.starts_with("files://") {
        return Some(entry.to_owned());
    }
    // a typed `#page=N` stays a page suffix
    let (path, suffix) = match entry.find(['#', '?']) {
        Some(i) => entry.split_at(i),
        None => (entry, ""),
    };
    let path = path.strip_prefix("/areas/").unwrap_or(path);
    let parts: Vec<String> = path
        .trim_start_matches('/')
        .split('/')
        .filter(|p| !p.is_empty())
        .map(encode)
        .collect();
    (!parts.is_empty()).then(|| format!("files://{}{suffix}", parts.join("/")))
}

/// The recent files (URIs or paths), newest first.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Recents {
    pub entries: Vec<String>,
    /// The person wants no such list (`privacy.file_history`).
    off: bool,
}

/// Whether the app launcher said that opened files are not remembered (`privacy.file_history`).
fn history_off() -> bool {
    std::env::var("ULTAR_FILE_HISTORY").is_ok_and(|word| word == "off")
}

impl Recents {
    /// Reads the saved list below `data` (missing or broken → empty).
    pub fn load(data: &Path) -> Recents {
        Recents::load_as(data, history_off())
    }

    /// The same; `off`: there is no list, and the one kept before is deleted.
    fn load_as(data: &Path, off: bool) -> Recents {
        let file = data.join(RECENT_FILE);
        if off {
            let _ = std::fs::remove_file(file);
            return Recents {
                off,
                ..Recents::default()
            };
        }
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let entries = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(MAX_RECENT)
            .map(str::to_owned)
            .collect();
        Recents { entries, off }
    }

    /// Remembers `entry` at the front, without duplicates, at most [`MAX_RECENT`].
    pub fn push(&mut self, entry: &str) {
        if entry.trim().is_empty() {
            return;
        }
        self.entries.retain(|e| e != entry);
        self.entries.insert(0, entry.to_owned());
        self.entries.truncate(MAX_RECENT);
    }

    /// Remembers `entry` in the list below `data` and shows the list as it is then: another
    /// window (a process of its own, OFFEN-PLAN 2.7) may have added files since it was read.
    pub fn remember(&mut self, data: &Path, entry: &str) {
        if self.off {
            return;
        }
        // one window after the other; without locks the last one wins, as before
        let turn = std::fs::File::create(data.join(".recents.lock"));
        let _turn = turn.inspect(|f| drop(f.lock()));
        let kept = Recents::load_as(data, false);
        if !kept.entries.is_empty() {
            *self = kept;
        }
        self.push(entry);
        let file = data.join(RECENT_FILE);
        let text = self.entries.join("\n") + "\n";
        let _ = ultar_office::write_atomic(&file.to_string_lossy(), text.as_bytes());
    }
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
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_files_uri_is_a_path_below_the_areas() {
        let a = Path::new("/areas");
        assert_eq!(
            path_of(
                "files://documents/%D9%85%D9%84%D8%A7%D8%AD%D8%B8%D8%A7%D8%AA.pdf",
                a
            ),
            Some(PathBuf::from("/areas/documents/ملاحظات.pdf"))
        );
        assert_eq!(path_of("files://documents/../x.pdf", a), None);
        assert_eq!(path_of("files://documents", a), None);
        assert_eq!(path_of("file:///etc/passwd", a), None);
    }

    #[test]
    fn the_page_fragment_names_the_page() {
        assert_eq!(page_of("files://documents/a.pdf#page=3"), 2);
        assert_eq!(page_of("files://documents/a.pdf?page=1"), 0);
        assert_eq!(page_of("files://documents/a.pdf"), 0);
        assert_eq!(page_of("files://documents/a.pdf#page=none"), 0);
    }

    #[test]
    fn typed_paths_become_uris_and_names_are_decoded() {
        assert_eq!(
            uri_of_entry("files://documents/a.pdf#page=2").as_deref(),
            Some("files://documents/a.pdf#page=2")
        );
        assert_eq!(
            uri_of_entry(" documents/ملف 1.pdf ").as_deref(),
            Some("files://documents/%D9%85%D9%84%D9%81%201.pdf")
        );
        assert_eq!(
            uri_of_entry("/areas/downloads/x.pdf").as_deref(),
            Some("files://downloads/x.pdf")
        );
        assert_eq!(uri_of_entry("   "), None);
        assert_eq!(uri_of_entry("/"), None);
        // a typed page suffix stays one, in any digits
        let typed = uri_of_entry("documents/a.pdf#page=٣").unwrap_or_default();
        assert_eq!(typed, "files://documents/a.pdf#page=٣");
        assert_eq!(page_of(&typed), 2);
        // what comes out opens below the areas, and the traversal stays out
        let a = Path::new("/areas");
        let uri = uri_of_entry("documents/ملف 1.pdf").unwrap_or_default();
        assert_eq!(
            path_of(&uri, a),
            Some(PathBuf::from("/areas/documents/ملف 1.pdf"))
        );
        let up = uri_of_entry("documents/../../etc/passwd").unwrap_or_default();
        assert_eq!(path_of(&up, a), None);
        assert_eq!(
            decode_name("files://documents/%D9%85%D9%84%D9%81.pdf#page=3"),
            "ملف.pdf"
        );
        assert_eq!(without_page("files://d/a.pdf?page=2"), "files://d/a.pdf");
    }

    #[test]
    fn recents_roundtrip_and_dedupe() {
        let d = std::env::temp_dir().join(format!("ultar-pdf-recents-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut r = Recents::load(&d);
        assert!(r.entries.is_empty());
        r.push("files://documents/a.pdf");
        r.push("files://documents/b.pdf");
        r.push("files://documents/a.pdf");
        assert_eq!(
            r.entries,
            vec!["files://documents/a.pdf", "files://documents/b.pdf"]
        );
        r.remember(&d, "files://documents/c.pdf");
        assert_eq!(r.entries.len(), 3);
        assert_eq!(Recents::load(&d).entries, r.entries);
        // the person wants no list: the one kept before goes, and nothing new comes into it
        let mut none = Recents::load_as(&d, true);
        none.remember(&d, "files://documents/d.pdf");
        assert!(none.entries.is_empty() && !d.join(RECENT_FILE).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn two_windows_keep_each_others_recent_files() {
        let d = std::env::temp_dir().join(format!("ultar-pdf-recents-two-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut windows = [Recents::load(&d), Recents::load(&d)];
        windows[0].remember(&d, "files://documents/a.pdf");
        windows[1].remember(&d, "files://documents/b.pdf");
        windows[0].remember(&d, "files://documents/c.pdf");
        let all = ["c", "b", "a"].map(|n| format!("files://documents/{n}.pdf"));
        assert_eq!(windows[0].entries, all);
        assert_eq!(Recents::load(&d).entries, all);
        // many at once: every one arrives, nothing is written half
        std::thread::scope(|s| {
            for n in 0..6 {
                let d = &d;
                s.spawn(move || Recents::load(d).remember(d, &format!("files://desktop/{n}.pdf")));
            }
        });
        let kept = Recents::load(&d).entries;
        assert_eq!(kept.len(), 9.min(MAX_RECENT));
        assert!(kept.iter().all(|e| e.starts_with("files://")), "{kept:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
