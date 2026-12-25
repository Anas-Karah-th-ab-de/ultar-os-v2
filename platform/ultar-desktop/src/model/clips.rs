//! The clipboard's history (OFFEN-PLAN 11.14, draft board *ClipboardHistory*): what was copied
//! last, newest first, for Super+V. It lives in the memory of the shell of the person in front
//! and goes with it (sign-out, another person). Only a text the person pinned is kept beside the
//! shell (`<state>/<person>/clips.json`) and is there again after a restart.
//!
//! A password never gets here: the compositor does not give a confidential copy out. With
//! `privacy.clipboard_history` off nothing is taken in, and what was there – pinned or not – is gone.

use std::path::Path;
use std::sync::Arc;
use ultar_surface::proto::{CLIP_IMAGE_MIME, CLIP_TEXT_MIME};

/// Most entries kept; the oldest that is not pinned goes first.
pub const MAX_CLIPS: usize = 25;
/// Most pinned entries.
pub const MAX_PINNED: usize = 10;
/// Most bytes of all entries together.
pub const MAX_BYTES: usize = 16 * 1024 * 1024;
/// Characters of a text's line in the list.
const PREVIEW: usize = 160;
/// The person's pinned texts beside the shell.
const FILE: &str = "clips.json";
/// The setting.
pub const SETTING: &str = "privacy.clipboard_history";

/// What was copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// A text.
    Text(Arc<str>),
    /// A picture (PNG) with its width and height, as its head says. It is not opened here:
    /// the shell reads no pictures of apps.
    Picture(Arc<[u8]>, (u32, u32)),
}

impl Content {
    /// A copy in one of the two types that are kept; `None`: nothing to keep.
    pub fn of(mime: &str, data: Vec<u8>) -> Option<Content> {
        match mime {
            CLIP_TEXT_MIME => {
                let text = String::from_utf8(data).ok()?;
                (!text.trim().is_empty()).then(|| Content::Text(text.into()))
            }
            CLIP_IMAGE_MIME => {
                let size = png_size(&data)?;
                Some(Content::Picture(data.into(), size))
            }
            _ => None,
        }
    }

    /// The type and the bytes for the clipboard.
    pub fn offer(&self) -> (&'static str, Arc<[u8]>) {
        match self {
            Content::Text(text) => (CLIP_TEXT_MIME, Arc::from(text.as_bytes())),
            Content::Picture(png, _) => (CLIP_IMAGE_MIME, png.clone()),
        }
    }

    fn bytes(&self) -> usize {
        match self {
            Content::Text(text) => text.len(),
            Content::Picture(png, _) => png.len(),
        }
    }

    /// The line of the list: a text without its line ends and gaps; `None` for a picture.
    pub fn preview(&self) -> Option<String> {
        let Content::Text(text) = self else {
            return None;
        };
        let mut line = String::new();
        for word in text.split_whitespace() {
            if !line.is_empty() {
                line.push(' ');
            }
            line.extend(word.chars().take(PREVIEW));
            if line.chars().count() >= PREVIEW {
                break;
            }
        }
        Some(line.chars().take(PREVIEW).collect())
    }
}

/// Width and height from the head of a PNG; `None`: it is none.
fn png_size(data: &[u8]) -> Option<(u32, u32)> {
    let head = data.get(..24)?;
    if !head.starts_with(b"\x89PNG\r\n\x1a\n") || &head[12..16] != b"IHDR" {
        return None;
    }
    let at = |i: usize| Some(u32::from_be_bytes(head.get(i..i + 4)?.try_into().ok()?));
    let size = (at(16)?, at(20)?);
    (size.0 > 0 && size.1 > 0).then_some(size)
}

/// One entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    /// Its number (never used twice by one shell).
    pub id: u32,
    /// What was copied.
    pub content: Content,
    /// When, on the shell's clock (ms); 0: before this shell started.
    pub at_ms: u64,
    /// It stays until the person takes the pin away.
    pub pinned: bool,
}

/// The history, newest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clips {
    /// `privacy.clipboard_history`.
    pub on: bool,
    list: Vec<Clip>,
    next: u32,
    /// The entry that is what the clipboard holds.
    current: Option<u32>,
}

impl Default for Clips {
    fn default() -> Clips {
        Clips {
            on: true,
            list: Vec::new(),
            next: 1,
            current: None,
        }
    }
}

impl Clips {
    /// The entries, pinned ones first, each part newest first.
    pub fn list(&self) -> impl Iterator<Item = &Clip> {
        let part = |pinned: bool| self.list.iter().filter(move |c| c.pinned == pinned);
        part(true).chain(part(false))
    }

