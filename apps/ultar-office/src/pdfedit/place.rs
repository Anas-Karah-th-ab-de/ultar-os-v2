//! Annotations put somewhere else on their page, made larger or smaller (PDF 32000-1 §12.5):
//! the annotation's rectangle is written anew, and every point the annotation names in the
//! page's user space (`/InkList`, `/QuadPoints`, `/Vertices`, `/L`, `/CL`) goes with it by the
//! map from the old rectangle to the new one. Its appearance stays as it is: a viewer fits
//! the appearance's bounding box to the rectangle (§12.5.5), so the drawing moves and scales
//! with it. A note's pop-up window moves along.
//!
//! Highlights and other marks of text, form fields and links belong to what lies under them
//! and are not offered; neither are annotations the file has locked (§12.5.3), nor those
//! without an appearance, which this reader would not show.

use super::raw::{self, num};
use super::{user, EditError, FieldId, Section};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::object::{Array, Dict, Name, ObjRef, ObjectIdentifier, Rect};
use hayro::hayro_syntax::Pdf;

/// Smallest side of an annotation that is made smaller (points).
pub const MIN_SIDE: f32 = 8.0;
// Annotation flags: read-only, locked – such an annotation stays where it is.
const LOCKED: u32 = 64 | 128;

/// What an annotation that can be moved is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PieceKind {
    /// A note's icon: its size is fixed.
    Note,
    /// Ink: a signature, a drawing.
    Ink,
    /// A line, a frame, a polygon.
    Shape,
    /// Text written onto the page.
    Text,
    /// A stamp or a picture.
    Stamp,
}

/// An annotation that can be moved.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Piece {
    pub id: FieldId,
    pub page: usize,
    /// Its box in the reader's page coordinates (x0, y0, x1, y1; y up).
    pub rect: [f32; 4],
    pub kind: PieceKind,
}

impl Piece {
    /// Whether it can be made larger and smaller.
    pub fn resizable(&self) -> bool {
        self.kind != PieceKind::Note
    }
}

/// What `a` is when it can be moved.
pub(super) fn kind(a: &Dict<'_>) -> Option<PieceKind> {
    if a.get::<u32>(b"F").unwrap_or(0) & LOCKED != 0 {
        return None;
    }
    let kind = match a.get::<Name<'_>>(b"Subtype")?.as_ref() {
        b"Text" | b"FileAttachment" => return Some(PieceKind::Note),
        b"Ink" => PieceKind::Ink,
        b"Line" | b"Square" | b"Circle" | b"Polygon" | b"PolyLine" => PieceKind::Shape,
        b"FreeText" => PieceKind::Text,
        b"Stamp" | b"Caret" => PieceKind::Stamp,
        _ => return None,
    };
    let look = a.get::<Dict<'_>>(b"AP")?;
    look.contains_key(b"N").then_some(kind)
}

/// A rectangle in user space: x0, y0, x1, y1 with the smaller corner first.
type Box4 = [f64; 4];

fn box4(r: Rect) -> Box4 {
    [
        r.x0.min(r.x1),
        r.y0.min(r.y1),
        r.x0.max(r.x1),
        r.y0.max(r.y1),
    ]
}

fn array(n: &[f64]) -> Vec<u8> {
    let list: Vec<String> = n.iter().map(|v| num(*v)).collect();
    format!("[{}]", list.join(" ")).into_bytes()
}

/// The map from one rectangle to another, each axis by itself.
struct Fit {
    from: Box4,
    to: Box4,
}

impl Fit {
    fn scale(&self) -> (f64, f64) {
        let side = |r: &Box4, i: usize| r[i + 2] - r[i];
        let of = |i| match side(&self.from, i) {
            // a line of no width or height only moves
            old if old < 1e-6 => 1.0,
            old => side(&self.to, i) / old,
        };
        (of(0), of(1))
    }

    /// The points of an array (x and y by turns). `None`: it holds something else.
    fn points(&self, a: &Array<'_>) -> Option<Vec<f64>> {
        let n: Vec<f64> = a.iter::<f64>().collect();
        if n.len() != a.raw_iter().count() || !n.len().is_multiple_of(2) {
            return None;
        }
        let (sx, sy) = self.scale();
        let map = |(i, v): (usize, &f64)| match i % 2 {
            0 => self.to[0] + (v - self.from[0]) * sx,
            _ => self.to[1] + (v - self.from[1]) * sy,
        };
        Some(n.iter().enumerate().map(map).collect())
    }
}

