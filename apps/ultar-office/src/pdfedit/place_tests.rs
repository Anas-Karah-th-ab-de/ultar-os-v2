//! Annotations moved and resized: what the file says afterwards and what a page looks like.

use super::tests::{arc, classic, colour, page_doc, STAMP};
use super::*;
use crate::pdf::PdfDoc;

const WHITE: (u8, u8, u8) = (255, 255, 255);

fn marks_of(bytes: &[u8]) -> PageMarks {
    PdfDoc::open(bytes.to_vec()).expect("opens").marks()
}

/// A page with one thick stroke from (30, 40) to (90, 40), and the piece it is.
fn signed(extra: &str) -> (Vec<u8>, Piece) {
    let ink = Change::Mark {
        page: 0,
        mark: Mark::Ink {
            strokes: vec![vec![(30.0, 40.0), (90.0, 40.0)]],
            width: 6.0,
        },
    };
    let out = update(&arc(classic(&page_doc(extra))), &[ink], STAMP).expect("ink");
    let piece = marks_of(&out).pieces.remove(0);
    (out, piece)
}

fn place(bytes: &[u8], piece: &Piece, to: [f32; 4]) -> Result<Vec<u8>, EditError> {
    let change = Change::Place {
        page: piece.page,
        id: piece.id,
        to,
    };
    update(&arc(bytes.to_vec()), &[change], "D:20261225080000Z")
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

#[test]
fn ink_is_moved_with_its_strokes_and_leaves_its_old_place() {
    let (base, piece) = signed("");
    assert!(piece.kind == PieceKind::Ink && piece.resizable());
    assert_ne!(colour(&base, 0, 60, 40), WHITE);
    let r = piece.rect;
    let to = [r[0] + 50.0, r[1] + 70.0, r[2] + 50.0, r[3] + 70.0];
    let out = place(&base, &piece, to).expect("placed");
    assert!(out.starts_with(&base), "the old revision stays as it was");
    assert_eq!(colour(&out, 0, 60, 40), WHITE);
    assert_ne!(colour(&out, 0, 110, 110), WHITE);
    let text = String::from_utf8_lossy(&out[base.len()..]).into_owned();
    assert!(text.contains("/InkList [[80 110 140 110]]"), "{text}");
    assert!(text.contains("/M (D:20261225080000Z)"), "{text}");
    let after = marks_of(&out).pieces;
    assert_eq!(after.len(), 1, "moved, not copied");
    assert!(near(after[0].rect, to) && after[0].id == piece.id);
    // one that was taken off its page is still in the file, but it is not put back by a move
    let (page, id) = (piece.page, piece.id);
    let gone = update(&arc(out), &[Change::Remove { page, id }], STAMP).expect("gone");
    assert_eq!(place(&gone, &piece, to), Err(EditError::Missing));
}

#[test]
fn ink_made_twice_as_large_is_drawn_twice_as_large() {
    let (base, piece) = signed("");
    let r = piece.rect;
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    let to = [r[0], r[1], r[0] + 2.0 * w, r[1] + 2.0 * h];
    let out = place(&base, &piece, to).expect("placed");
    // the stroke's far end: 24 + (90 - 24) * 2
    assert_ne!(colour(&out, 0, 150, 46), WHITE);
    assert_eq!(colour(&base, 0, 150, 40), WHITE);
    assert!(near(marks_of(&out).pieces[0].rect, to));
}

#[test]
fn a_note_keeps_its_size_and_its_window_goes_along() {
    let mut objects = page_doc("/Annots [5 0 R 6 0 R] ");
    objects.push(
        "<< /Type /Annot /Subtype /Text /Contents (hi) /Popup 6 0 R /Rect [20 90 40 110] /F 28 >>",
    );
    objects.push("<< /Type /Annot /Subtype /Popup /Parent 5 0 R /Rect [50 50 150 110] >>");
    let base = classic(&objects);
    let piece = marks_of(&base).pieces.remove(0);
    assert!(piece.kind == PieceKind::Note && !piece.resizable());
    // a box of another size only says where its upper left corner is
    let out = place(&base, &piece, [60.0, 10.0, 160.0, 130.0]).expect("placed");
    assert!(near(
        marks_of(&out).notes[0].rect,
        [60.0, 110.0, 80.0, 130.0]
    ));
    let text = String::from_utf8_lossy(&out[base.len()..]).into_owned();
    assert!(text.contains("/Rect [90 70 190 130]"), "{text}");
}

#[test]
fn on_a_turned_page_the_box_is_where_the_reader_shows_it() {
    let (base, piece) = signed("/Rotate 90 ");
    let r = piece.rect;
    let to = [r[0] + 60.0, r[1] + 100.0, r[2] + 60.0, r[3] + 100.0];
    let out = place(&base, &piece, to).expect("placed");
    assert!(near(marks_of(&out).pieces[0].rect, to));
    assert_ne!(colour(&out, 0, 120, 140), WHITE);
    assert_eq!(colour(&out, 0, 60, 40), WHITE);
}

#[test]
fn other_programs_shapes_move_and_what_belongs_to_the_page_does_not() {
    let mut objects = page_doc("/Annots [5 0 R 7 0 R 8 0 R 9 0 R 10 0 R] ");
    objects.push("<< /Type /Annot /Subtype /Line /L [30 30 80 60] /RD [2 2 2 2] /Rect [28 28 82 62] /AP << /N 6 0 R >> >>");
    objects.push("<< /Type /XObject /Subtype /Form /BBox [28 28 82 62] /Length 23 >>\nstream\n4 w 30 30 m 80 60 l S \nendstream");
    objects.push("<< /Type /Annot /Subtype /Square /Rect [100 100 120 120] >>");
    objects
        .push("<< /Type /Annot /Subtype /Stamp /F 128 /Rect [100 10 120 30] /AP << /N 6 0 R >> >>");
    objects.push("<< /Type /Annot /Subtype /Link /Rect [100 40 120 60] >>");
    objects
        .push("<< /Type /Annot /Subtype /Stamp /F 2 /Rect [100 10 120 30] /AP << /N 6 0 R >> >>");
    let base = classic(&objects);
    // without an appearance, locked, a link, hidden: not offered
    let pieces = marks_of(&base).pieces;
    assert_eq!(pieces.len(), 1);
    assert_eq!(pieces[0].kind, PieceKind::Shape);
    let out = place(&base, &pieces[0], [28.0, 28.0, 136.0, 62.0]).expect("placed");
    let text = String::from_utf8_lossy(&out[base.len()..]).into_owned();
    assert!(text.contains("/L [32 30 132 60]"), "{text}");
    assert!(text.contains("/RD [4 2 4 2]"), "{text}");
    // the locked stamp and an annotation of no page are refused
    for num in [8, 77] {
        let id = FieldId { num, gen: 0 };
        let wrong = Piece {
            id,
            ..pieces[0].clone()
        };
        assert_eq!(
            place(&base, &wrong, [0.0, 0.0, 9.0, 9.0]),
            Err(EditError::Missing)
        );
    }
}

#[test]
fn an_annotation_with_unreadable_points_is_left_alone() {
    let mut objects = page_doc("/Annots [5 0 R] ");
    objects.push("<< /Type /Annot /Subtype /Ink /InkList [[10 20 (x) 40]] /Rect [10 20 30 40] /AP << /N 6 0 R >> >>");
    objects
        .push("<< /Type /XObject /Subtype /Form /BBox [0 0 9 9] /Length 0 >>\nstream\n\nendstream");
    let base = classic(&objects);
    let piece = marks_of(&base).pieces.remove(0);
    assert_eq!(
        place(&base, &piece, [0.0, 0.0, 9.0, 9.0]),
        Err(EditError::Unreadable)
    );
}
