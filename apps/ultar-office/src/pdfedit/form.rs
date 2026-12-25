//! Form fields (PDF 32000-1 §12.7) and notes of a document as the reader shows them, and the
//! changes of a field's value. Fields the reader fills: single- and multi-line text fields,
//! check boxes, radio buttons, and lists and combo boxes with one choice. Signature fields are
//! listed apart (`sigfield.rs`); push buttons, lists with several choices, password and file
//! fields are counted in [`PageMarks::other_fields`] and left alone.

use super::place::{self, Piece};
use super::raw;
use super::sigfield::{self, Lock, SignatureField};
use super::{EditError, FieldId, Section};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Name, ObjRef, Object, Rect};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, Point};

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
const MULTI_SELECT: u32 = 1 << 21;
/// Most options read of one list.
const MAX_OPTIONS: usize = 500;
// Annotation flags: hidden, no view.
const HIDDEN: u32 = 2 | 32;
// Annotation flags: read-only, locked – such an annotation is not taken away.
const LOCKED: u32 = 64 | 128;

/// What kind of field the reader can fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FieldKind {
    Text,
    Check,
    /// One button of a group: choosing it clears the others.
    Radio,
    /// A list or combo box with one choice of [`FormField::options`].
    Choice,
}

/// One option of a [`FieldKind::Choice`] field.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FieldOption {
    /// What the file keeps as the field's value.
    pub value: String,
    /// What the person reads.
    pub shown: String,
}

/// A form field on a page.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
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
    /// The options of a choice field.
    pub options: Vec<FieldOption>,
}

/// A note (`/Text` annotation) on a page: where its icon is and what it says.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NoteMark {
    /// Its object (`None`: written into the page itself, or locked – it stays).
    pub id: Option<FieldId>,
    pub page: usize,
    pub rect: [f32; 4],
    pub text: String,
}

/// The fields and notes of a document.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PageMarks {
    pub fields: Vec<FormField>,
    pub notes: Vec<NoteMark>,
    /// Highlights over text (their text is empty).
    pub highlights: Vec<NoteMark>,
    /// The annotations that can be moved, in the order they are drawn (the last one on top).
    pub pieces: Vec<Piece>,
    /// The signature fields the document brings along.
    pub signatures: Vec<SignatureField>,
    /// Fields of kinds the reader does not fill.
    pub other_fields: usize,
}

impl PageMarks {
    fn count(&self) -> usize {
        let fields = self.fields.len() + self.signatures.len();
        fields + self.notes.len() + self.highlights.len() + self.pieces.len()
    }
}

/// Reads the fields and notes of every page.
pub fn marks(pdf: &Pdf) -> PageMarks {
    let mut out = PageMarks::default();
    let mut locks = Vec::new();
    let mut names = Vec::new();
    'pages: for (page, p) in pdf.pages().iter().enumerate() {
        let Some(annots) = p.raw().get::<Array<'_>>(b"Annots") else {
            continue;
        };
        let to_view = p.initial_transform(false).to_kurbo();
        for a in annots.iter::<Dict<'_>>() {
            if out.count() >= MAX_MARKS {
                break 'pages;
            }
            if a.get::<u32>(b"F").unwrap_or(0) & HIDDEN != 0 {
                continue;
            }
            let (fields, signed) = (out.fields.len(), out.signatures.len());
            if let Some(r) = a.get::<Rect>(b"Rect") {
                mark(&a, page, r, &to_view, &mut out);
            }
            if out.fields.len() > fields {
                names.push(sigfield::full_name(&a));
            }
            if out.signatures.get(signed).is_some_and(|s| s.signed) {
                locks.extend(Lock::of(&a));
            }
        }
    }
    for (field, name) in out.fields.iter_mut().zip(names) {
        field.read_only |= locks.iter().any(|l| l.holds(&name));
    }
    out
}