    /// Nothing is there.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Something that "Clear" would take is there.
    pub fn clearable(&self) -> bool {
        self.list.iter().any(|c| !c.pinned)
    }

    /// The entry `id`.
    pub fn get(&self, id: u32) -> Option<&Clip> {
        self.list.iter().find(|c| c.id == id)
    }

    /// The entry the clipboard holds: it stays there when its program is gone. `None`: a password
    /// was copied since, something that is not kept, or the person forgot the entry.
    pub fn on_clipboard(&self) -> Option<&Clip> {
        self.get(self.current?)
    }

    /// Something else is copied: what the clipboard holds is no entry (until it is taken in).
    pub fn copied_anew(&mut self) {
        self.current = None;
    }

    /// Takes a copy in: the same content once, at the top, with its pin.
    pub fn add(&mut self, content: Content, at_ms: u64) {
        if !self.on || content.bytes() > MAX_BYTES {
            return;
        }
        let again = self.list.iter().position(|c| c.content == content);
        let mut clip = match again {
            Some(i) => self.list.remove(i),
            None => {
                let id = self.next;
                self.next = self.next.wrapping_add(1).max(1);
                Clip {
                    id,
                    content,
                    at_ms,
                    pinned: false,
                }
            }
        };
        clip.at_ms = at_ms;
        self.current = Some(clip.id);
        self.list.insert(0, clip);
        self.trim();
    }

    /// Keeps the bounds: the oldest entries that are not pinned go, never the newest.
    fn trim(&mut self) {
        loop {
            let bytes: usize = self.list.iter().map(|c| c.content.bytes()).sum();
            if self.list.len() <= MAX_CLIPS && bytes <= MAX_BYTES {
                return;
            }
            let oldest = self.list.iter().skip(1).rposition(|c| !c.pinned);
            let Some(i) = oldest else {
                return;
            };
            self.list.remove(i + 1);
        }
    }

    /// Pins an entry or takes its pin away; `false`: there is no such entry, or no more can be
    /// pinned.
    pub fn pin(&mut self, id: u32, on: bool) -> bool {
        let pinned = self.list.iter().filter(|c| c.pinned).count();
        let Some(clip) = self.list.iter_mut().find(|c| c.id == id) else {
            return false;
        };
        if on && !clip.pinned && pinned >= MAX_PINNED {
            return false;
        }
        clip.pinned = on;
        true
    }

    /// Forgets one entry.
    pub fn remove(&mut self, id: u32) {
        self.list.retain(|c| c.id != id);
    }

    /// Forgets everything that is not pinned.
    pub fn clear(&mut self) {
        self.list.retain(|c| c.pinned);
    }

    /// `privacy.clipboard_history` changed: off forgets everything, the pinned entries too.
    pub fn switch(&mut self, on: bool) {
        self.on = on;
        if !on {
            self.list.clear();
        }
    }
}

/// Reads the person's pinned texts (an unreadable file leaves nothing).
pub fn load(dir: Option<&Path>, user: &str) -> Clips {
    let mut clips = Clips::default();
    let file = super::history::person_file(dir, user, FILE);
    let kept = file.and_then(|f| std::fs::read_to_string(f).ok());
    let texts: Vec<String> = kept
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    for text in texts.into_iter().take(MAX_PINNED).rev() {
        if let Some(content) = Content::of(CLIP_TEXT_MIME, text.into_bytes()) {
            clips.add(content, 0);
            let id = clips.list[0].id;
            clips.pin(id, true);
        }
    }
    clips.copied_anew();
    clips
}

/// Keeps the person's pinned texts beside the shell, or removes the file when there are none.
/// `false`: it could not be written.
pub fn save(clips: &Clips, dir: Option<&Path>, user: &str) -> bool {
    let Some(file) = super::history::person_file(dir, user, FILE) else {
        return false;
    };
    let texts: Vec<&str> = (clips.list().filter(|c| c.pinned))
        .filter_map(|c| match &c.content {
            Content::Text(text) => Some(&**text),
            Content::Picture(..) => None,
        })
        .collect();
    if texts.is_empty() {
        return match std::fs::remove_file(&file) {
            Ok(()) => true,
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        };
    }
    let json = serde_json::to_string(&texts).unwrap_or_default();
    super::history::write_atomic(&file, json)
}

#[cfg(test)]
#[path = "clips_tests.rs"]
mod tests;
