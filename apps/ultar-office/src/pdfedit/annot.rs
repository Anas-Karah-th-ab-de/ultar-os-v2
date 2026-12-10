//! New annotations (PDF 32000-1 §12.5): the annotation dictionary and its appearance stream.
//! The appearance's bounding box is the annotation's rectangle in user space, so its
//! operators are written in user space too (the matrix that maps it is the identity).

use super::raw::{self, num};
use super::{user, Mark, Section, MAX_INK_POINTS, MAX_STROKES};
use hayro::hayro_syntax::object::ObjRef;
use hayro::kurbo::Affine;
use std::fmt::Write as _;

/// Side of a note's icon in points.
pub const NOTE_ICON: f64 = 20.0;
/// The highlight's colour (a warm yellow), the note's and the ink's (a dark blue).
const HIGHLIGHT: &str = "1 0.84 0.2";
const NOTE: &str = "0.98 0.8 0.25";
const INK: &str = "0.07 0.18 0.5";
/// Annotation flag "print" (§12.5.3); a note also does not zoom or turn with the page.
const PRINT: u32 = 4;
const NOTE_FLAGS: u32 = 4 | 8 | 16;

/// Writes `mark` (its appearance first) and returns the annotation's object number.
pub(super) fn write(
    sec: &mut Section,
    mark: &Mark,
    page: ObjRef,
    to_user: &Affine,
    stamp: &str,
) -> u32 {
    let ap = sec.alloc();
    let num_annot = sec.alloc();
    let common = format!(
        "/Type /Annot /P {} {} R /M {} /NM (ultar-{num_annot})",
        page.obj_number,
        page.gen_number,
        String::from_utf8_lossy(&raw::text(stamp))
    );
    let (rect, dict, look, bbox) = match mark {
        Mark::Highlight(boxes) => highlight(boxes, to_user),
        Mark::Note { at, text } => note(*at, text, to_user),
        Mark::Ink { strokes, width } => ink(strokes, *width, to_user),
    };
    sec.stream(
        ap,
        &format!(
            "/Type /XObject /Subtype /Form /BBox [{bbox}] {}",
            resources(mark)
        ),
        look.as_bytes(),
    );
    let body = format!("<< {common} /Rect [{rect}] {dict} /AP << /N {ap} 0 R >> >>");
    sec.object(ObjRef::new(num_annot, 0), body.as_bytes());
    num_annot
}

fn resources(mark: &Mark) -> &'static str {
    match mark {
        // multiplied over the page, so the text under it stays dark; half covering where a
        // viewer has no blend modes
        Mark::Highlight(_) => {
            "/Resources << /ExtGState << /G0 << /Type /ExtGState /BM /Multiply /ca 0.55 >> >> >>"
        }
        _ => "/Resources << >>",
    }
}

/// The smallest rectangle around `points` (user space), widened by `pad`.
fn bounds(points: &[(f64, f64)], pad: f64) -> String {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in points {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    if points.is_empty() {
        (x0, y0, x1, y1) = (0.0, 0.0, 0.0, 0.0);
    }
    format!(
        "{} {} {} {}",
        num(x0 - pad),
        num(y0 - pad),
        num(x1 + pad),
        num(y1 + pad)
    )
}

type Parts = (String, String, String, String);

fn highlight(boxes: &[[f32; 4]], to_user: &Affine) -> Parts {
    let mut quads = String::new();
    let mut look = format!("/G0 gs {HIGHLIGHT} rg\n");
    let mut all = Vec::new();
    for b in boxes {
        // upper left, upper right, lower left, lower right (as viewers write them)
        let c = [(b[0], b[3]), (b[2], b[3]), (b[0], b[1]), (b[2], b[1])].map(|p| user(to_user, p));
        for (x, y) in c {
            let _ = write!(quads, "{} {} ", num(x), num(y));
        }
        let [ul, ur, ll, lr] = c;
        let _ = writeln!(
            look,
            "{} {} m {} {} l {} {} l {} {} l h",
            num(ul.0),
            num(ul.1),
            num(ur.0),
            num(ur.1),
            num(lr.0),
            num(lr.1),
            num(ll.0),
            num(ll.1)
        );
        all.extend(c);
    }
    look.push('f');
    let rect = bounds(&all, 0.0);
    let dict = format!(
        "/Subtype /Highlight /F {PRINT} /C [{HIGHLIGHT}] /QuadPoints [{}]",
        quads.trim_end()
    );
    (rect.clone(), dict, look, rect)
}

fn note(at: (f32, f32), text: &str, to_user: &Affine) -> Parts {
    let (x, y) = user(to_user, at);
    let s = NOTE_ICON;
    let rect = format!("{} {} {} {}", num(x), num(y - s), num(x + s), num(y));
    let contents = String::from_utf8_lossy(&raw::text(text)).into_owned();
    let dict = format!(
        "/Subtype /Text /F {NOTE_FLAGS} /C [{NOTE}] /Name /Comment /Open false /Contents {contents}"
    );
    // a folded sheet with three lines
    let look = format!(
        "{NOTE} rg 0.45 0.33 0.05 RG 1 w 1.5 1.5 17 17 re B\n\
         0.35 0.26 0.05 RG 1.3 w 4.5 14 m 15.5 14 l 4.5 10 m 15.5 10 l 4.5 6 m 11.5 6 l S"
    );
    (rect, dict, look, format!("0 0 {} {}", num(s), num(s)))
}

fn ink(strokes: &[Vec<(f32, f32)>], width: f32, to_user: &Affine) -> Parts {
    let width = f64::from(width.clamp(0.25, 12.0));
    let mut list = String::new();
    let mut look = format!("{INK} RG {} w 1 J 1 j\n", num(width));
    let mut all = Vec::new();
    for stroke in strokes.iter().take(MAX_STROKES).filter(|s| !s.is_empty()) {
        let pts: Vec<(f64, f64)> = stroke
            .iter()
            .take(MAX_INK_POINTS)
            .map(|&p| user(to_user, p))
            .collect();
        list.push('[');
        for (i, (x, y)) in pts.iter().enumerate() {
            let _ = write!(list, "{} {} ", num(*x), num(*y));
            let op = if i == 0 { "m" } else { "l" };
            let _ = write!(look, "{} {} {op} ", num(*x), num(*y));
        }
        if pts.len() == 1 {
            // a dot: a line of no length, drawn with its round cap
            let _ = write!(look, "{} {} l ", num(pts[0].0), num(pts[0].1));
        }
        look.push_str("S\n");
        list.push(']');
        all.extend(pts);
    }
    let rect = bounds(&all, width);
    let dict = format!(
        "/Subtype /Ink /F {PRINT} /C [{INK}] /BS << /W {} >> /InkList [{list}]",
        num(width)
    );
    (rect.clone(), dict, look, rect)
}