/// Keeps what annotation `a` with the rectangle `r` is to the reader.
fn mark(a: &Dict<'_>, page: usize, r: Rect, to_view: &Affine, out: &mut PageMarks) {
    let corners = [(r.x0, r.y0), (r.x1, r.y1), (r.x0, r.y1), (r.x1, r.y0)]
        .map(|(x, y)| *to_view * Point::new(x, y));
    let rect = [
        corners.iter().map(|c| c.x).fold(f64::MAX, f64::min) as f32,
        corners.iter().map(|c| c.y).fold(f64::MAX, f64::min) as f32,
        corners.iter().map(|c| c.x).fold(f64::MIN, f64::max) as f32,
        corners.iter().map(|c| c.y).fold(f64::MIN, f64::max) as f32,
    ];
    let size = ((r.x1 - r.x0).abs() as f32, (r.y1 - r.y0).abs() as f32);
    let locked = a.get::<u32>(b"F").unwrap_or(0) & LOCKED != 0;
    let note = |text| NoteMark {
        id: a.obj_id().filter(|_| !locked).map(Into::into),
        page,
        rect,
        text,
    };
    match a.get::<Name<'_>>(b"Subtype").as_deref() {
        Some(b"Widget") => field(a, page, rect, size, out),
        Some(b"Text") => out.notes.push(note(text_of(a, b"Contents"))),
        Some(b"Highlight") => out.highlights.push(note(String::new())),
        _ => {}
    }
    if let (Some(kind), Some(id)) = (place::kind(a), a.obj_id()) {
        let id = id.into();
        out.pieces.push(Piece {
            id,
            page,
            rect,
            kind,
        });
    }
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
        Some(b"Btn") if flags & PUSH == 0 => FieldKind::Radio,
        Some(b"Ch") if flags & MULTI_SELECT == 0 => FieldKind::Choice,
        Some(b"Sig") => {
            out.signatures.push(SignatureField {
                id: id.into(),
                page,
                rect,
                size,
                name: name_of(a),
                signed: sigfield::signed(a),
            });
            return;
        }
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
    let options = match kind {
        FieldKind::Choice => inherited(a, |d| d.get::<Array<'_>>(b"Opt"))
            .map(|o| options(&o))
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    out.fields.push(FormField {
        id: id.into(),
        page,
        rect,
        size,
        kind,
        name: name_of(a),
        value,
        on,
        read_only: flags & READ_ONLY != 0,
        multiline: flags & MULTILINE != 0,
        max_len: inherited(a, |d| d.get::<u32>(b"MaxLen")).map(|n| n as usize),
        options,
    });
}

/// The nearest name up the field tree.
fn name_of(a: &Dict<'_>) -> String {
    inherited(a, |d| Some(text_of(d, b"T")).filter(|t| !t.is_empty())).unwrap_or_default()
}

/// The options of a choice field: a text, or a pair of the value kept and the text shown.
fn options(list: &Array<'_>) -> Vec<FieldOption> {
    let text = |o: Object<'_>| o.into_string().map(|s| crate::pdf::bytes_text(s.as_ref()));
    let mut out = Vec::new();
    for o in list.iter::<Object<'_>>().take(MAX_OPTIONS) {
        let mut pair = match o {
            Object::Array(pair) => pair.iter::<Object<'_>>().filter_map(text).collect(),
            other => Vec::from_iter(text(other)),
        }
        .into_iter();
        if let Some(value) = pair.next() {
            let shown = pair.next().unwrap_or_else(|| value.clone());
            out.push(FieldOption { value, shown });
        }
    }
    out
}

/// An entry of the field or of a parent up the tree.
pub(super) fn inherited<'a, T>(d: &Dict<'a>, get: impl Fn(&Dict<'a>) -> Option<T>) -> Option<T> {
    let mut d = d.clone();
    for _ in 0..MAX_DEPTH {
        if let Some(v) = get(&d) {
            return Some(v);
        }
        d = d.get::<Dict<'_>>(b"Parent")?;
    }
    None
}

pub(super) fn text_of(d: &Dict<'_>, key: &[u8]) -> String {
    d.get::<hayro::hayro_syntax::object::String<'_>>(key)
        .map(|s| crate::pdf::bytes_text(s.as_ref()))
        .unwrap_or_default()
}

