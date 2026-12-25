//! Signature fields a document brings along (PDF 32000-1 §12.7.4.5): which of them are still
//! empty, what they ask of a signature (`/SV`), which other fields a signature in them locks
//! (`/Lock`), and the signature with its look written into one.

use super::form::{inherited, owner_with, widget};
use super::raw::{self, num};
use super::{EditError, FieldId, Section};
use hayro::hayro_syntax::object::{Array, Dict, Name, ObjRef, Object, Rect};
use hayro::hayro_syntax::Pdf;

/// Most parents a field's full name is put together from, most names of a lock.
const MAX_DEPTH: usize = 8;
const MAX_NAMES: usize = 500;

/// A signature field on a page.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SignatureField {
    pub id: FieldId,
    pub page: usize,
    /// Its box in the reader's page coordinates (no area: the field is invisible).
    pub rect: [f32; 4],
    /// Its box's width and height in user space (the look is drawn in it).
    pub size: (f32, f32),
    /// The field's name (`/T`).
    pub name: String,
    /// It holds a signature.
    pub signed: bool,
}

/// The fields a signature locks.
pub(super) struct Lock {
    /// Every field but the named ones.
    all_but: bool,
    names: Vec<String>,
}

impl Lock {
    /// What the signed field `a` locks (`None`: nothing).
    pub(super) fn of(a: &Dict<'_>) -> Option<Lock> {
        let lock = inherited(a, |d| d.get::<Dict<'_>>(b"Lock"))?;
        let names = lock.get::<Array<'_>>(b"Fields").map(|list| {
            let names = list.iter::<Object<'_>>().take(MAX_NAMES);
            let text = |o: Object<'_>| o.into_string().map(|s| crate::pdf::bytes_text(s.as_ref()));
            names.filter_map(text).collect::<Vec<String>>()
        });
        let (all_but, names) = match lock.get::<Name<'_>>(b"Action")?.as_ref() {
            b"All" => (true, Vec::new()),
            b"Exclude" => (true, names.unwrap_or_default()),
            b"Include" => (false, names.unwrap_or_default()),
            _ => return None,
        };
        Some(Lock { all_but, names })
    }

    /// Whether the field with the full name `name` is locked (a name stands for the fields
    /// below it as well).
    pub(super) fn holds(&self, name: &str) -> bool {
        let named = self.names.iter().any(|n| {
            name.strip_prefix(n.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        });
        named != self.all_but
    }
}

/// The full name of a field: its own and those of its parents, with dots between them.
pub(super) fn full_name(a: &Dict<'_>) -> String {
    let mut names = Vec::new();
    let mut d = Some(a.clone());
    for _ in 0..MAX_DEPTH {
        let Some(at) = d else {
            break;
        };
        let own = super::form::text_of(&at, b"T");
        if !own.is_empty() {
            names.push(own);
        }
        d = at.get::<Dict<'_>>(b"Parent");
    }
    names.reverse();
    names.join(".")
}

/// Whether the signature this module writes gives what the seed values `sv` of a field make
/// a must (`/Ff`): a detached CAdES signature with SHA-256, without a reason, a legal
/// statement, a time stamp or a certificate of a certain issuer, and not the author's.
fn fits(sv: &Dict<'_>) -> bool {
    let must = sv.get::<u32>(b"Ff").unwrap_or(0);
    let has = |key: &[u8], wanted: &[u8]| match sv.get::<Array<'_>>(key) {
        Some(list) => list.iter::<Object<'_>>().any(|o| match o {
            Object::Name(n) => n.as_ref() == wanted,
            Object::String(s) => s.as_ref() == wanted,
            _ => false,
        }),
        None => true,
    };
    let filter = sv
        .get::<Name<'_>>(b"Filter")
        .is_none_or(|n| n.as_ref() == b"Adobe.PPKLite");
    let number = |key: &[u8], entry: &[u8]| {
        sv.get::<Dict<'_>>(key)
            .and_then(|d| d.get::<u32>(entry))
            .unwrap_or(0)
    };
    let (kind, digest) = (
        has(b"SubFilter", b"ETSI.CAdES.detached"),
        has(b"DigestMethod", b"SHA256"),
    );
    (must & 1 == 0 || filter)
        && (must & 2 == 0 || kind)
        && must & (8 | 16 | 32) == 0
        && (must & 64 == 0 || digest)
        && number(b"MDP", b"P") == 0
        && number(b"TimeStamp", b"Ff") == 0
        && number(b"Cert", b"Ff") == 0
}

