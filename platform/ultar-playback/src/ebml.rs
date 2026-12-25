//! The elements of a Matroska or WebM file (EBML): an id, a size, then the content or more
//! elements. The file is hostile input: a size is never trusted beyond the element around it,
//! nothing is read whole that is larger than its limit, and reading only moves forward.

use crate::avi::read_at;
use crate::source::{Reader, Source};
use crate::Effort;

/// Bytes read at once: the heads of many small elements come with one read.
const WINDOW: usize = 4096;

/// One element: where its content lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Element {
    pub(crate) id: u32,
    /// First byte of the content.
    pub(crate) from: u64,
    /// The byte behind it.
    pub(crate) to: u64,
    /// The file names no size (a live recording): the content ends where the parent does.
    pub(crate) open: bool,
}

/// Reads elements of a file, small pieces out of a window.
pub(crate) struct Ebml {
    reader: Reader,
    len: u64,
    window: Vec<u8>,
    at: u64,
    /// Every step is paid out of this; when it is spent, nothing more is read.
    effort: Option<Effort>,
}

impl Ebml {
    pub(crate) fn new(source: &Source) -> Ebml {
        Ebml {
            reader: source.reader(),
            len: source.len(),
            window: Vec::new(),
            at: 0,
            effort: None,
        }
    }

    /// Reads `source` as long as `effort` lasts.
    pub(crate) fn within(source: &Source, effort: &Effort) -> Ebml {
        Ebml {
            effort: Some(effort.clone()),
            ..Ebml::new(source)
        }
    }

    fn pay(&self, bytes: usize) -> bool {
        self.effort.as_ref().is_none_or(|e| e.read(bytes))
    }

    /// Pays for `bytes` bytes that were unpacked; `false`: they do not count any more.
    pub(crate) fn unpacked(&self, bytes: usize) -> bool {
        self.effort.as_ref().is_none_or(|e| e.unpacked(bytes))
    }

    /// Length of the file.
    pub(crate) fn len(&self) -> u64 {
        self.len
    }

    /// `n` bytes at `at` (at most [`WINDOW`]); fewer at the end of the file.
    fn peek(&mut self, at: u64, n: usize) -> &[u8] {
        let have = self.at + self.window.len() as u64;
        let wanted = (at + n as u64).min(self.len);
        if at < self.at || wanted > have {
            let size = usize::try_from(self.len.saturating_sub(at))
                .unwrap_or(WINDOW)
                .min(WINDOW);
            self.window.resize(size, 0);
            self.at = at;
            if !read_at(&mut self.reader, at, &mut self.window) {
                self.window.clear();
            }
        }
        let from = usize::try_from(at - self.at)
            .unwrap_or(usize::MAX)
            .min(self.window.len());
        &self.window[from..(from + n).min(self.window.len())]
    }

    /// The content of `e` whole, if it is at most `max` bytes.
    pub(crate) fn bytes(&mut self, e: &Element, max: usize) -> Option<Vec<u8>> {
        self.range(e.from, e.to, max)
    }

    /// The bytes from `from` to `to`, if they are at most `max`.
    pub(crate) fn range(&mut self, from: u64, to: u64, max: usize) -> Option<Vec<u8>> {
        let n = usize::try_from(to.checked_sub(from)?).ok()?;
        if n > max || !self.pay(n) {
            return None;
        }
        if n <= WINDOW {
            let got = self.peek(from, n);
            return (got.len() == n).then(|| got.to_vec());
        }
        let mut buf = vec![0; n];
        read_at(&mut self.reader, from, &mut buf).then_some(buf)
    }

    /// The first bytes of the content of `e` (at most `n`).
    pub(crate) fn head(&mut self, e: &Element, n: usize) -> &[u8] {
        let n = usize::try_from(e.to - e.from).unwrap_or(n).min(n);
        self.peek(e.from, n)
    }

    /// An unsigned number (`None`: longer than eight bytes).
    pub(crate) fn uint(&mut self, e: &Element) -> Option<u64> {
        let bytes = self.bytes(e, 8)?;
        Some(bytes.iter().fold(0, |n, b| (n << 8) | u64::from(*b)))
    }

    /// A short text without its padding.
    pub(crate) fn text(&mut self, e: &Element, max: usize) -> Option<String> {
        let bytes = self.bytes(e, max)?;
        let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
        Some(String::from_utf8_lossy(&bytes[..end]).into_owned())
    }

    /// The element at `at` inside something that ends at `end`.
    pub(crate) fn element(&mut self, at: u64, end: u64) -> Option<Element> {
        let end = end.min(self.len);
        if at >= end || !self.pay(0) {
            return None;
        }
        let head = self.peek(at, 12);
        let (id, id_len) = id(head)?;
        let (size, size_len) = vint(head.get(id_len..)?)?;
        let from = at + (id_len + size_len) as u64;
        if from > end {
            return None;
        }
        let to = size.and_then(|s| from.checked_add(s)).unwrap_or(end);
        Some(Element {
            id,
            from,
            to: to.min(end),
            open: size.is_none(),
        })
    }

    /// The elements inside `parent`, at most `max`.
    pub(crate) fn children(&mut self, parent: &Element, max: usize) -> Vec<Element> {
        let mut out = Vec::new();
        let mut at = parent.from;
        while let Some(e) = self.element(at, parent.to).filter(|_| out.len() < max) {
            at = e.to;
            out.push(e);
        }
        out
    }
}

/// An element's id (1–4 bytes, its length marker kept) and how long it is.
fn id(b: &[u8]) -> Option<(u32, usize)> {
    let first = *b.first()?;
    let n = first.leading_zeros() as usize + 1;
    let bytes = b.get(..n).filter(|_| n <= 4)?;
    let id = bytes.iter().fold(0u32, |v, b| (v << 8) | u32::from(*b));
    Some((id, n))
}

/// A number with its length in front (1–8 bytes) and how long it is; all ones say "unknown"
/// (`None` inside).
pub(crate) fn vint(b: &[u8]) -> Option<(Option<u64>, usize)> {
    let first = *b.first()?;
    let n = first.leading_zeros() as usize + 1;
    let bytes = b.get(..n).filter(|_| n <= 8)?;
    let start = u64::from(first) & ((1u64 << (8 - n)) - 1);
    let value = bytes[1..]
        .iter()
        .fold(start, |v, b| (v << 8) | u64::from(*b));
    let unknown = value == (1u64 << (7 * n)) - 1;
    Some(((!unknown).then_some(value), n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_ids_with_their_length_in_front() {
        assert_eq!(vint(&[0x81]), Some((Some(1), 1)));
        assert_eq!(vint(&[0x40, 0x02]), Some((Some(2), 2)));
        assert_eq!(vint(&[0xFF]), Some((None, 1)), "unknown");
        let eight = [0x01, 0, 0, 0, 0, 0, 1, 0];
        assert_eq!(vint(&eight), Some((Some(256), 8)));
        assert_eq!(vint(&[0x40]), None, "cut");
        assert_eq!(vint(&[0]), None);
        assert_eq!(id(&[0x1A, 0x45, 0xDF, 0xA3]), Some((0x1A45_DFA3, 4)));
        assert_eq!(id(&[0x08, 0, 0, 0, 0]), None, "ids have at most four bytes");
    }
}
