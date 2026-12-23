//! Changing a document in the reader's window (OFFEN-PLAN 11.3), driven the way the window
//! delivers events: highlight the selected text, place a note with a click and read it again,
//! sign with the pointer and with a finger, sign digitally (the signing service asks the
//! person), fill in a text field and tick a check box, take a change back, save into the file (or, for a file the picker handed over, into a new one),
//! night mode, and the question when leaving unsaved.
//! `ULTAR_PDF_OUT=<dir>` writes pictures of the window to look at.

mod common;

use common::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::docsign::SignOutcome;
use ultar_i18n::Lang;
use ultar_office::pdf::PdfDoc;
use ultar_office::pdfedit::sign;
use ultar_pdf::app::{App, Out};
use ultar_pdf::edit_sign::SignPort;
use ultar_ui::event::{Event, Key, PointerButton};
use ultar_ui::geom::Point;
use ultar_ui::snapshot::{render, Image};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{NodeId, Role};
use ultar_ui::widgets::Label;

const LIMIT: Duration = Duration::from_secs(30);

fn opened(test: &str, file: &str, lang: Lang) -> (App, std::path::PathBuf) {
    let a = areas(test, &[file]);
    let uri = format!("files://documents/{file}");
    let mut app = reader(Some(&uri), &a, lang, ThemeKind::Light, WIDE);
    open_and_show(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.text(0).is_some()));
    app.take_out();
    (app, a.join("documents").join(file))
}

fn button(app: &mut App, key: &str) -> NodeId {
    app.ui
        .a11y_tree()
        .into_iter()
        .find(|n| n.role == Role::Button && n.name.as_ref() == Some(&Label::key(key)))
        .map(|n| n.id)
        .unwrap_or_else(|| panic!("no button {key}"))
}

fn enabled(app: &mut App, key: &str) -> bool {
    let id = button(app, key);
    !app.ui
        .a11y_tree()
        .into_iter()
        .any(|n| n.id == id && n.state.disabled)
}

fn down(app: &mut App, pos: Point) {
    send(app, Event::PointerMove { pos });
    send(
        app,
        Event::PointerDown {
            pos,
            button: PointerButton::Primary,
        },
    );
}

fn up(app: &mut App, pos: Point) {
    send(
        app,
        Event::PointerUp {
            pos,
            button: PointerButton::Primary,
        },
    );
}

fn click_at(app: &mut App, pos: Point) {
    down(app, pos);
    up(app, pos);
}

fn click(app: &mut App, key: &str) {
    let id = button(app, key);
    app.ui.layout();
    let r = app.ui.rect(id).expect("on screen");
    click_at(app, Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0));
}

/// Waits until the change is written and the document shows it.
fn written(app: &mut App) {
    assert!(
        pump_until(app, LIMIT, |a| !a.editing_busy()),
        "the change was not written"
    );
    assert!(app.edited().is_some(), "status {:?}", app.edit_status());
}

fn dump(app: &mut App, name: &str) {
    let Ok(dir) = std::env::var("ULTAR_PDF_OUT") else {
        return;
    };
    let _ = pump_until(app, Duration::from_secs(5), |a| !a.busy());
    app.draw().expect("draw");
    let img = Image::from_canvas(&render(&mut app.ui).expect("render"));
    let png = img.encode_png().expect("png");
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.png")), png).expect("write");
}

fn contains(bytes: &[u8], what: &str) -> bool {
    bytes.windows(what.len()).any(|w| w == what.as_bytes())
}

