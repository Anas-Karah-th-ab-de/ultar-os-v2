//! Form fields (PDF 32000-1 §12.7) and notes of a document as the reader shows them, and the
//! changes of a field's value. Fields the reader fills: single- and multi-line text fields,
//! check boxes. Radio buttons, push buttons, choice lists, password, file and signature
//! fields are listed in [`PageMarks::other_fields`] and left alone.

use super::raw;
use super::{EditError, FieldId, Section};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::object::{Dict, Name, ObjRef, Rect};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::Point;

/// Most fields and notes read from one document.
pub const MAX_MARKS: usize = 2000;
/// How far up the field tree inherited entries are looked for.
const MAX_DEPTH: usize = 8;
// Field flags (§12.7.3.1, §12.7.4.2, §12.7.4.3).
const READ_ONLY: u32 = 1;
const MULTILINE: u32 = 1 << 12;
const PASSWORD: u32 = 1 << 13;
const RADIO: u32 = 1 << 15;
const PUSH: u32 = 1 << 16;
const FILE_SELECT: u32 = 1 << 20;
// Annotation flags: hidden, no view.
const HIDDEN: u32 = 2 | 32;

/// What kind of field the reader can fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Check,
}

/// A form field on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct FormField {
    pub id: FieldId,
    pub page: usize,
    /// Its box in the reader's page coordinates (x0, y0, x1, y1; y up).
    pub rect: [f32; 4],
    /// Its box's width and height in user space (the look of a text is drawn in it).
    pub size: (f32, f32),
    pub kind: FieldKind,
    /// The field's name (`/T`, for the screen reader).
    pub name: String,
    /// The text of a text field.
    pub value: String,
    /// A check box is ticked.
    pub on: bool,
    pub read_only: bool,
    pub multiline: bool,
    /// Most characters a text field takes (`/MaxLen`).
    pub max_len: Option<usize>,
}

/// A note (`/Text` annotation) on a page: where its icon is and what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteMark {
    pub page: usize,
    pub rect: [f32; 4],
    pub text: String,
}

/// The fields and notes of a document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageMarks {
    pub fields: Vec<FormField>,
    pub notes: Vec<NoteMark>,
    /// Fields of kinds the reader does not fill.
    pub other_fields: usize,
}

/// Reads the fields and notes of every page.
pub fn marks(pdf: &Pdf) -> PageMarks {
    let mut out = PageMarks::default();
    for (page, p) in pdf.pages().iter().enumerate() {
        let Some(annots) = p
            .raw()
            .get::<hayro::hayro_syntax::object::Array<'_>>(b"Annots")
        else {
            continue;
        };
        let to_view = p.initial_transform(false).to_kurbo();
        for a in annots.iter::<Dict<'_>>() {
            if out.fields.len() + out.notes.len() >= MAX_MARKS {
                return out;
            }
            if a.get::<u32>(b"F").unwrap_or(0) & HIDDEN != 0 {
                continue;
            }
            let Some(r) = a.get::<Rect>(b"Rect") else {
                continue;
            };
            let corners = [(r.x0, r.y0), (r.x1, r.y1), (r.x0, r.y1), (r.x1, r.y0)]
                .map(|(x, y)| to_view * Point::new(x, y));
            let rect = [
                corners.iter().map(|c| c.x).fold(f64::MAX, f64::min) as f32,
                corners.iter().map(|c| c.y).fold(f64::MAX, f64::min) as f32,
                corners.iter().map(|c| c.x).fold(f64::MIN, f64::max) as f32,
                corners.iter().map(|c| c.y).fold(f64::MIN, f64::max) as f32,
            ];
            let size = ((r.x1 - r.x0).abs() as f32, (r.y1 - r.y0).abs() as f32);
            match a.get::<Name<'_>>(b"Subtype").as_deref() {
                Some(b"Widget") => field(&a, page, rect, size, &mut out),
                Some(b"Text") => out.notes.push(NoteMark {
                    page,
                    rect,
                    text: text_of(&a, b"Contents"),
                }),
                _ => {}
            }
        }
    }
    out
}

fn field(a: &Dict<'_>, page: usize, rect: [f32; 4], size: (f32, f32), out: &mut PageMarks) {
    let Some(id) = a.obj_id() else {
        out.other_fields += 1;
        return;
    };
    let flags = inherited(a, |d| d.get::<u32>(b"Ff")).unwrap_or(0);
    let kind = match inherited(a, |d| d.get::<Name<'_>>(b"FT")).as_deref() {
        Some(b"Tx") if flags & (PASSWORD | FILE_SELECT) == 0 => FieldKind::Text,
        Some(b"Btn") if flags & (RADIO | PUSH) == 0 => FieldKind::Check,
        _ => {
            out.other_fields += 1;
            return;
        }
    };
    let on = a
        .get::<Name<'_>>(b"AS")
        .is_some_and(|s| s.as_ref() != b"Off");
    let value = inherited(a, |d| {
        d.get::<hayro::hayro_syntax::object::String<'_>>(b"V")
            .map(|s| crate::pdf::bytes_text(s.as_ref()))
    })
    .unwrap_or_default();
    out.fields.push(FormField {
        id: id.into(),
        page,
        rect,
        size,
        kind,
        name: inherited(a, |d| Some(text_of(d, b"T")).filter(|t| !t.is_empty()))
            .unwrap_or_default(),
        value,
        on,
        read_only: flags & READ_ONLY != 0,
        multiline: flags & MULTILINE != 0,
        max_len: inherited(a, |d| d.get::<u32>(b"MaxLen")).map(|n| n as usize),
    });
}

