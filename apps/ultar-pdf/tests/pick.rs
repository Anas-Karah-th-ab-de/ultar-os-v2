//! The reader with a system picker (`docs/archiv/integration/file-picker.md`): "open" asks the
//! person in the Files window and reads the open file that is handed over – for reading
//! only, without a path or an address. The test plays the window: it answers with the
//! file the launcher would hand over.

mod common;

use common::*;
use std::fs::File;
use std::time::Duration;
use ultar_i18n::Lang;
use ultar_pdf::app::Out;
use ultar_pdf::doc::DocState;
use ultar_pdf::place::ReadError;
use ultar_ui::tokens::ThemeKind;

const WIDE: (f32, f32) = (1280.0, 800.0);
const LIMIT: Duration = Duration::from_secs(30);

#[test]
fn a_document_from_the_picker_opens_from_the_file_handed_over() {
    let a = areas("pick", &[]);
    let mut app = reader(None, &a, Lang::En, ThemeKind::Dark, WIDE);
    app.set_picker(true);
    app.take_out();
    // Ctrl+O asks the window, not for an address
    ctrl(&mut app, 'o');
    assert!(!app.asking(), "no address question");
    assert!(app.take_out().contains(&Out::PickOpen));
    // the launcher hands the chosen file over read-only; it is nowhere in the app's areas
    let chosen = File::open(fixture("plain3.pdf")).expect("fixture");
    app.picked_open(chosen, "plain3.pdf").expect("open");
    open_and_show(&mut app);
    assert_eq!(app.page_count(), 3);
    assert!(app.title().starts_with("plain3.pdf"));
    assert_eq!(app.doc.uri, None, "the reader has no address for it");
    assert_eq!(app.activity_uri(), None);
    // the page travels to another device all the same, behind an address without a file
    assert_eq!(app.place().as_deref(), Some("files:///#page=1"));
    assert!(!a.join("data").join("recents").exists());
    // a locked document: the same open file is read again with the password
    let locked = File::open(fixture("locked.pdf")).expect("fixture");
    app.picked_open(locked, "locked.pdf").expect("open");
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.state == DocState::NeedsPassword));
    app.retry_password("ultar").expect("retry");
    open_and_show(&mut app);
    assert!(app.title().starts_with("locked.pdf"));
    // what is no PDF is said
    let broken = File::open(fixture("broken.pdf")).expect("fixture");
    app.picked_open(broken, "broken.pdf").expect("open");
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.state != DocState::Opening));
    assert_ne!(app.doc.state, DocState::Open);
    // the picker could not hand anything over
    app.pick_failed().expect("failed");
    assert_eq!(app.doc.read_error, Some(ReadError::Denied));
}

#[test]
fn without_a_picker_the_question_stays() {
    let a = areas("pick-none", &[]);
    let mut app = reader(None, &a, Lang::En, ThemeKind::Dark, WIDE);
    app.take_out();
    ctrl(&mut app, 'o');
    assert!(app.asking());
    assert!(!app.take_out().contains(&Out::PickOpen));
}
