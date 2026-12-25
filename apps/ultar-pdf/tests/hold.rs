//! Annotations picked on the page (OFFEN-PLAN 11.3), driven the way the window delivers
//! events: moved and sized with the pointer, a finger and the keyboard, deleted, taken back in
//! one step – and the signature fields a document brings along.
//! `ULTAR_PDF_OUT=<dir>` writes pictures of the window to look at.

mod common;

use common::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::docsign::{SignOutcome, SignPdfReply, TimeStamp, MAX_SIGNATURE};
use ultar_i18n::Lang;
use ultar_office::pdf::PdfDoc;
use ultar_office::pdfedit::{sign, update, Change, Mark};
use ultar_pdf::app::{App, Out};
use ultar_pdf::edit_sign::SignPort;
use ultar_ui::event::{Event, Key, PointerButton};
use ultar_ui::geom::Point;
use ultar_ui::snapshot::{render, Image};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{NodeId, Role};
use ultar_ui::widgets::Label;

const LIMIT: Duration = Duration::from_secs(30);

/// `plain3.pdf` with a drawn signature (30 × 60 points) and a note on its first page.
fn marked() -> Vec<u8> {
    let plain = std::fs::read(fixture("plain3.pdf")).expect("fixture");
    let ink = Mark::Ink {
        strokes: vec![
            vec![
                (300.0, 500.0),
                (320.0, 530.0),
                (340.0, 500.0),
                (360.0, 530.0),
            ],
            vec![(300.0, 495.0), (360.0, 495.0)],
        ],
        width: 2.0,
    };
    let note = Mark::Note {
        at: (100.0, 490.0),
        text: "Bitte prüfen".into(),
    };
    let changes = [ink, note].map(|mark| Change::Mark { page: 0, mark });
    update(&Arc::new(plain), &changes, "D:20261224120000Z").expect("marked")
}

fn window(test: &str, bytes: &[u8], lang: Lang, size: (f32, f32)) -> (App, std::path::PathBuf) {
    let a = areas(test, &[]);
    let path = a.join("documents/marked.pdf");
    std::fs::write(&path, bytes).expect("file");
    let uri = Some("files://documents/marked.pdf");
    let mut app = reader(uri, &a, lang, ThemeKind::Light, size);
    open_and_show(&mut app);
    app.take_out();
    (app, path)
}

fn opened(test: &str) -> (App, std::path::PathBuf) {
    let (mut app, path) = window(test, &marked(), Lang::De, WIDE);
    click(&mut app, "pdf.edit");
    (app, path)
}

fn node(app: &mut App, key: &str) -> Option<NodeId> {
    app.ui
        .a11y_tree()
        .into_iter()
        .find(|n| n.role == Role::Button && n.name.as_ref() == Some(&Label::key(key)))
        .map(|n| n.id)
}

fn down(app: &mut App, pos: Point) {
    let button = PointerButton::Primary;
    send(app, Event::PointerMove { pos });
    send(app, Event::PointerDown { pos, button });
}

fn up(app: &mut App, pos: Point) {
    let button = PointerButton::Primary;
    send(app, Event::PointerUp { pos, button });
}

fn click_at(app: &mut App, pos: Point) {
    down(app, pos);
    up(app, pos);
}

fn click(app: &mut App, key: &str) {
    let id = node(app, key).unwrap_or_else(|| panic!("no button {key}"));
    app.ui.layout();
    let r = app.ui.rect(id).expect("on screen");
    click_at(app, Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0));
}

/// Waits until the change is written and the marks are the new document's.
fn written(app: &mut App) {
    assert!(pump_until(app, LIMIT, |a| !a.editing_busy() && !a.busy()));
    assert!(app.edited().is_some(), "status {:?}", app.edit_status());
}

fn dump(app: &mut App, name: &str) {
    let Ok(dir) = std::env::var("ULTAR_PDF_OUT") else {
        return;
    };
    app.draw().expect("draw");
    let img = Image::from_canvas(&render(&mut app.ui).expect("render"));
    let png = img.encode_png().expect("png");
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.png")), png).expect("write");
}

/// The drawn signature's box in the document.
fn ink(app: &App) -> [f32; 4] {
    let mut pieces = app.doc.marks.pieces.iter();
    pieces.find(|p| p.resizable()).expect("the signature").rect
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.6)
}