#[test]
fn a_highlight_is_taken_back_and_saved_into_the_file() {
    let (mut app, path) = opened("edit-highlight", "plain3.pdf", Lang::En);
    let original = std::fs::read(&path).expect("file");
    click(&mut app, "pdf.edit");
    // without a selection the button says what to do
    click(&mut app, "pdf.edit.highlight");
    assert_eq!(app.edit_status(), Some("pdf.edit.select_first"));
    ctrl(&mut app, 'a');
    click(&mut app, "pdf.edit.highlight");
    written(&mut app);
    let bytes = app.edited().expect("bytes");
    assert!(bytes.starts_with(&original) && contains(&bytes, "/Subtype /Highlight"));
    assert!(
        app.unsaved() && app.title().starts_with("• "),
        "{}",
        app.title()
    );
    dump(&mut app, "edit-highlight");
    // Ctrl+Z takes it back: the bytes are the file again
    ctrl(&mut app, 'z');
    assert_eq!(app.edited().map(|b| b.len()), Some(original.len()));
    assert!(!app.unsaved());
    assert!(!enabled(&mut app, "pdf.edit.save"));
    ctrl(&mut app, 'a');
    click(&mut app, "pdf.edit.highlight");
    written(&mut app);
    ctrl(&mut app, 's');
    assert_eq!(app.edit_status(), Some("pdf.edit.saved"));
    let saved = std::fs::read(&path).expect("file");
    assert!(saved.starts_with(&original) && contains(&saved, "/Subtype /Highlight"));
    assert!(!app.unsaved());
    assert!(PdfDoc::open(saved).is_ok());
}

#[test]
fn a_note_is_placed_with_a_click_and_read_again() {
    let (mut app, _) = opened("edit-note", "plain3.pdf", Lang::De);
    click(&mut app, "pdf.edit");
    click(&mut app, "pdf.edit.note");
    let area = app.page_area().expect("page area");
    let at = Point::new(area.x + area.w / 2.0, area.y + 80.0);
    click_at(&mut app, at);
    assert!(app.edit_asking(), "the note asks for its text");
    type_text(&mut app, "Bitte prüfen");
    press(&mut app, Key::Enter);
    written(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.marks.notes.len() == 1));
    assert_eq!(app.doc.marks.notes[0].text, "Bitte prüfen");
    dump(&mut app, "edit-note");
    // a click on the note's icon shows its text
    let r = app.doc.marks.notes[0].rect;
    let icon = app.rect_point(0, r).expect("icon");
    click_at(&mut app, icon);
    assert!(app.edit_asking());
    click(&mut app, "pdf.edit.close");
    assert!(!app.edit_asking());
    // and "Delete" takes it off the page; undo brings it back
    click_at(&mut app, icon);
    click(&mut app, "pdf.edit.remove");
    assert!(!app.edit_asking());
    written(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a
        .doc
        .marks
        .notes
        .is_empty()));
    ctrl(&mut app, 'z');
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.marks.notes.len() == 1));
}

#[test]
fn highlighting_the_same_text_again_takes_the_highlight_away() {
    let (mut app, _) = opened("edit-unmark", "plain3.pdf", Lang::En);
    click(&mut app, "pdf.edit");
    for count in [1, 0] {
        ctrl(&mut app, 'a');
        click(&mut app, "pdf.edit.highlight");
        written(&mut app);
        assert!(
            pump_until(&mut app, LIMIT, |a| a.doc.marks.highlights.len() == count),
            "{count} expected, {} there",
            app.doc.marks.highlights.len()
        );
        assert!(pump_until(&mut app, LIMIT, |a| a.doc.text(0).is_some()));
    }
}

