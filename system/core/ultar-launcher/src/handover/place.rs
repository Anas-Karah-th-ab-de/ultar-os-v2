//! Where a handed-over file lies: a file of the person's areas or one on a drive (moved out of
//! `handover.rs`).

use super::*;

/// A file of one of the person's areas: the area and the names below it – or a file on a
/// drive (a stick, a card, the disk of another system): then `area` is the drive's folder
/// below the drives root and the file is only ever handed over for reading.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    pub(super) area: String,
    pub(super) folders: Vec<String>,
    pub(super) name: String,
    /// On a drive below the drives root, not in an area.
    pub(super) drive: bool,
}

pub(super) fn part_ok(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0'])
}

pub(super) fn percent_decode(part: &str) -> Option<String> {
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

pub(super) fn percent_encode(part: &str) -> String {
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
    /// The file `text` names: a `files://<area>/<path>` URI, `/areas/<area>/<path>` (what
    /// an app sees) or a path below `areas_root` (what the device's services see). `None`
    /// for anything else – an unknown area, the trash, `..`, a folder's trailing slash.
    pub fn parse(text: &str, areas_root: &Path) -> Option<Self> {
        if text.len() > MAX_PLACE || text.chars().any(char::is_control) {
            return None;
        }
        let (rest, encoded) = match text.strip_prefix("files://") {
            Some(rest) => (rest, true),
            None => {
                let root = areas_root.to_str()?.trim_end_matches('/');
                let below = text.strip_prefix("/areas").or(text.strip_prefix(root))?;
                (below.strip_prefix('/')?, false)
            }
        };
        let mut names = Vec::new();
        for raw in rest.split('/') {
            let name = if encoded {
                percent_decode(raw)?
            } else {
                raw.to_owned()
            };
            if !part_ok(&name) || names.len() > MAX_DEPTH {
                return None;
            }
            names.push(name);
        }
        let name = names.pop()?;
        let mut names = names.into_iter();
        let area = names.next()?;
        let known = areas::KNOWN.contains(&area.as_str()) && area != "trash";
        known.then(|| Self {
            area,
            folders: names.collect(),
            name,
            drive: false,
        })
    }

    /// The file `text` names on a drive: a path below `drives_root` (what the Files window
    /// answers for a drive), at least the drive's folder and a name, without `.`, `..`,
    /// empty names or a trailing slash. `None` for anything else.
    pub fn parse_drive(text: &str, drives_root: &Path) -> Option<Self> {
        if text.len() > MAX_PLACE || text.chars().any(char::is_control) {
            return None;
        }
        let root = drives_root.to_str()?.trim_end_matches('/');
        if root.is_empty() {
            return None;
        }
        let rest = text.strip_prefix(root)?.strip_prefix('/')?;
        let mut names = Vec::new();
        for name in rest.split('/') {
            if !part_ok(name) || names.len() > MAX_DEPTH {
                return None;
            }
            names.push(name.to_owned());
        }
        let name = names.pop()?;
        let mut names = names.into_iter();
        let drive = names.next()?;
        Some(Self {
            area: drive,
            folders: names.collect(),
            name,
            drive: true,
        })
    }

    /// Whether the file lies on a drive (handed over for reading only).
    pub fn on_drive(&self) -> bool {
        self.drive
    }

    /// The file's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The area it lies in (the drive's folder for a file on a drive).
    pub fn area(&self) -> &str {
        &self.area
    }

    /// The folders between the area's top and the item.
    pub fn folders(&self) -> &[String] {
        &self.folders
    }
}