fn shifted(r: [f32; 4], x: f32, y: f32) -> [f32; 4] {
    [r[0] + x, r[1] + y, r[2] + x, r[3] + y]
}

/// The window point of a page point.
fn at(app: &mut App, p: (f32, f32)) -> Point {
    app.rect_point(0, [p.0, p.1, p.0, p.1])
        .expect("on the page")
}

fn drag(app: &mut App, from: (f32, f32), to: (f32, f32)) {
    let (a, b) = (at(app, from), at(app, to));
    down(app, a);
    for i in 1..=6 {
        let k = i as f32 / 6.0;
        let pos = Point::new(a.x + (b.x - a.x) * k, a.y + (b.y - a.y) * k);
        send(app, Event::PointerMove { pos });
    }
    assert!(app.held().is_some_and(|h| h.2), "it is being dragged");
    up(app, b);
}

#[test]
fn a_drawing_is_moved_with_the_pointer_and_taken_back_in_one_step() {
    let (mut app, path) = opened("hold-drag");
    let start = ink(&app);
    drag(&mut app, (330.0, 512.0), (250.0, 600.0));
    let want = shifted(start, -80.0, 88.0);
    assert!(
        app.held().is_some_and(|h| near(h.1, want)),
        "{:?}",
        app.held()
    );
    written(&mut app);
    assert!(near(ink(&app), want), "{:?} for {want:?}", ink(&app));
    dump(&mut app, "hold-picked");
    // the arrow keys go on from there; all of it is one change
    for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowUp] {
        press(&mut app, key);
    }
    key(&mut app, Key::ArrowDown, false, true);
    written(&mut app);
    let want = shifted(want, 16.0, 7.0);
    assert!(near(ink(&app), want), "{:?} for {want:?}", ink(&app));
    ctrl(&mut app, 'z');
    written(&mut app);
    assert!(near(ink(&app), start), "back where it was picked up");
    assert!(!app.unsaved() && app.held().is_none());
    // moved again and saved: the file has it there
    drag(&mut app, (330.0, 512.0), (330.0, 470.0));
    written(&mut app);
    ctrl(&mut app, 's');
    assert_eq!(app.edit_status(), Some("pdf.edit.saved"));
    let saved = PdfDoc::open(std::fs::read(&path).expect("file")).expect("opens");
    let piece = &saved.marks().pieces[0];
    assert!(near(piece.rect, shifted(start, 0.0, -42.0)), "{piece:?}");
}

#[test]
fn a_drag_at_the_edge_of_the_window_scrolls_on() {
    let (mut app, _) = opened("hold-edge");
    let start = ink(&app);
    let from = at(&mut app, (330.0, 512.0));
    down(&mut app, from);
    let area = app.page_area().expect("page area");
    // to the lower edge and beyond the window, trembling a little
    for i in 0..30 {
        let y = area.y + area.h - 4.0 + (i % 3) as f32 * 20.0;
        let pos = Point::new(from.x, y);
        send(&mut app, Event::PointerMove { pos });
    }
    assert!(app.scroll_offset() > 200.0, "{}", app.scroll_offset());
    let pos = Point::new(from.x, area.y + area.h - 40.0);
    send(&mut app, Event::PointerMove { pos });
    let shown = app.held().expect("held").1;
    assert!(app.rect_point(0, shown).is_some_and(|p| area.contains(p)));
    up(&mut app, pos);
    written(&mut app);
    let now = ink(&app);
    assert!(now[1] < start[1] - 150.0 && near(now, shown), "{now:?}");
}

#[test]
fn a_corner_and_the_buttons_change_the_size() {
    let (mut app, _) = opened("hold-size");
    let r = ink(&app);
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    // the first click picks it, and nothing is changed by it
    click_box(&mut app, r);
    assert!(app.held().is_some() && app.edited().is_none());
    // the lower corner with the larger x: the ratio stays, the opposite corner too
    drag(&mut app, (r[2], r[1]), (r[2] + w, r[1] - 4.0));
    written(&mut app);
    let want = [r[0], r[3] - 2.0 * h, r[0] + 2.0 * w, r[3]];
    assert!(near(ink(&app), want), "{:?} for {want:?}", ink(&app));
    for _ in 0..3 {
        click(&mut app, "pdf.held.smaller");
    }
    written(&mut app);
    let now = ink(&app);
    let k = 1.1f32.powi(-3);
    assert!((now[2] - now[0] - 2.0 * w * k).abs() < 0.6, "{now:?}");
    click(&mut app, "pdf.held.larger");
    written(&mut app);
    assert!(ink(&app)[2] - ink(&app)[0] > now[2] - now[0]);
    click(&mut app, "pdf.edit.done");
    assert!(app.held().is_none() && node(&mut app, "pdf.held.larger").is_none());
}