#[test]
fn a_radio_button_and_a_list_are_filled_in() {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [9 0 R 10 0 R] >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Annots [5 0 R 6 0 R 10 0 R] >>",
        "<< /Length 22 >>\nstream\n0 g 20 250 260 20 re f\nendstream",
        "<< /Type /Annot /Subtype /Widget /Parent 9 0 R /AS /Off /Rect [20 120 44 144] /P 3 0 R /AP << /N << /a 7 0 R /Off 8 0 R >> >> >>",
        "<< /Type /Annot /Subtype /Widget /Parent 9 0 R /AS /b /Rect [80 120 104 144] /P 3 0 R /AP << /N << /b 7 0 R /Off 8 0 R >> >> >>",
        "<< /Type /XObject /Subtype /Form /BBox [0 0 24 24] /Length 15 >>\nstream\n0 g 4 4 16 16 re f\nendstream",
        "<< /Type /XObject /Subtype /Form /BBox [0 0 24 24] /Length 0 >>\nstream\n\nendstream",
        "<< /FT /Btn /Ff 49152 /T (kind) /V /b /Kids [5 0 R 6 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (City) /Opt [[(x1) (Aleppo)] [(x2) (Homs)]] /V (x1) /Rect [20 180 220 210] /P 3 0 R >>",
    ];
    let a = areas("edit-choice", &[]);
    std::fs::write(a.join("documents/form.pdf"), pdf_of(&objects)).expect("form");
    let uri = Some("files://documents/form.pdf");
    let mut app = reader(uri, &a, Lang::En, ThemeKind::Light, WIDE);
    open_and_show(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.marks.fields.len() == 3));
    let at = |app: &mut App, i: usize| {
        let r = app.doc.marks.fields[i].rect;
        app.rect_point(0, r).expect("field")
    };
    let radio = at(&mut app, 0);
    click_at(&mut app, radio);
    written(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.marks.fields[0].on));
    assert!(!app.doc.marks.fields[1].on, "only one of the group");
    let list = at(&mut app, 2);
    click_at(&mut app, list);
    assert!(app.edit_asking(), "a list asks for the choice");
    for key in [Key::Space, Key::ArrowDown, Key::Enter] {
        press(&mut app, key);
    }
    click(&mut app, "pdf.edit.apply");
    written(&mut app);
    let kept = |a: &App| a.doc.marks.fields[2].value == "x2";
    assert!(
        pump_until(&mut app, LIMIT, kept),
        "the value, not its label"
    );
}

#[test]
fn a_signature_is_drawn_with_the_pointer_and_a_finger() {
    let (mut app, _) = opened("edit-sign", "plain3.pdf", Lang::Ar);
    click(&mut app, "pdf.edit");
    click(&mut app, "pdf.edit.sign");
    assert!(!enabled(&mut app, "pdf.edit.done"), "nothing drawn yet");
    let area = app.page_area().expect("page area");
    let (x, y) = (area.x + area.w / 2.0 - 60.0, area.y + 200.0);
    down(&mut app, Point::new(x, y));
    for i in 1..=20 {
        let p = Point::new(x + i as f32 * 6.0, y + (i as f32 * 0.6).sin() * 15.0);
        send(&mut app, Event::PointerMove { pos: p });
    }
    up(&mut app, Point::new(x + 120.0, y));
    // a finger draws too (and does not scroll the page)
    let scroll = app.scroll_offset();
    send(
        &mut app,
        Event::TouchDown {
            id: 7,
            pos: Point::new(x, y + 40.0),
        },
    );
    for i in 1..=10 {
        send(
            &mut app,
            Event::TouchMove {
                id: 7,
                pos: Point::new(x + i as f32 * 8.0, y + 40.0 + i as f32 * 3.0),
            },
        );
    }
    send(
        &mut app,
        Event::TouchUp {
            id: 7,
            pos: Point::new(x + 80.0, y + 70.0),
        },
    );
    assert_eq!(app.scroll_offset(), scroll);
    assert_eq!(app.ink_strokes(), 2);
    assert!(enabled(&mut app, "pdf.edit.done"));
    dump(&mut app, "edit-sign-drawing");
    click(&mut app, "pdf.edit.done");
    written(&mut app);
    let bytes = app.edited().expect("bytes");
    assert!(contains(&bytes, "/Subtype /Ink") && contains(&bytes, "/InkList [["));
    assert_eq!(app.ink_strokes(), 0);
    dump(&mut app, "edit-sign-done");
}

/// A one-page form: a text field and a check box (the writer's own test form, in a file).
/// A stand-in for the signing service: the person says `yes` or not; a yes is signed with a
/// test key (`ultar-docsign`). It keeps what it was asked.
struct Signer {
    yes: bool,
    asked: Mutex<Vec<([u8; 32], String)>>,
}

