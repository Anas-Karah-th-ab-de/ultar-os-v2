//! A digital signature as the last incremental update (PAdES baseline B-B, ETSI EN 319 142-1;
//! PDF 32000-1 §12.8): an invisible signature field on a page – or an empty field the document
//! brings along, with a look the page shows –, its signature dictionary
//! (`/SubFilter /ETSI.CAdES.detached`) with room for the CMS signature in `/Contents`, and the
//! field named in the catalog's `/AcroForm` (`/SigFlags 3`). The signature covers the whole
//! new file except the hex string of `/Contents` (`/ByteRange`).
//!
//! Signing is two steps, so that the key stays with the signing service: [`prepare`] and
//! [`prepare_field`] write the update with a zeroed `/Contents` and give the SHA-256 of the
//! covered bytes ([`Prepared::digest`]); [`Prepared::finish`] puts the CMS signature made over
//! that digest into the room left for it. Nothing else of the file changes after the digest
//! is taken.

use super::raw;
use super::sigfield;
use super::{EditError, FieldId, Section, Tail};
use crate::pdf::Whole;
use hayro::hayro_syntax::object::{Array, Dict, ObjRef};
use hayro::hayro_syntax::Pdf;
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// Bytes kept for the CMS signature (twice as many hex digits stand in the file). A signature
/// with one certificate of the person needs about 900, a time stamp with the certificates of
/// its provider 3000 to 8000 more.
pub const SIG_SPACE: usize = 16 * 1024;
/// The `/ByteRange` placeholder: four numbers of fixed width, filled in once the file is laid
/// out.
const RANGE_HOLDER: &[u8] = b"[0 0000000000 0000000000 0000000000]";

/// A file with its signature update written and the room for the signature still empty.
#[derive(Debug, Clone)]
pub struct Prepared {
    bytes: Vec<u8>,
    /// Where `<` of `/Contents` stands and where the byte after `>` stands.
    hole: (usize, usize),
}

/// The signer's name and the signing time (`D:YYYYMMDDHHmmSSZ`), as the signature dictionary
/// names them (`/Name`, `/M`). An empty name is left out: readers take the name from the
/// certificate in the signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signing<'a> {
    pub name: &'a str,
    pub stamp: &'a str,
}

/// Writes the signature update of `bytes` with an invisible field of its own on page `page`
/// (from 0).
pub fn prepare<B: Whole>(
    bytes: &Arc<B>,
    page: usize,
    who: &Signing<'_>,
) -> Result<Prepared, EditError> {
    let (tail, pdf, mut sec) = super::begin(bytes)?;
    let p = pdf.pages().get(page).ok_or(EditError::Missing)?;
    let pid: ObjRef = p.raw().obj_id().ok_or(EditError::Unreadable)?.into();
    let (sig, field) = (sec.alloc(), sec.alloc());
    sec.object(ObjRef::new(sig, 0), &signature_dict(who, b""));
    let body = format!(
        "<< /Type /Annot /Subtype /Widget /FT /Sig /F 132 /Rect [0 0 0 0] /P {} {} R /T {} /V {sig} 0 R >>",
        pid.obj_number,
        pid.gen_number,
        String::from_utf8_lossy(&raw::text(&format!("Signature{}", who.stamp.trim_start_matches("D:"))))
    );
    sec.object(ObjRef::new(field, 0), body.as_bytes());
    super::set_annots(&mut sec, &pdf, page, &[field], &[])?;
    acro_form(&mut sec, &pdf, &tail, Some(field))?;
    close((**bytes).as_ref(), &tail, sec)
}

/// Writes the signature update of `bytes` into the document's empty signature field `field`.
/// `look` is what the page shows there: content stream operators in the field's box (origin
/// at its lower left, in points; see [`super::SignatureField::size`]).
pub fn prepare_field<B: Whole>(
    bytes: &Arc<B>,
    field: FieldId,
    who: &Signing<'_>,
    look: &[u8],
) -> Result<Prepared, EditError> {
    let (tail, pdf, mut sec) = super::begin(bytes)?;
    let more = sigfield::wants(&pdf, field, root(&tail)?)?;
    let sig = sec.alloc();
    sec.object(ObjRef::new(sig, 0), &signature_dict(who, &more));
    sigfield::fill(&mut sec, &pdf, field, sig, look)?;
    acro_form(&mut sec, &pdf, &tail, None)?;
    close((**bytes).as_ref(), &tail, sec)
}