/// A click into the middle of a page box.
fn click_box(app: &mut App, r: [f32; 4]) {
    let pos = app.rect_point(0, r).expect("on the page");
    click_at(app, pos);
}

#[test]
fn a_note_is_moved_and_a_click_still_reads_it() {
    let (mut app, _) = opened("hold-note");
    let r = app.doc.marks.notes[0].rect;
    let mid = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
    drag(&mut app, mid, (mid.0 + 60.0, mid.1 + 90.0));
    assert!(!app.edit_asking(), "a drag is no click");
    assert!(
        node(&mut app, "pdf.held.larger").is_none(),
        "its size is fixed"
    );
    written(&mut app);
    let now = app.doc.marks.notes[0].rect;
    assert!(near(now, shifted(r, 60.0, 90.0)), "{now:?}");
    click_box(&mut app, now);
    assert!(app.edit_asking(), "a click reads it");
    click(&mut app, "pdf.edit.close");
    // "Read" says the same with the keyboard
    click(&mut app, "pdf.held.read");
    assert!(app.edit_asking());
}

fn touch(app: &mut App, id: u64, path: &[Point]) {
    let pos = path[0];
    send(app, Event::TouchDown { id, pos });
    for &pos in &path[1..] {
        send(app, Event::TouchMove { id, pos });
    }
    let pos = path[path.len() - 1];
    send(app, Event::TouchUp { id, pos });
}

#[test]
fn a_finger_scrolls_until_the_drawing_is_picked() {
    let (mut app, _) = window("hold-touch", &marked(), Lang::Ar, COMPACT);
    click(&mut app, "pdf.edit");
    let r = ink(&app);
    let swipe = |app: &mut App| {
        let r = ink(app);
        let a = app.rect_point(0, r).expect("on the page");
        let way = (0..=8).map(|i| Point::new(a.x, a.y - i as f32 * 5.0));
        way.collect::<Vec<Point>>()
    };
    let way = swipe(&mut app);
    touch(&mut app, 1, &way);
    assert!(app.scroll_offset() > 0.0 && app.held().is_none());
    assert!(app.edited().is_none());
    // a tap picks it, the next swipe moves it and not the page
    let tap = app.rect_point(0, r).expect("on the page");
    touch(&mut app, 2, &[tap]);
    assert!(app.held().is_some());
    dump(&mut app, "hold-phone");
    let scroll = app.scroll_offset();
    let way = swipe(&mut app);
    touch(&mut app, 3, &way);
    assert_eq!(app.scroll_offset(), scroll);
    written(&mut app);
    let now = ink(&app);
    assert!(
        now[1] > r[1] + 20.0 && (now[0] - r[0]).abs() < 0.6,
        "{now:?}"
    );
    // a touch the system takes away moves nothing
    let from = app.rect_point(0, now).expect("on the page");
    send(&mut app, Event::TouchDown { id: 4, pos: from });
    let pos = Point::new(from.x + 60.0, from.y);
    send(&mut app, Event::TouchMove { id: 4, pos });
    send(&mut app, Event::TouchCancel { id: 4 });
    assert!(app.held().is_some_and(|h| near(h.1, now)));
    assert!(!app.editing_busy());
}