impl SignPort for Signer {
    fn sign(&self, digest: [u8; 32], document: &str) -> SignOutcome {
        self.asked
            .lock()
            .unwrap()
            .push((digest, document.to_owned()));
        if !self.yes {
            return SignOutcome::Declined;
        }
        // a stand-in for the CMS (a DER SEQUENCE holding the digest); the real one is made
        // and checked in ultar-docsign
        let mut cms = vec![0x30, 0x22, 0x04, 0x20];
        cms.extend_from_slice(&digest);
        SignOutcome::Signed(cms)
    }
}

fn signer(yes: bool) -> Arc<Signer> {
    Arc::new(Signer {
        yes,
        asked: Mutex::new(Vec::new()),
    })
}

fn has_button(app: &mut App, key: &str) -> bool {
    let name = Some(Label::key(key));
    app.ui.a11y_tree().into_iter().any(|n| n.name == name)
}

#[test]
fn a_digital_signature_needs_the_persons_yes_and_covers_the_whole_file() {
    let (mut app, path) = opened("edit-digital", "plain3.pdf", Lang::De);
    let original = std::fs::read(&path).expect("file");
    click(&mut app, "pdf.edit");
    assert!(
        !has_button(&mut app, "pdf.edit.digital"),
        "no signing service"
    );
    click(&mut app, "pdf.edit");
    // The person says no: nothing changes.
    let no = signer(false);
    app.set_signer(Some(no.clone()));
    click(&mut app, "pdf.edit");
    click(&mut app, "pdf.edit.digital");
    assert!(pump_until(&mut app, LIMIT, |a| !a.editing_busy()));
    assert_eq!(app.edit_status(), Some("pdf.sign.declined"));
    assert!(app.edited().is_none());
    assert_eq!(no.asked.lock().unwrap()[0].1, "plain3.pdf");
    // Yes: the signature covers every byte of the new file except its own.
    let yes = signer(true);
    app.set_signer(Some(yes.clone()));
    click(&mut app, "pdf.edit.digital");
    written(&mut app);
    assert_eq!(app.edit_status(), Some("pdf.sign.done"));
    let bytes = app.edited().expect("bytes");
    assert!(bytes.starts_with(&original) && contains(&bytes, "/ETSI.CAdES.detached"));
    let found = sign::signatures(&bytes);
    assert_eq!(found.len(), 1);
    let (range, cms) = &found[0];
    let asked = yes.asked.lock().unwrap()[0].0;
    assert_eq!(sign::covered_digest(&bytes, *range), Some(asked));
    assert_eq!((range[0], range[2] + range[3]), (0, bytes.len()));
    // the signature the service gave is the one in the file
    assert!(cms.starts_with(&[0x30, 0x22, 0x04, 0x20]) && cms[4..36] == asked);
    dump(&mut app, "edit-digital");
    // Saved, the file is the signed one and still opens.
    ctrl(&mut app, 's');
    assert_eq!(app.edit_status(), Some("pdf.edit.saved"));
    let saved = std::fs::read(&path).expect("file");
    assert_eq!(saved, *bytes);
    assert!(PdfDoc::open(saved).is_ok());
}

fn form_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R 6 0 R] >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Annots [5 0 R 6 0 R] >>",
        "<< /Length 22 >>\nstream\n0 g 20 250 260 20 re f\nendstream",
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Name) /Rect [20 180 220 210] /P 3 0 R /F 4 >>",
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (Agree) /V /Off /AS /Off /Rect [20 120 44 144] /P 3 0 R /AP << /N << /Yes 7 0 R /Off 8 0 R >> >> >>",
        "<< /Type /XObject /Subtype /Form /BBox [0 0 24 24] /Length 15 >>\nstream\n0 g 4 4 16 16 re f\nendstream",
        "<< /Type /XObject /Subtype /Form /BBox [0 0 24 24] /Length 0 >>\nstream\n\nendstream",
    ];
    pdf_of(&objects)
}

