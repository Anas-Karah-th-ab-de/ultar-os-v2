//! The binary part of a physical volume: its label and where the group's text lies.

use alloc::string::String;
use alloc::vec::Vec;

/// Bytes of a sector as LVM counts.
pub const SECTOR: u64 = 512;
/// The label lies in one of the first four sectors.
pub const LABEL_SECTORS: usize = 4;
const MDA_MAGIC: &[u8; 16] = b" LVM2 x[5A%r0N*>";

fn le64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// What the label of a physical volume says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// The volume's identifier as the group's text writes it (with dashes).
    pub id: String,
    /// Byte offset and size of the first metadata area, from the start of the volume.
    pub metadata: (u64, u64),
}

/// `abcdef0123…` (32 characters) as LVM prints it: groups of 6-4-4-4-4-4-6.
fn dashed(raw: &[u8]) -> String {
    let mut out = String::new();
    let mut at = 0;
    for len in [6, 4, 4, 4, 4, 4, 6] {
        if at > 0 {
            out.push('-');
        }
        out.extend(raw[at..at + len].iter().map(|&b| char::from(b)));
        at += len;
    }
    out
}

/// Reads the label out of the first [`LABEL_SECTORS`] sectors of a partition; `None`: no LVM2
/// physical volume.
pub fn label(first_sectors: &[u8]) -> Option<Label> {
    let sector = first_sectors.chunks_exact(SECTOR as usize).take(LABEL_SECTORS).find(|s| &s[..8] == b"LABELONE" && &s[24..32] == b"LVM2 001")?;
    let header = u32::from_le_bytes(sector.get(20..24)?.try_into().ok()?) as usize;
    let id = dashed(sector.get(header..header + 32)?);
    // after identifier and size: the data areas, a pair of zeroes, the metadata areas
    let mut at = header + 40;
    while le64(sector, at)? != 0 {
        at += 16;
    }
    at += 16;
    let metadata = (le64(sector, at)?, le64(sector, at + 8)?);
    (metadata.0 != 0 && metadata.1 >= 2 * SECTOR).then_some(Label { id, metadata })
}

/// Where the current text lies inside a metadata area: byte offset from the start of the area
/// and length. Read from the area's first sector.
pub fn text_place(area_head: &[u8]) -> Option<(u64, u64)> {
    if area_head.get(4..20)? != MDA_MAGIC {
        return None;
    }
    let (offset, size) = (le64(area_head, 40)?, le64(area_head, 48)?);
    (offset >= SECTOR && size > 0).then_some((offset, size))
}

/// The text out of the whole metadata area (`area`, as large as the label says). The area is a
/// ring: a text that reaches its end goes on behind the first sector.
pub fn text(area: &[u8]) -> Option<String> {
    let (offset, size) = text_place(area)?;
    let (offset, size, len) = (offset as usize, size as usize, area.len());
    if offset >= len || size > len - SECTOR as usize {
        return None;
    }
    let mut bytes: Vec<u8> = Vec::new();
    bytes.try_reserve(size).ok()?;
    let first = size.min(len - offset);
    bytes.extend_from_slice(&area[offset..offset + first]);
    bytes.extend_from_slice(&area[SECTOR as usize..SECTOR as usize + (size - first)]);
    while bytes.last() == Some(&0) {
        bytes.pop();
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(text: &[u8], text_at: usize) -> Vec<u8> {
        let mut v = vec![0u8; 1024 * 1024];
        let s = &mut v[512..1024];
        s[..8].copy_from_slice(b"LABELONE");
        s[8..16].copy_from_slice(&1u64.to_le_bytes());
        s[20..24].copy_from_slice(&32u32.to_le_bytes());
        s[24..32].copy_from_slice(b"LVM2 001");
        s[32..64].copy_from_slice(b"abcdef0123456789ABCDEFGHIJKLMNOP");
        s[64..72].copy_from_slice(&(1u64 << 30).to_le_bytes());
        s[72..80].copy_from_slice(&(1u64 << 20).to_le_bytes()); // data area: offset 1 MiB
        s[104..112].copy_from_slice(&4096u64.to_le_bytes()); // metadata area: offset
        s[112..120].copy_from_slice(&(1020u64 * 1024).to_le_bytes()); // and size
        let area = &mut v[4096..];
        area[4..20].copy_from_slice(MDA_MAGIC);
        area[40..48].copy_from_slice(&(text_at as u64).to_le_bytes());
        area[48..56].copy_from_slice(&(text.len() as u64).to_le_bytes());
        let len = 1020 * 1024;
        for (i, &b) in text.iter().enumerate() {
            let mut at = text_at + i;
            if at >= len {
                at = at - len + 512;
            }
            area[at] = b;
        }
        v
    }

    #[test]
    fn the_label_names_the_volume_and_its_metadata_area() {
        let v = volume(b"vg {\n}\n", 512);
        let l = label(&v[..2048]).unwrap();
        assert_eq!(l.id, "abcdef-0123-4567-89AB-CDEF-GHIJ-KLMNOP");
        assert_eq!(l.metadata, (4096, 1020 * 1024));
        assert_eq!(label(&vec![0u8; 2048]), None);
    }

    #[test]
    fn the_text_is_read_also_where_it_wraps_around_the_end_of_the_area() {
        let words = b"vg {\nseqno = 7\n}\n";
        let v = volume(words, 512);
        let l = label(&v[..2048]).unwrap();
        let area = &v[l.metadata.0 as usize..(l.metadata.0 + l.metadata.1) as usize];
        assert_eq!(text(area).unwrap().as_bytes(), words);
        let v = volume(words, 1020 * 1024 - 5);
        let area = &v[4096..4096 + 1020 * 1024];
        assert_eq!(text(area).unwrap().as_bytes(), words);
        assert_eq!(text(&vec![0u8; 4096]), None);
    }
}