#[test]
fn everything_is_reached_with_the_keyboard() {
    let (mut app, _) = opened("hold-keys");
    let start = ink(&app);
    let next = node(&mut app, "pdf.held.next").expect("next");
    app.ui.focus(next).expect("focus");
    press(&mut app, Key::Enter);
    assert!(
        app.held().is_some_and(|h| near(h.1, start)),
        "the upper one first"
    );
    let scroll = app.scroll_offset();
    for _ in 0..5 {
        press(&mut app, Key::ArrowLeft);
    }
    press(&mut app, Key::Char('+'));
    assert_eq!(
        app.scroll_offset(),
        scroll,
        "the page does not scroll meanwhile"
    );
    written(&mut app);
    let now = ink(&app);
    let wide = (now[2] - now[0]) / (start[2] - start[0]);
    assert!((wide - 1.1).abs() < 0.02, "{wide}");
    let mid = |r: [f32; 4]| (r[0] + r[2]) / 2.0;
    assert!((mid(now) - mid(start) + 40.0).abs() < 0.6, "{now:?}");
    // Enter goes on to the note, and round to the first one again
    press(&mut app, Key::Enter);
    let note = app.doc.marks.notes[0].rect;
    assert!(app.held().is_some_and(|h| near(h.1, note)));
    press(&mut app, Key::Delete);
    written(&mut app);
    assert!(app.doc.marks.notes.is_empty() && app.held().is_none());
    ctrl(&mut app, 'z');
    written(&mut app);
    assert_eq!(app.doc.marks.notes.len(), 1, "undo brings it back");
    click(&mut app, "pdf.held.next");
    press(&mut app, Key::Escape);
    assert!(app.held().is_none());
    press(&mut app, Key::ArrowDown);
    assert!(app.scroll_offset() > scroll, "the arrows scroll again");
}

#[test]
fn without_the_edit_bar_a_drag_changes_nothing() {
    let (mut app, _) = window("hold-off", &marked(), Lang::En, WIDE);
    let (a, b) = (at(&mut app, (330.0, 512.0)), at(&mut app, (200.0, 700.0)));
    down(&mut app, a);
    send(&mut app, Event::PointerMove { pos: b });
    up(&mut app, b);
    assert!(app.held().is_none() && app.edited().is_none() && !app.editing_busy());
}

#[test]
fn closing_right_after_a_move_keeps_the_last_place() {
    let (mut app, path) = opened("hold-close");
    let start = ink(&app);
    click_box(&mut app, start);
    // the first is being written while the others come
    for _ in 0..4 {
        press(&mut app, Key::ArrowUp);
    }
    assert!(app.editing_busy());
    app.close_requested().expect("close");
    assert!(pump_until(&mut app, LIMIT, |a| a.edit_asking()));
    click(&mut app, "pdf.edit.save");
    assert!(app.take_out().contains(&Out::Close));
    let saved = PdfDoc::open(std::fs::read(&path).expect("file")).expect("opens");
    let piece = &saved.marks().pieces[0];
    assert!(near(piece.rect, shifted(start, 0.0, 32.0)), "{piece:?}");
}

/// A stand-in for the signing service: always a yes; it keeps what it was asked.
#[derive(Default)]
struct Signer(Mutex<Vec<[u8; 32]>>, TimeStamp);

impl SignPort for Signer {
    fn sign(&self, digest: [u8; 32], _document: &str) -> SignPdfReply {
        self.0.lock().expect("lock").push(digest);
        SignPdfReply {
            outcome: SignOutcome::Signed(vec![0x30, 0x01, 0x05]),
            time_stamp: self.1.clone(),
        }
    }
}

/// A form with an empty signature field and a text field it locks.
fn contract() -> Vec<u8> {
    pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R 6 0 R] >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Annots [5 0 R 6 0 R] >>",
        "<< /Length 22 >>\nstream\n0 g 20 250 260 20 re f\nendstream",
        "<< /Type /Annot /Subtype /Widget /FT /Sig /T (Mieter) /Rect [40 200 240 250] /P 3 0 R /Lock << /Type /SigFieldLock /Action /All >> >>",
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Name) /Rect [40 140 240 170] /P 3 0 R /F 4 >>",
    ])
}

