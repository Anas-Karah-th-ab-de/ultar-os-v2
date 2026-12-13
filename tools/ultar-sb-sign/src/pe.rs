//! The Authenticode image digest of a PE/COFF file (Microsoft "Windows Authenticode Portable
//! Executable Signature Format", "Calculating the PE Image Hash") and attaching the signature
//! as the certificate table (data directory 4, `WIN_CERTIFICATE`, revision 2.0, type PKCS#7).

use sha2::{Digest, Sha256};
use std::fmt;

/// Why an image is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeError {
    /// Not a PE/COFF image, or a header field points outside the file.
    Format(&'static str),
    /// The image already carries a certificate table (signed images are not signed again).
    AlreadySigned,
    /// There is data behind the last section (for example a start-image trailer): Authenticode
    /// comes first (`tools/release/vps/authenticode.sh`).
    TrailingData,
}

impl fmt::Display for PeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(w) => write!(f, "not a PE image ({w})"),
            Self::AlreadySigned => write!(f, "the image carries a certificate table already"),
            Self::TrailingData => write!(
                f,
                "data behind the last section (sign before the start-image trailer)"
            ),
        }
    }
}

fn u16_at(b: &[u8], o: usize) -> Result<u16, PeError> {
    b.get(o..o + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or(PeError::Format("header outside the file"))
}

fn u32_at(b: &[u8], o: usize) -> Result<u32, PeError> {
    b.get(o..o + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or(PeError::Format("header outside the file"))
}

/// Where the fields Authenticode skips lie, and the sections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// File offset of the optional header's `CheckSum`.
    pub checksum_at: usize,
    /// File offset of data directory 4 (certificate table: offset, size).
    pub secdir_at: usize,
    /// `SizeOfHeaders`.
    pub headers_end: usize,
    /// Raw data of the sections (file offset, size), by file offset.
    pub sections: Vec<(usize, usize)>,
    /// The existing certificate table (offset, size), if any.
    pub cert: Option<(usize, usize)>,
}

/// Reads the layout of `img`.
pub fn layout(img: &[u8]) -> Result<Layout, PeError> {
    if img.get(..2) != Some(b"MZ") {
        return Err(PeError::Format("no MZ"));
    }
    let pe = u32_at(img, 0x3c)? as usize;
    if img.get(pe..pe + 4) != Some(b"PE\0\0") {
        return Err(PeError::Format("no PE signature"));
    }
    let coff = pe + 4;
    let nsect = u16_at(img, coff + 2)? as usize;
    let opt_size = u16_at(img, coff + 16)? as usize;
    let opt = coff + 20;
    let (dirs_at, count_at) = match u16_at(img, opt)? {
        0x20b => (opt + 112, opt + 108),
        0x10b => (opt + 96, opt + 92),
        _ => return Err(PeError::Format("optional header magic")),
    };
    if u32_at(img, count_at)? < 5 || dirs_at + 5 * 8 > opt + opt_size {
        return Err(PeError::Format("no certificate table directory"));
    }
    let checksum_at = opt + 64;
    let secdir_at = dirs_at + 4 * 8;
    let headers_end = u32_at(img, opt + 60)? as usize;
    if headers_end > img.len() || headers_end < secdir_at + 8 {
        return Err(PeError::Format("SizeOfHeaders"));
    }
    let table = opt + opt_size;
    let mut sections = Vec::with_capacity(nsect);
    for i in 0..nsect {
        let s = table + i * 40;
        let size = u32_at(img, s + 16)? as usize;
        let ptr = u32_at(img, s + 20)? as usize;
        if size == 0 {
            continue;
        }
        if ptr.checked_add(size).is_none_or(|end| end > img.len()) {
            return Err(PeError::Format("section outside the file"));
        }
        sections.push((ptr, size));
    }
    sections.sort_unstable();
    let (co, cs) = (
        u32_at(img, secdir_at)? as usize,
        u32_at(img, secdir_at + 4)? as usize,
    );
    let cert = (cs > 0).then_some((co, cs));
    Ok(Layout {
        checksum_at,
        secdir_at,
        headers_end,
        sections,
        cert,
    })
}

/// The end of the image data: the end of the headers or of the furthest section.
fn data_end(l: &Layout) -> usize {
    l.sections
        .iter()
        .map(|(p, s)| p + s)
        .fold(l.headers_end, usize::max)
}

/// The Authenticode SHA-256 of an UNSIGNED image `img` whose length is a multiple of 8 (as
/// [`prepare`] leaves it): headers without `CheckSum` and the certificate directory, the
/// sections by file offset, then everything behind them (the alignment padding).
pub fn digest(img: &[u8]) -> Result<[u8; 32], PeError> {
    let l = layout(img)?;
    if l.cert.is_some() {
        return Err(PeError::AlreadySigned);
    }
    let mut h = Sha256::new();
    h.update(&img[..l.checksum_at]);
    h.update(&img[l.checksum_at + 4..l.secdir_at]);
    h.update(&img[l.secdir_at + 8..l.headers_end]);
    let mut hashed = l.headers_end;
    for (ptr, size) in &l.sections {
        h.update(&img[*ptr..ptr + size]);
        hashed += size;
    }
    if img.len() > hashed {
        // extra data: from offset SUM_OF_BYTES_HASHED to the end (FILE_SIZE − SUM_OF_BYTES_HASHED; no certificate
        // table yet)
        h.update(&img[hashed..]);
    }
    Ok(h.finalize().into())
}

/// Checks `img` for signing and pads it to a multiple of 8 bytes (the certificate table must start
/// on an 8-byte boundary; the padding is hashed as data behind the sections, like `sbsign` does).
pub fn prepare(img: &[u8]) -> Result<Vec<u8>, PeError> {
    let l = layout(img)?;
    if l.cert.is_some() {
        return Err(PeError::AlreadySigned);
    }
    let end = data_end(&l);
    if img.len() > end.next_multiple_of(8) {
        return Err(PeError::TrailingData);
    }
    let mut out = img.to_vec();
    out.resize(img.len().next_multiple_of(8), 0);
    Ok(out)
}

/// `img` (from [`prepare`]) with the PKCS#7 `signed_data` appended as its certificate table.
pub fn attach(img: &[u8], signed_data: &[u8]) -> Result<Vec<u8>, PeError> {
    let l = layout(img)?;
    if l.cert.is_some() {
        return Err(PeError::AlreadySigned);
    }
    if !img.len().is_multiple_of(8) {
        return Err(PeError::Format("image not padded to 8 bytes"));
    }
    let entry = 8 + signed_data.len();
    let table = entry.next_multiple_of(8);
    let (offset, size) = (
        u32::try_from(img.len()).map_err(|_| PeError::Format("image too large"))?,
        u32::try_from(table).map_err(|_| PeError::Format("signature too large"))?,
    );
    let mut out = Vec::with_capacity(img.len() + table);
    out.extend_from_slice(img);
    out[l.secdir_at..l.secdir_at + 4].copy_from_slice(&offset.to_le_bytes());
    out[l.secdir_at + 4..l.secdir_at + 8].copy_from_slice(&size.to_le_bytes());
    // dwLength: the entry without its padding (as sbsign writes it; the table size in the directory has the padding)
    out.extend_from_slice(&(entry as u32).to_le_bytes());
    out.extend_from_slice(&0x0200u16.to_le_bytes()); // WIN_CERT_REVISION_2_0
    out.extend_from_slice(&0x0002u16.to_le_bytes()); // WIN_CERT_TYPE_PKCS_SIGNED_DATA
    out.extend_from_slice(signed_data);
    out.resize(img.len() + table, 0);
    let sum = checksum(&out, l.checksum_at);
    out[l.checksum_at..l.checksum_at + 4].copy_from_slice(&sum.to_le_bytes());
    Ok(out)
}

/// The PE checksum (the image loader of Windows checks it for drivers; firmware ignores it, it is
/// set so that `osslsigncode verify` reports it as correct).
pub fn checksum(img: &[u8], checksum_at: usize) -> u32 {
    let mut sum: u64 = 0;
    let mut i = 0;
    while i < img.len() {
        let w = if (checksum_at..checksum_at + 4).contains(&i) {
            0
        } else {
            u16::from_le_bytes([img[i], *img.get(i + 1).unwrap_or(&0)]) as u64
        };
        sum += w;
        sum = (sum & 0xffff) + (sum >> 16);
        i += 2;
    }
    sum = (sum & 0xffff) + (sum >> 16);
    (sum as u32).wrapping_add(img.len() as u32)
}

/// A minimal PE32+ EFI application (tests and the self-test): headers, one section.
pub fn sample_image(body: &[u8]) -> Vec<u8> {
    let raw = body.len().next_multiple_of(0x200).max(0x200);
    let mut img = vec![0u8; 0x200 + raw];
    img[..2].copy_from_slice(b"MZ");
    img[0x3c..0x40].copy_from_slice(&0x40u32.to_le_bytes());
    img[0x40..0x44].copy_from_slice(b"PE\0\0");
    let coff = 0x44;
    img[coff..coff + 2].copy_from_slice(&0x8664u16.to_le_bytes());
    img[coff + 2..coff + 4].copy_from_slice(&1u16.to_le_bytes());
    img[coff + 16..coff + 18].copy_from_slice(&240u16.to_le_bytes());
    img[coff + 18..coff + 20].copy_from_slice(&0x22u16.to_le_bytes());
    let opt = coff + 20;
    img[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
    img[opt + 16..opt + 20].copy_from_slice(&0x1000u32.to_le_bytes()); // entry point
    img[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes()); // section alignment
    img[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes()); // file alignment
    img[opt + 56..opt + 60]
        .copy_from_slice(&((0x1000 + raw.next_multiple_of(0x1000)) as u32).to_le_bytes());
    img[opt + 60..opt + 64].copy_from_slice(&0x200u32.to_le_bytes()); // SizeOfHeaders
    img[opt + 68..opt + 70].copy_from_slice(&10u16.to_le_bytes()); // EFI application
    img[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
    let s = opt + 240;
    img[s..s + 5].copy_from_slice(b".text");
    img[s + 8..s + 12].copy_from_slice(&(raw as u32).to_le_bytes());
    img[s + 12..s + 16].copy_from_slice(&0x1000u32.to_le_bytes());
    img[s + 16..s + 20].copy_from_slice(&(raw as u32).to_le_bytes());
    img[s + 20..s + 24].copy_from_slice(&0x200u32.to_le_bytes());
    img[s + 36..s + 40].copy_from_slice(&0x6000_0020u32.to_le_bytes());
    img[0x200..0x200 + body.len()].copy_from_slice(body);
    img
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn digest_skips_checksum_and_directory_only() {
        let img = prepare(&sample_image(b"\xc3hello")).unwrap();
        let d = digest(&img).unwrap();
        let mut changed = img.clone();
        let l = layout(&img).unwrap();
        changed[l.checksum_at] ^= 0xff;
        assert_eq!(digest(&changed), Ok(d), "CheckSum is not hashed");
        let mut body = img.clone();
        body[0x201] ^= 1;
        assert_ne!(digest(&body), Ok(d), "section data is hashed");
        let mut head = img.clone();
        head[0x10] ^= 1;
        assert_ne!(digest(&head), Ok(d), "the DOS header is hashed");
    }

    #[test]
    fn refuses_signed_and_trailing_and_attaches_aligned() {
        let img = prepare(&sample_image(b"x")).unwrap();
        let signed = attach(&img, &[0x30, 0x03, 1, 2, 3]).unwrap();
        let l = layout(&signed).ok();
        assert_eq!(l.and_then(|l| l.cert), Some((img.len(), 16)));
        assert_eq!(signed.len(), img.len() + 16);
        assert_eq!(
            &signed[img.len()..img.len() + 8],
            &[13, 0, 0, 0, 0, 2, 2, 0]
        );
        assert_eq!(digest(&signed), Err(PeError::AlreadySigned));
        assert_eq!(prepare(&signed), Err(PeError::AlreadySigned));
        let mut trailer = img.clone();
        trailer.extend_from_slice(&[1u8; 256]);
        assert_eq!(prepare(&trailer), Err(PeError::TrailingData));
        assert!(matches!(layout(b"MZ"), Err(PeError::Format(_))));
    }
}