/// A file of these objects, numbered from 1.
fn pdf_of(objects: &[&str]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let at = out.len();
    let mut x = format!("xref\n0 {}\n0000000000 65535 f\r\n", objects.len() + 1);
    for o in offsets {
        x.push_str(&format!("{o:010} 00000 n\r\n"));
    }
    out.extend_from_slice(x.as_bytes());
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[test]
fn form_fields_are_filled_in_and_ticked() {
    let a = areas("edit-form", &[]);
    std::fs::write(a.join("documents/form.pdf"), form_pdf()).expect("form");
    let mut app = reader(
        Some("files://documents/form.pdf"),
        &a,
        Lang::En,
        ThemeKind::Light,
        WIDE,
    );
    open_and_show(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.marks.fields.len() == 2));
    let text = app
        .rect_point(0, app.doc.marks.fields[0].rect)
        .expect("field");
    click_at(&mut app, text);
    assert!(app.edit_asking(), "a text field asks for its value");
    type_text(&mut app, "Anas");
    press(&mut app, Key::Enter);
    written(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.marks.fields[0].value == "Anas"));
    let check = app
        .rect_point(0, app.doc.marks.fields[1].rect)
        .expect("box");
    click_at(&mut app, check);
    written(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.marks.fields[1].on));
    dump(&mut app, "edit-form");
    // the value is drawn into the page: dark pixels inside the field's box
    let bytes = app.edited().expect("bytes");
    let doc = PdfDoc::open(bytes.to_vec()).expect("opens");
    let img = doc.render_at(0, 1.0).expect("renders");
    let dark = (185..205)
        .flat_map(|y| (22..120).map(move |x| (x, 300 - y)))
        .filter(|&(x, y)| img.rgba[((y * img.w + x) * 4) as usize] < 100)
        .count();
    assert!(
        dark > 30,
        "the text's look is on the page ({dark} dark pixels)"
    );
}

#[test]
fn night_mode_darkens_the_page_and_is_kept() {
    let (mut app, path) = opened("edit-night", "plain3.pdf", Lang::En);
    let area = app.page_area().expect("page area");
    let shot = |app: &mut App| {
        app.draw().expect("draw");
        Image::from_canvas(&render(&mut app.ui).expect("render"))
    };
    let light = shot(&mut app);
    click(&mut app, "pdf.night");
    assert!(app.night());
    let dark = shot(&mut app);
    let at = ((area.x + area.w / 2.0) as u32, (area.y + 30.0) as u32);
    let px = |img: &Image| img.rgba[((at.1 * img.width + at.0) * 4) as usize];
    assert!(
        px(&light) > 240 && px(&dark) < 60,
        "{} → {}",
        px(&light),
        px(&dark)
    );
    dump(&mut app, "edit-night");
    // a new window starts in night mode
    let areas = path
        .parent()
        .and_then(|p| p.parent())
        .expect("areas")
        .to_path_buf();
    let again = reader(
        Some("files://documents/plain3.pdf"),
        &areas,
        Lang::En,
        ThemeKind::Light,
        WIDE,
    );
    assert!(again.night());
    ctrl_shift(&mut app, 'n');
    assert!(!app.night());
}

fn ctrl_shift(app: &mut App, c: char) {
    key(app, Key::Char(c), true, true);
}

#[test]
fn leaving_with_changes_asks_first() {
    let (mut app, path) = opened("edit-leave", "plain3.pdf", Lang::En);
    let original = std::fs::read(&path).expect("file");
    ctrl(&mut app, 'a');
    click(&mut app, "pdf.edit");
    click(&mut app, "pdf.edit.highlight");
    written(&mut app);
    app.close_requested().expect("close");
    assert!(app.edit_asking() && !app.take_out().contains(&Out::Close));
    click(&mut app, "pdf.edit.cancel");
    assert!(!app.edit_asking());
    app.close_requested().expect("close");
    click(&mut app, "pdf.edit.drop");
    assert!(app.take_out().contains(&Out::Close));
    assert_eq!(
        std::fs::read(&path).expect("file"),
        original,
        "nothing was written"
    );
    // "save" in the question saves and closes
    let (mut app, path) = opened("edit-leave-save", "plain3.pdf", Lang::En);
    ctrl(&mut app, 'a');
    click(&mut app, "pdf.edit");
    click(&mut app, "pdf.edit.highlight");
    written(&mut app);
    app.close_requested().expect("close");
    click(&mut app, "pdf.edit.save");
    assert!(app.take_out().contains(&Out::Close));
    assert!(contains(
        &std::fs::read(&path).expect("file"),
        "/Subtype /Highlight"
    ));
}