/// The new file: `bytes`, the section, its cross-reference, and the numbers of `/ByteRange`.
fn close(bytes: &[u8], tail: &Tail, mut sec: Section) -> Result<Prepared, EditError> {
    let mut out = Vec::with_capacity(bytes.len() + sec.out.len() + 2 * SIG_SPACE + 512);
    out.extend_from_slice(bytes);
    if tail.stream {
        sec.xref_stream(tail)?;
    } else {
        sec.xref_table(tail);
    }
    let start = out.len();
    out.extend_from_slice(&sec.out);
    let range_at = raw::find(&out[start..], RANGE_HOLDER).ok_or(EditError::Unreadable)? + start;
    let open =
        raw::find(&out[range_at..], b"/Contents <").ok_or(EditError::Unreadable)? + range_at + 10;
    let close = open + 1 + 2 * SIG_SPACE;
    if out.get(close) != Some(&b'>') {
        return Err(EditError::Unreadable);
    }
    let after = close + 1;
    let range = format!("[0 {open:010} {after:010} {:010}]", out.len() - after);
    out[range_at..range_at + RANGE_HOLDER.len()].copy_from_slice(range.as_bytes());
    Ok(Prepared {
        bytes: out,
        hole: (open, after),
    })
}

/// The signature dictionary with the entries `more` and the room for the signature.
fn signature_dict(who: &Signing<'_>, more: &[u8]) -> Vec<u8> {
    let mut d =
        b"<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /ETSI.CAdES.detached\n/ByteRange "
            .to_vec();
    d.extend_from_slice(RANGE_HOLDER);
    d.extend_from_slice(b"\n/M ");
    d.extend_from_slice(&raw::text(who.stamp));
    if !who.name.is_empty() {
        d.extend_from_slice(b"\n/Name ");
        d.extend_from_slice(&raw::text(who.name));
    }
    d.extend_from_slice(more);
    d.extend_from_slice(b"\n/Contents <");
    d.resize(d.len() + 2 * SIG_SPACE, b'0');
    d.extend_from_slice(b"> >>");
    d
}

/// The document's catalog.
fn root(tail: &Tail) -> Result<ObjRef, EditError> {
    let entry = tail.keep.iter().find(|(k, _)| k == b"Root");
    entry
        .and_then(|(_, v)| reference(v))
        .ok_or(EditError::Unreadable)
}

/// The catalog's `/AcroForm` with `/SigFlags 3` (signed, append only) and the new `field`, if
/// there is one, in its `/Fields`: the form object rewritten when the catalog names one, else
/// the catalog.
fn acro_form(
    sec: &mut Section,
    pdf: &Pdf,
    tail: &Tail,
    field: Option<u32>,
) -> Result<(), EditError> {
    let bad = EditError::Unreadable;
    let root = root(tail)?;
    let catalog = pdf.xref().get::<Dict<'_>>(root.into()).ok_or(bad)?;
    let entry = field.map(|n| format!(" {n} 0 R")).unwrap_or_default();
    if let Some(r) = catalog.get_ref(b"AcroForm") {
        let form = pdf.xref().get::<Dict<'_>>(r.into()).ok_or(bad)?;
        let body = with_field(sec, pdf, form.data(), &entry)?;
        sec.object(r, &body);
        return Ok(());
    }
    let form = match raw::value(catalog.data(), b"AcroForm") {
        Some(inline) => with_field(sec, pdf, inline, &entry)?,
        None => format!("<< /Fields [{entry} ] /SigFlags 3 >>").into_bytes(),
    };
    let body = raw::rewrite(catalog.data(), &[(b"AcroForm", &form)], &[]).ok_or(bad)?;
    sec.object(root, &body);
    Ok(())
}

/// The form dictionary `raw` with `entry` (nothing: no new field) added to `/Fields` (the
/// array object rewritten when it is one of its own) and `/SigFlags 3`.
fn with_field(
    sec: &mut Section,
    pdf: &Pdf,
    form: &[u8],
    entry: &str,
) -> Result<Vec<u8>, EditError> {
    let bad = EditError::Unreadable;
    if entry.is_empty() {
        return raw::rewrite(form, &[(b"SigFlags", b"3")], &[]).ok_or(bad);
    }
    let fields = match raw::value(form, b"Fields") {
        Some(v) if reference(v).is_some() => {
            let r = reference(v).ok_or(bad)?;
            let arr = pdf.xref().get::<Array<'_>>(r.into()).ok_or(bad)?;
            let body = super::extend_array(arr.data(), entry).ok_or(bad)?;
            sec.object(r, &body);
            v.to_vec()
        }
        Some(v) => super::extend_array(v, entry).ok_or(bad)?,
        None => format!("[{entry} ]").into_bytes(),
    };
    raw::rewrite(form, &[(b"Fields", &fields), (b"SigFlags", b"3")], &[]).ok_or(bad)
}