/// The entries of `a` that name points of the page, mapped.
fn mapped(a: &Dict<'_>, fit: &Fit) -> Option<Vec<(&'static [u8], Vec<u8>)>> {
    let mut out: Vec<(&'static [u8], Vec<u8>)> = Vec::new();
    for key in [&b"QuadPoints"[..], b"Vertices", b"L", b"CL"] {
        if let Some(list) = a.get::<Array<'_>>(key) {
            out.push((key, array(&fit.points(&list)?)));
        }
    }
    if let Some(strokes) = a.get::<Array<'_>>(b"InkList") {
        let mut list = b"[".to_vec();
        for stroke in strokes.iter::<Array<'_>>() {
            list.extend_from_slice(&array(&fit.points(&stroke)?));
        }
        list.push(b']');
        out.push((b"InkList", list));
    }
    // how far the drawing stays inside the rectangle on each side
    if let Some(inner) = a.get::<Array<'_>>(b"RD") {
        let n: Vec<f64> = inner.iter::<f64>().collect();
        let (sx, sy) = fit.scale();
        if let [x0, y0, x1, y1] = n[..] {
            out.push((b"RD", array(&[x0 * sx, y0 * sy, x1 * sx, y1 * sy])));
        }
    }
    Some(out)
}

/// Puts annotation `id` of page `page` into the box `to` (the reader's page coordinates); a
/// note keeps its size and takes the box's upper left corner.
pub(super) fn set(
    sec: &mut Section,
    pdf: &Pdf,
    (page, id): (usize, FieldId),
    to: [f32; 4],
    stamp: &str,
) -> Result<(), EditError> {
    let bad = EditError::Unreadable;
    let p = pdf.pages().get(page).ok_or(EditError::Missing)?;
    let at = ObjectIdentifier::new(id.num, id.gen);
    let named = p.raw().get::<Array<'_>>(b"Annots");
    let here = named.is_some_and(|list| list.iter::<Dict<'_>>().any(|d| d.obj_id() == Some(at)));
    let a = pdf.xref().get::<Dict<'_>>(at).filter(|_| here);
    let a = a.ok_or(EditError::Missing)?;
    let kind = kind(&a).ok_or(EditError::Missing)?;
    let from = box4(a.get::<Rect>(b"Rect").ok_or(bad)?);
    let to_user = p.initial_transform(false).to_kurbo().inverse();
    let (c, d) = (
        user(&to_user, (to[0], to[1])),
        user(&to_user, (to[2], to[3])),
    );
    let mut new = box4(Rect::new(c.0, c.1, d.0, d.1));
    if kind == PieceKind::Note {
        // the icon hangs at its upper left corner
        new[2] = new[0] + (from[2] - from[0]);
        new[1] = new[3] - (from[3] - from[1]);
    }
    let fit = Fit { from, to: new };
    let mut set = mapped(&a, &fit).ok_or(bad)?;
    set.push((b"Rect", array(&new)));
    set.push((b"M", raw::text(stamp)));
    let entries: Vec<(&[u8], &[u8])> = set.iter().map(|(k, v)| (*k, v.as_slice())).collect();
    let body = raw::rewrite(a.data(), &entries, &[]).ok_or(bad)?;
    sec.object(ObjRef::new(id.num, id.gen), &body);
    popup(sec, pdf, &a, (new[0] - from[0], new[3] - from[3]));
    Ok(())
}

/// Moves the pop-up window that belongs to `a` by the same way.
fn popup(sec: &mut Section, pdf: &Pdf, a: &Dict<'_>, by: (f64, f64)) {
    let window = a
        .get_ref(b"Popup")
        .and_then(|r| Some((r, pdf.xref().get::<Dict<'_>>(r.into())?)));
    let Some((r, window)) = window else {
        return;
    };
    let Some(old) = window.get::<Rect>(b"Rect").map(box4) else {
        return;
    };
    let new = [old[0] + by.0, old[1] + by.1, old[2] + by.0, old[3] + by.1];
    if let Some(body) = raw::rewrite(window.data(), &[(b"Rect", &array(&new))], &[]) {
        sec.object(r, &body);
    }
}