#[test]
fn an_encrypted_file_says_it_cannot_be_changed() {
    let a = areas("edit-locked", &["locked.pdf"]);
    let mut app = reader(
        Some("files://documents/locked.pdf"),
        &a,
        Lang::En,
        ThemeKind::Light,
        WIDE,
    );
    assert!(pump_until(&mut app, LIMIT, |a| a.asking()));
    type_text(&mut app, "ultar");
    press(&mut app, Key::Enter);
    open_and_show(&mut app);
    click(&mut app, "pdf.edit");
    click(&mut app, "pdf.edit.note");
    let area = app.page_area().expect("page area");
    click_at(&mut app, Point::new(area.x + area.w / 2.0, area.y + 80.0));
    type_text(&mut app, "x");
    press(&mut app, Key::Enter);
    assert!(pump_until(&mut app, LIMIT, |a| !a.editing_busy()));
    assert_eq!(app.edit_status(), Some("pdf.edit.error.encrypted"));
    assert!(app.edited().is_none() && !app.unsaved());
}

#[test]
fn a_file_from_the_picker_is_saved_as_a_new_file_and_later_saves_go_there() {
    let a = areas("edit-save-as", &["plain3.pdf"]);
    let shown = a.join("documents").join("plain3.pdf");
    let original = std::fs::read(&shown).expect("file");
    let mut app = reader(None, &a, Lang::En, ThemeKind::Light, WIDE);
    app.set_picker(true);
    // the launcher hands the chosen file over for reading only
    let file = std::fs::File::open(&shown).expect("file");
    app.picked_open(file, "plain3.pdf").expect("open");
    open_and_show(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.text(0).is_some()));
    app.take_out();
    click(&mut app, "pdf.edit");
    ctrl(&mut app, 'a');
    click(&mut app, "pdf.edit.highlight");
    written(&mut app);
    // Ctrl+S asks the system picker for a new file, with the document's name
    ctrl(&mut app, 's');
    assert_eq!(app.edit_status(), Some("pdf.edit.save_as"));
    assert!(app.take_out().contains(&Out::PickSave("plain3.pdf".into())));
    let new = a.join("documents").join("plain3 signed.pdf");
    let made = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&new)
        .expect("new file");
    app.picked_save(ultar_pick::Kept::from(made), "plain3 signed.pdf")
        .expect("save");
    assert_eq!(app.edit_status(), Some("pdf.edit.saved"));
    assert!(!app.unsaved());
    assert!(
        app.title().starts_with("plain3 signed.pdf"),
        "{}",
        app.title()
    );
    let first = std::fs::read(&new).expect("new file");
    assert!(first.starts_with(&original) && contains(&first, "/Subtype /Highlight"));
    let kept = std::fs::read(&shown).expect("file");
    assert_eq!(kept, original, "the file that was read stays as it was");
    // a later change goes into the same new file, without asking again
    ctrl(&mut app, 'a');
    click(&mut app, "pdf.edit.highlight");
    written(&mut app);
    ctrl(&mut app, 's');
    assert!(!app.take_out().iter().any(|o| matches!(o, Out::PickSave(_))));
    assert_eq!(app.edit_status(), Some("pdf.edit.saved"));
    let second = std::fs::read(&new).expect("new file");
    assert!(second.len() > first.len() && second.starts_with(&first));
    assert!(PdfDoc::open(second).is_ok());
}