/// `N G R` as a reference.
fn reference(raw: &[u8]) -> Option<ObjRef> {
    let text = std::str::from_utf8(raw).ok()?;
    let mut parts = text.split_ascii_whitespace();
    let num = parts.next()?.parse().ok()?;
    let gen = parts.next()?.parse().ok()?;
    (parts.next() == Some("R") && parts.next().is_none()).then(|| ObjRef::new(num, gen))
}

impl Prepared {
    /// The SHA-256 of the bytes the signature covers (all but the hex string of `/Contents`).
    pub fn digest(&self) -> [u8; 32] {
        let (open, after) = self.hole;
        let mut h = Sha256::new();
        h.update(&self.bytes[..open]);
        h.update(&self.bytes[after..]);
        h.finalize().into()
    }

    /// The signed file: `cms` (DER) as hex in the room of `/Contents`, zeros after it.
    /// `None` when it does not fit.
    pub fn finish(mut self, cms: &[u8]) -> Option<Vec<u8>> {
        if cms.is_empty() || cms.len() > SIG_SPACE {
            return None;
        }
        let at = self.hole.0 + 1;
        for (i, b) in cms.iter().enumerate() {
            let hex = format!("{b:02X}");
            self.bytes[at + 2 * i..at + 2 * i + 2].copy_from_slice(hex.as_bytes());
        }
        Some(self.bytes)
    }

    /// The prepared file (the room still zeros).
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The file and its room, for [`Prepared::of`] in another process.
    pub fn parts(self) -> (Vec<u8>, (usize, usize)) {
        (self.bytes, self.hole)
    }

    /// The file `bytes` that was prepared in another process; `None`: there is no empty room
    /// for a signature at `hole`.
    pub fn of(bytes: Vec<u8>, hole: (usize, usize)) -> Option<Prepared> {
        let (open, after) = hole;
        let room = bytes.get(open..after)?.strip_prefix(b"<")?;
        let room = room.strip_suffix(b">")?;
        let empty = room.len() == 2 * SIG_SPACE && room.iter().all(|b| *b == b'0');
        empty.then_some(Prepared { bytes, hole })
    }
}

/// The signatures of a file: `/ByteRange` and the CMS bytes of every signature dictionary
/// written as `/SubFilter /ETSI.CAdES.detached` or `adbe.pkcs7.detached`, newest last. Read
/// from the file's bytes, for checking a signature ([`covered_digest`]).
pub fn signatures(bytes: &[u8]) -> Vec<([usize; 4], Vec<u8>)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = raw::find(&bytes[from..], b"/ByteRange") {
        let at = from + at;
        from = at + 10;
        let Some(range) = numbers(&bytes[from..]) else {
            continue;
        };
        let [_, open, after, _] = range;
        let hex = bytes
            .get(open + 1..after.saturating_sub(1))
            .unwrap_or_default();
        let cms = hex
            .chunks(2)
            .map_while(|p| {
                std::str::from_utf8(p)
                    .ok()
                    .and_then(|s| u8::from_str_radix(s, 16).ok())
            })
            .collect::<Vec<u8>>();
        out.push((range, trim_der(cms)));
    }
    out
}

/// The SHA-256 over what `range` covers (`None` when it does not lie in `bytes`).
pub fn covered_digest(bytes: &[u8], range: [usize; 4]) -> Option<[u8; 32]> {
    let [a, b, c, d] = range;
    let mut h = Sha256::new();
    h.update(bytes.get(a..a.checked_add(b)?)?);
    h.update(bytes.get(c..c.checked_add(d)?)?);
    (c.checked_add(d)? == bytes.len()).then(|| h.finalize().into())
}

/// The four numbers of `[a b c d]` at the start of `text`.
fn numbers(text: &[u8]) -> Option<[usize; 4]> {
    let end = text.iter().position(|&b| b == b']')?;
    let inner = std::str::from_utf8(text.get(..end)?)
        .ok()?
        .trim_start()
        .strip_prefix('[')?;
    let v: Vec<usize> = inner
        .split_ascii_whitespace()
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    v.try_into().ok()
}

/// A DER value without the zeros after it (the room is larger than the signature).
fn trim_der(mut cms: Vec<u8>) -> Vec<u8> {
    let len = match cms.get(1).copied() {
        Some(n) if n < 0x80 => Some(2 + usize::from(n)),
        Some(0x81) => cms.get(2).map(|n| 3 + usize::from(*n)),
        Some(0x82) => cms
            .get(2..4)
            .map(|n| 4 + (usize::from(n[0]) << 8 | usize::from(n[1]))),
        _ => None,
    };
    if let Some(len) = len.filter(|l| *l <= cms.len()) {
        cms.truncate(len);
    }
    cms
}