#[test]
fn a_signature_field_is_signed_and_shows_the_name() {
    let (mut app, _) = window("hold-sign", &contract(), Lang::De, WIDE);
    let field = app.doc.marks.signatures[0].rect;
    click_box(&mut app, field);
    assert_eq!(app.edit_status(), Some("pdf.sign.no_service"));
    let signer = Arc::new(Signer::default());
    app.set_signer(Some(signer.clone()));
    click_box(&mut app, field);
    assert!(app.edit_asking(), "the name is asked for");
    type_text(&mut app, "Anas أنس");
    dump(&mut app, "sign-field-ask");
    click_last(&mut app, "pdf.edit.digital");
    written(&mut app);
    assert_eq!(app.edit_status(), Some("pdf.sign.done"));
    dump(&mut app, "sign-field-done");
    let bytes = app.edited().expect("bytes");
    let found = sign::signatures(&bytes);
    let asked = signer.0.lock().expect("lock")[0];
    assert_eq!(sign::covered_digest(&bytes, found[0].0), Some(asked));
    assert!(app.doc.marks.signatures[0].signed);
    assert!(
        app.doc.marks.fields[0].read_only,
        "the signature locks the form"
    );
    // the name stands in the field: dark points in its upper half
    let doc = PdfDoc::open(bytes.to_vec()).expect("opens");
    let img = doc.render_at(0, 1.0).expect("renders");
    let dark = (226..248)
        .flat_map(|y| (42..200).map(move |x| (x, 300 - y)))
        .filter(|&(x, y)| img.rgba[((y * img.w + x) * 4) as usize] < 120)
        .count();
    assert!(dark > 60, "{dark} dark points");
    // once signed it is not signed again
    click_box(&mut app, field);
    assert_eq!(app.edit_status(), Some("pdf.sign.field_signed"));
    assert!(!app.edit_asking());
}

/// The last button with this name: the dialog's, not the bar's behind it.
fn click_last(app: &mut App, key: &str) {
    let name = Some(Label::key(key));
    let tree = app.ui.a11y_tree();
    let mut found = tree.iter().rev();
    let last = found.find(|n| n.role == Role::Button && n.name == name);
    let id = last.unwrap_or_else(|| panic!("no button {key}")).id;
    app.ui.layout();
    let r = app.ui.rect(id).expect("on screen");
    click_at(app, Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0));
}

#[test]
fn a_signature_says_whether_it_has_its_time_stamp() {
    // the document keeps room for what the service may send
    assert_eq!(sign::SIG_SPACE, MAX_SIGNATURE);
    let by = || "Zeit & Söhne".to_owned();
    let phone = (360.0, 640.0);
    for (lang, size) in [(Lang::De, WIDE), (Lang::En, WIDE), (Lang::Ar, phone)] {
        let (mut app, _) = window("hold-stamp", &contract(), lang, size);
        for (state, says) in [
            (TimeStamp::None, "pdf.sign.done"),
            (TimeStamp::Made { by: by() }, "pdf.sign.done_stamped"),
            (TimeStamp::Missing, "pdf.sign.done_unstamped"),
            (TimeStamp::Changed, "pdf.sign.done_changed"),
        ] {
            app.set_signer(Some(Arc::new(Signer(Mutex::default(), state))));
            app.rebuild().expect("rebuild");
            if node(&mut app, "pdf.edit.digital").is_none() {
                click(&mut app, "pdf.edit");
            }
            click(&mut app, "pdf.edit.digital");
            written(&mut app);
            assert_eq!(app.edit_status(), Some(says));
            let shown = match says {
                "pdf.sign.done_stamped" => Label::key_with(says, &[("by", &by())]),
                _ => Label::key(says),
            };
            let tree = app.ui.a11y_tree();
            let said = tree.iter().any(|n| n.name.as_ref() == Some(&shown));
            assert!(said, "{lang:?} {says}");
            dump(&mut app, &format!("{says}-{}", lang.code()));
            let (_, seen) = ultar_ui::audit::record(|| render(&mut app.ui).expect("picture"));
            let cut: Vec<_> = seen.texts.into_iter().filter(|t| t.truncated).collect();
            assert!(cut.is_empty(), "{lang:?} {says}: {cut:?}");
        }
    }
}

#[test]
fn signing_stays_possible_after_another_document_was_opened() {
    let a = areas("hold-second", &["plain3.pdf"]);
    let mut app = reader(None, &a, Lang::En, ThemeKind::Light, WIDE);
    app.set_signer(Some(Arc::new(Signer::default())));
    app.set_picker(true);
    let file = std::fs::File::open(a.join("documents/plain3.pdf")).expect("file");
    app.picked_open(file, "plain3.pdf").expect("open");
    open_and_show(&mut app);
    click(&mut app, "pdf.edit");
    assert!(node(&mut app, "pdf.edit.digital").is_some());
}