/// The widget `field` and the object that holds the field's value: the widget itself when
/// it names the field (`/T`), else its parent.
pub(super) fn widget<'a>(
    pdf: &'a Pdf,
    field: FieldId,
) -> Result<(Dict<'a>, Option<ObjRef>), EditError> {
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

/// The name of the widget's appearance that is not `Off`.
fn on_name(w: &Dict<'_>) -> Vec<u8> {
    w.get::<Dict<'_>>(b"AP")
        .and_then(|ap| ap.get::<Dict<'_>>(b"N"))
        .and_then(|n| n.keys().find(|k| k.as_ref() != b"Off").map(|k| k.to_vec()))
        .unwrap_or_else(|| b"Yes".to_vec())
}

/// Chooses one button of a radio group: it shows its "on" state, every other button of the
/// group `Off` (those with the same "on" name go with it when the group says so, §12.7.4.2.4),
/// and the group's value is the name of the state.
pub(super) fn set_radio(sec: &mut Section, pdf: &Pdf, field: FieldId) -> Result<(), EditError> {
    /// The buttons of one name turn on together (`RadiosInUnison`).
    const UNISON: u32 = 1 << 25;
    let (w, owner) = widget(pdf, field)?;
    let Some(owner) = owner else {
        return set_check(sec, pdf, field, true);
    };
    let group = pdf
        .xref()
        .get::<Dict<'_>>(owner.into())
        .ok_or(EditError::Unreadable)?;
    let unison = inherited(&group, |d| d.get::<u32>(b"Ff")).unwrap_or(0) & UNISON != 0;
    let chosen = on_name(&w);
    let kids = group
        .get::<Array<'_>>(b"Kids")
        .ok_or(EditError::Unreadable)?;
    for kid in kids.raw_iter().take(MAX_MARKS) {
        let MaybeRef::Ref(r) = kid else {
            return Err(EditError::Unreadable);
        };
        let d = pdf
            .xref()
            .get::<Dict<'_>>(r.into())
            .ok_or(EditError::Unreadable)?;
        let on = FieldId::from(r) == field || unison && on_name(&d) == chosen;
        let mut state = Vec::new();
        raw::name(&mut state, if on { &chosen } else { b"Off" });
        let body = raw::rewrite(d.data(), &[(b"AS", &state)], &[]).ok_or(EditError::Unreadable)?;
        sec.object(r, &body);
    }
    let mut value = Vec::new();
    raw::name(&mut value, &chosen);
    owner_with(sec, pdf, owner, &value)
}

/// Writes the parent that holds the field's value with `/V` set to `value` (raw).
pub(super) fn owner_with(
    sec: &mut Section,
    pdf: &Pdf,
    owner: ObjRef,
    value: &[u8],
) -> Result<(), EditError> {
    let d = pdf
        .xref()
        .get::<Dict<'_>>(owner.into())
        .ok_or(EditError::Unreadable)?;
    let body = raw::rewrite(d.data(), &[(b"V", value)], &[b"I"]).ok_or(EditError::Unreadable)?;
    sec.object(owner, &body);
    Ok(())
}

/// A text or choice field's new value with its look as the widget's normal appearance (the
/// indices of a list's old choice, `/I`, go: they would contradict the value).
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
    let body = raw::rewrite(w.data(), &set, &[b"AS", b"I"]).ok_or(EditError::Unreadable)?;
    sec.object(ObjRef::new(field.num, field.gen), &body);
    match owner {
        Some(o) => owner_with(sec, pdf, o, &v),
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
    let on_name = on_name(&w);
    let mut state = Vec::new();
    raw::name(&mut state, if on { &on_name } else { b"Off" });
    let mut set: Vec<(&[u8], &[u8])> = vec![(b"AS", &state)];
    if owner.is_none() {
        set.push((b"V", &state));
    }
    let body = raw::rewrite(w.data(), &set, &[]).ok_or(EditError::Unreadable)?;
    sec.object(ObjRef::new(field.num, field.gen), &body);
    match owner {
        Some(o) => owner_with(sec, pdf, o, &state),
        None => Ok(()),
    }
}