/// The entry of the signature dictionary that says which fields the signature locks
/// (§12.8.2.4), when the field `w` asks for it. `root` is the document's catalog.
fn lock_reference(w: &Dict<'_>, root: ObjRef) -> Vec<u8> {
    let lock = inherited(w, |d| d.get::<Dict<'_>>(b"Lock"));
    let action = lock
        .as_ref()
        .and_then(|l| raw::value(l.data(), b"Action").map(<[u8]>::to_vec));
    let (Some(lock), Some(action)) = (lock, action) else {
        return Vec::new();
    };
    let mut out = b"\n/Reference [<< /Type /SigRef /TransformMethod /FieldMDP".to_vec();
    out.extend_from_slice(b" /TransformParams << /Type /TransformParams /V /1.2 /Action ");
    out.extend_from_slice(&action);
    if let Some(fields) = raw::value(lock.data(), b"Fields") {
        out.extend_from_slice(b" /Fields ");
        out.extend_from_slice(fields);
    }
    let data = format!(" >> /Data {} {} R >>]", root.obj_number, root.gen_number);
    out.extend_from_slice(data.as_bytes());
    out
}

/// What the signature dictionary of the empty field `field` needs besides the usual entries.
/// [`EditError::Missing`]: there is no such field, or it is signed; [`EditError::Unfit`]: it
/// asks for more than this signature gives.
pub(super) fn wants(pdf: &Pdf, field: FieldId, root: ObjRef) -> Result<Vec<u8>, EditError> {
    let (w, _) = widget(pdf, field)?;
    let kind = inherited(&w, |d| d.get::<Name<'_>>(b"FT"));
    if kind.as_deref() != Some(b"Sig") || signed(&w) {
        return Err(EditError::Missing);
    }
    if inherited(&w, |d| d.get::<Dict<'_>>(b"SV")).is_some_and(|sv| !fits(&sv)) {
        return Err(EditError::Unfit);
    }
    Ok(lock_reference(&w, root))
}

/// Whether the field `a` holds a signature.
pub(super) fn signed(a: &Dict<'_>) -> bool {
    inherited(a, |d| d.get::<Dict<'_>>(b"V")).is_some()
}

/// Puts the signature dictionary `sig` into `field`, shown as `look`; the field is printed
/// and can no longer be moved.
pub(super) fn fill(
    sec: &mut Section,
    pdf: &Pdf,
    field: FieldId,
    sig: u32,
    look: &[u8],
) -> Result<(), EditError> {
    let bad = EditError::Unreadable;
    let (w, owner) = widget(pdf, field)?;
    let r = w.get::<Rect>(b"Rect").ok_or(bad)?;
    let (bw, bh) = ((r.x1 - r.x0).abs(), (r.y1 - r.y0).abs());
    let ap = sec.alloc();
    let mut data = b"q\n".to_vec();
    data.extend_from_slice(look);
    data.extend_from_slice(b"\nQ");
    let bbox = format!("0 0 {} {}", num(bw), num(bh));
    let dict = format!("/Type /XObject /Subtype /Form /BBox [{bbox}] /Resources << >>");
    sec.stream(ap, &dict, &data);
    let value = format!("{sig} 0 R").into_bytes();
    let shown = format!("<< /N {ap} 0 R >>").into_bytes();
    let flags = (w.get::<u32>(b"F").unwrap_or(0) | 4 | 128).to_string();
    let mut set: Vec<(&[u8], &[u8])> = vec![(b"AP", &shown), (b"F", flags.as_bytes())];
    if owner.is_none() {
        set.push((b"V", &value));
    }
    let body = raw::rewrite(w.data(), &set, &[b"AS"]).ok_or(bad)?;
    sec.object(ObjRef::new(field.num, field.gen), &body);
    match owner {
        Some(o) => owner_with(sec, pdf, o, &value),
        None => Ok(()),
    }
}
