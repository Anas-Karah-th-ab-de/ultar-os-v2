//! A quick look at an item without opening it (Space, as "DirectLook" in rustyfiles): a
//! picture made smaller, the start of a text, what an archive or a folder holds, or the
//! item's facts. Everything is read through [`Fs`] with fixed limits: a look never reads
//! more than [`TEXT_BYTES`] of a text or [`thumb::MAX_FILE`] of a picture, and an archive is
//! only listed (nothing is unpacked; a RAR is read by the helper without rights).

use crate::fs::archive_more::Listing;
use crate::fs::pictures::Pictures;
use crate::fs::{thumb, Fs, Kind, Loc};
use crate::model::{file_kind, FileKind};
use std::io::Read;
use std::rc::Rc;

/// Longest edge of a picture in the look, in device pixels.
pub const PICTURE_EDGE: u32 = 720;
/// Most bytes read of a text.
pub const TEXT_BYTES: usize = 16 * 1024;
/// Most lines shown of a text.
pub const TEXT_LINES: usize = 120;

/// A picture for the look: straight-alpha RGBA; cloning shares the pixels.
#[derive(Clone, Debug)]
pub struct Shot {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Pixels, rows top to bottom.
    pub rgba: Rc<[u8]>,
}

impl PartialEq for Shot {
    fn eq(&self, other: &Shot) -> bool {
        Rc::ptr_eq(&self.rgba, &other.rgba)
    }
}

impl Eq for Shot {}

/// What the look shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Glance {
    /// A picture.
    Picture(Shot),
    /// The start of a text; `more`: the text goes on.
    Text {
        /// The lines read.
        text: String,
        /// Cut at the limit.
        more: bool,
    },
    /// What an archive holds.
    Archive(Listing),
    /// What a folder holds.
    Folder {
        /// Folders in it.
        folders: usize,
        /// Other items in it.
        files: usize,
    },
    /// Only the facts (kind, size, date): nothing else can be shown.
    Facts,
}

/// The look at `loc`.
pub fn of(fs: &Fs, loc: &Loc) -> Glance {
    let Ok(entry) = fs.stat(loc) else {
        return Glance::Facts;
    };
    if entry.kind == Kind::Folder {
        return match fs.list(loc) {
            Ok(list) => {
                let folders = list.iter().filter(|e| e.kind == Kind::Folder).count();
                Glance::Folder {
                    folders,
                    files: list.len() - folders,
                }
            }
            Err(_) => Glance::Facts,
        };
    }
    if entry.kind != Kind::File {
        return Glance::Facts;
    }
    if thumb::is_picture_name(&entry.name) {
        if let Ok(p) = Pictures::default().at(fs, loc, PICTURE_EDGE) {
            return Glance::Picture(Shot {
                width: p.width,
                height: p.height,
                rgba: p.rgba.into(),
            });
        }
        return Glance::Facts;
    }
    if crate::fs::archive::format_of(&entry.name).is_some() {
        return crate::fs::archive_more::list(fs, loc)
            .map(Glance::Archive)
            .unwrap_or(Glance::Facts);
    }
    match file_kind(&entry) {
        FileKind::Plain | FileKind::Other | FileKind::Web => text(fs, loc).unwrap_or(Glance::Facts),
        _ => Glance::Facts,
    }
}

/// The start of a text file; `None` when it is not text (a NUL byte or not UTF-8).
fn text(fs: &Fs, loc: &Loc) -> Option<Glance> {
    let file = fs.open_read(loc).ok()?;
    let mut bytes = Vec::with_capacity(TEXT_BYTES);
    file.take(TEXT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let mut more = bytes.len() > TEXT_BYTES;
    bytes.truncate(TEXT_BYTES);
    text_of(&bytes, &mut more).map(|text| Glance::Text { text, more })
}

/// The text of `bytes` (a cut through the last character is dropped), at most
/// [`TEXT_LINES`] lines; `None` for binary data.
pub fn text_of(bytes: &[u8], more: &mut bool) -> Option<String> {
    if bytes.contains(&0) {
        return None;
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t,
        // a character cut at the limit: at most 3 bytes of it
        Err(e) if *more && e.error_len().is_none() && bytes.len() - e.valid_up_to() < 4 => {
            std::str::from_utf8(&bytes[..e.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    let mut lines = text.lines();
    let shown: Vec<&str> = lines.by_ref().take(TEXT_LINES).collect();
    if lines.next().is_some() {
        *more = true;
    }
    // control characters other than tabs are not drawn as text
    Some(
        shown
            .join("\n")
            .chars()
            .map(|c| {
                if c.is_control() && c != '\n' && c != '\t' {
                    '\u{FFFD}'
                } else {
                    c
                }
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_cut_by_lines_and_binary_is_refused() {
        let mut more = false;
        assert_eq!(text_of(b"a\nb", &mut more).as_deref(), Some("a\nb"));
        assert!(!more);
        assert_eq!(text_of(b"a\0b", &mut more), None);
        assert_eq!(text_of(&[0xC3, 0x28], &mut more), None);
        let long = "x\n".repeat(TEXT_LINES + 5);
        let shown = text_of(long.as_bytes(), &mut more).unwrap();
        assert_eq!(shown.lines().count(), TEXT_LINES);
        assert!(more);
        // "ü" cut in half at the limit
        let mut more = true;
        assert_eq!(text_of(&[b'a', 0xC3], &mut more).as_deref(), Some("a"));
        // an escape sequence is not drawn
        let mut more = false;
        assert_eq!(
            text_of(b"a\x1b[2Jb", &mut more).as_deref(),
            Some("a\u{FFFD}[2Jb")
        );
    }
}
