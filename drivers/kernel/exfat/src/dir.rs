//! Directory entries: a file or folder is a set of 32-byte entries (file, stream, name parts).

use alloc::string::String;
use alloc::vec::Vec;

/// A file or folder of the volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Its name (empty for the root).
    pub name: String,
    /// A folder.
    pub dir: bool,
    /// Its length in bytes.
    pub size: u64,
    /// How much of that was really written (the rest reads as zeros).
    pub valid: u64,
    /// Read-only, hidden or system (the attribute bits 0, 1, 2).
    pub attributes: u16,
    /// Last change as exFAT stores it (packed date and time, local time of the writer).
    pub modified: u32,
    pub(crate) first: u32,
    pub(crate) contiguous: bool,
}

impl Node {
    pub(crate) fn folder(first: u32) -> Node {
        Node {
            name: String::new(),
            dir: true,
            size: 0,
            valid: 0,
            attributes: 0x10,
            modified: 0,
            first,
            contiguous: false,
        }
    }

    /// Last change as (year, month, day, hour, minute, second).
    pub fn modified_parts(&self) -> (u16, u8, u8, u8, u8, u8) {
        let t = self.modified;
        (
            1980 + (t >> 25) as u16,
            ((t >> 21) & 15) as u8,
            ((t >> 16) & 31) as u8,
            ((t >> 11) & 31) as u8,
            ((t >> 5) & 63) as u8,
            ((t & 31) * 2) as u8,
        )
    }
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn le64(b: &[u8], at: usize) -> u64 {
    u64::from(le32(b, at)) | u64::from(le32(b, at + 4)) << 32
}

/// UTF-16 units as text; a name with `/`, a control character or a broken pair is refused
/// (it could not be reached through a path anyway).
fn text(units: &[u16]) -> Option<String> {
    let name: String = char::decode_utf16(units.iter().copied())
        .collect::<Result<_, _>>()
        .ok()?;
    let fine = !name.is_empty()
        && name != "."
        && name != ".."
        && !name
            .chars()
            .any(|c| c == '/' || c == '\0' || c.is_control());
    fine.then_some(name)
}

/// Whether two names are the same file to exFAT (case does not count).
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a.chars()
        .flat_map(char::to_lowercase)
        .eq(b.chars().flat_map(char::to_lowercase))
}

/// One file set starting at `set[0]` (a file entry) with `count` secondary entries.
fn node(set: &[u8], count: usize, valid: &impl Fn(u32) -> bool) -> Option<Node> {
    let stream = &set[32..64];
    if stream[0] != 0xC0 || count < 2 {
        return None;
    }
    let length = usize::from(stream[3]);
    let mut units = Vec::with_capacity(length);
    for part in set[64..].chunks_exact(32).take(count - 1) {
        if part[0] != 0xC1 {
            return None;
        }
        units.extend(part[2..32].chunks_exact(2).map(|u| le16(u, 0)));
    }
    if length == 0 || length > units.len() {
        return None;
    }
    let attributes = le16(set, 4);
    let (first, size) = (le32(stream, 20), le64(stream, 24));
    let dir = attributes & 0x10 != 0;
    // an empty file has no cluster; everything else must start inside the volume
    if (size > 0 || dir) && !valid(first) {
        return None;
    }
    Some(Node {
        name: text(&units[..length])?,
        dir,
        size,
        valid: le64(stream, 8).min(size),
        attributes,
        modified: le32(set, 12),
        first,
        contiguous: stream[1] & 2 != 0,
    })
}

/// The entries of a folder's bytes and the volume label found among them. Unused entries
/// (deleted files) and sets that contradict themselves are skipped.
pub(crate) fn parse(raw: &[u8], valid: impl Fn(u32) -> bool) -> (Vec<Node>, Option<String>) {
    let (mut nodes, mut label) = (Vec::new(), None);
    let mut at = 0;
    while at + 32 <= raw.len() && nodes.len() < crate::MAX_ENTRIES {
        let entry = &raw[at..at + 32];
        at += 32;
        match entry[0] {
            0x00 => break,
            0x83 => {
                let n = usize::from(entry[1]).min(11);
                let units: Vec<u16> = entry[2..2 + n * 2]
                    .chunks_exact(2)
                    .map(|u| le16(u, 0))
                    .collect();
                label = text(&units).or(label);
            }
            0x85 => {
                let count = usize::from(entry[1]);
                let end = at + count * 32;
                if count < 2 || end > raw.len() {
                    continue;
                }
                if let Some(node) = node(&raw[at - 32..end], count, &valid) {
                    nodes.push(node);
                }
                at = end;
            }
            _ => {}
        }
    }
    (nodes, label)
}