/// An entry of the field or of a parent up the tree.
fn inherited<'a, T>(d: &Dict<'a>, get: impl Fn(&Dict<'a>) -> Option<T>) -> Option<T> {
    let mut d = d.clone();
    for _ in 0..MAX_DEPTH {
        if let Some(v) = get(&d) {
            return Some(v);
        }
        d = d.get::<Dict<'_>>(b"Parent")?;
    }
    None
}

fn text_of(d: &Dict<'_>, key: &[u8]) -> String {
    d.get::<hayro::hayro_syntax::object::String<'_>>(key)
        .map(|s| crate::pdf::bytes_text(s.as_ref()))
        .unwrap_or_default()
}

/// The widget `field` and the object that holds the field's value: the widget itself when
/// it names the field (`/T`), else its parent.
fn widget<'a>(pdf: &'a Pdf, field: FieldId) -> Result<(Dict<'a>, Option<ObjRef>), EditError> {
    let w = pdf
        .xref()
        .get::<Dict<'_>>(hayro::hayro_syntax::object::ObjectIdentifier::new(
            field.num, field.gen,
        ))
        .ok_or(EditError::Missing)?;
    let owner = if w.contains_key(b"T") {
        None
    } else {
        w.get_ref(b"Parent")
    };
    Ok((w, owner))
}

/// Writes the parent that holds the field's value with `/V` set to `value` (raw).
fn set_owner(sec: &mut Section, pdf: &Pdf, owner: ObjRef, value: &[u8]) -> Result<(), EditError> {
    let d = pdf
        .xref()
        .get::<Dict<'_>>(owner.into())
        .ok_or(EditError::Unreadable)?;
    let body = raw::rewrite(d.data(), &[(b"V", value)], &[]).ok_or(EditError::Unreadable)?;
    sec.object(owner, &body);
    Ok(())
}

/// A text field's new value with its look as the widget's normal appearance.
pub(super) fn set_text(
    sec: &mut Section,
    pdf: &Pdf,
    field: FieldId,
    value: &str,
    look: &[u8],
) -> Result<(), EditError> {
    let (w, owner) = widget(pdf, field)?;
    let r = w.get::<Rect>(b"Rect").ok_or(EditError::Unreadable)?;
    let (bw, bh) = ((r.x1 - r.x0).abs(), (r.y1 - r.y0).abs());
    let ap = sec.alloc();
    let mut data = format!(
        "/Tx BMC q 1 1 {} {} re W n\n",
        raw::num(bw - 2.0),
        raw::num(bh - 2.0)
    )
    .into_bytes();
    data.extend_from_slice(look);
    data.extend_from_slice(b"\nQ EMC");
    let bbox = format!("0 0 {} {}", raw::num(bw), raw::num(bh));
    sec.stream(
        ap,
        &format!("/Type /XObject /Subtype /Form /BBox [{bbox}] /Resources << >>"),
        &data,
    );
    let v = raw::text(value);
    let apd = format!("<< /N {ap} 0 R >>").into_bytes();
    let mut set: Vec<(&[u8], &[u8])> = vec![(b"AP", &apd)];
    if owner.is_none() {
        set.push((b"V", &v));
    }
    let body = raw::rewrite(w.data(), &set, &[b"AS"]).ok_or(EditError::Unreadable)?;
    sec.object(ObjRef::new(field.num, field.gen), &body);
    match owner {
        Some(o) => set_owner(sec, pdf, o, &v),
        None => Ok(()),
    }
}

/// A check box ticked (its "on" state, the name of its appearance that is not `Off`) or
/// cleared (`Off`).
pub(super) fn set_check(
    sec: &mut Section,
    pdf: &Pdf,
    field: FieldId,
    on: bool,
) -> Result<(), EditError> {
    let (w, owner) = widget(pdf, field)?;
    let on_name = w
        .get::<Dict<'_>>(b"AP")
        .and_then(|ap| ap.get::<Dict<'_>>(b"N"))
        .and_then(|n| n.keys().find(|k| k.as_ref() != b"Off").map(|k| k.to_vec()))
        .unwrap_or_else(|| b"Yes".to_vec());
    let mut state = Vec::new();
    raw::name(&mut state, if on { &on_name } else { b"Off" });
    let mut set: Vec<(&[u8], &[u8])> = vec![(b"AS", &state)];
    if owner.is_none() {
        set.push((b"V", &state));
    }
    let body = raw::rewrite(w.data(), &set, &[]).ok_or(EditError::Unreadable)?;
    sec.object(ObjRef::new(field.num, field.gen), &body);
    match owner {
        Some(o) => set_owner(sec, pdf, o, &state),
        None => Ok(()),
    }
}
