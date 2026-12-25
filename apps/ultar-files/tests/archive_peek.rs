//! Boards ArchivePeek and ArchivePassword (OFFEN-PLAN 9.8b): every `files.peek.*` action of
//! docs/referenz/CLICKS.md clicked like a person would, on a real temporary file system.
mod common;

use common::*;
use std::io::Write;
use ultar_files::action::{Command, Target};
use ultar_files::model::Dialog;
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::ActionKind;

fn zip(entries: &[(&str, &[u8])], password: Option<&str>) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in entries {
        let o = zip::write::SimpleFileOptions::default();
        let o = match password {
            Some(p) => o.with_aes_encryption(zip::AesMode::Aes256, p),
            None => o,
        };
        zip.start_file(*name, o).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn window(root: &Root, lang: Lang) -> App {
    let (app, _) = app(root, Mode::Window, lang, Some("files://documents/"));
    app
}

fn run(app: &mut App, name: &str, cmd: Command) {
    let items = app.built().items.expect("items");
    app.state.selected = vec![name.into()];
    act(app, items, ActionKind::MenuChosen(cmd.id()));
}

/// Opens the contents of `office.zip` and clicks "Extract" of the entry `path`.
fn extract_entry(app: &mut App, path: &str) {
    run(app, "office.zip", Command::Peek);
    let Some(Dialog::Contents(_, listing)) = &app.state.dialog else {
        panic!("{:?}", app.state.dialog);
    };
    let at = listing.entries.iter().position(|e| e.path == path).unwrap();
    let one = node(app, &Target::PeekEntry(at));
    click(app, one);
}

fn office(root: &Root) {
    root.write(
        "documents/office.zip",
        &zip(
            &[("pictures/front.png", b"png"), ("contract.docx", b"docx")],
            None,
        ),
    );
}

#[test]
fn files_peek_extract_takes_one_file_out_beside_the_archive() {
    let root = Root::new();
    office(&root);
    let mut app = window(&root, Lang::Ar);
    run(&mut app, "office.zip", Command::Peek);
    let Some(Dialog::Contents(_, listing)) = &app.state.dialog else {
        panic!("{:?}", app.state.dialog);
    };
    // every file of the list has its own "Extract", folders have none
    let files = listing.entries.iter().filter(|e| !e.folder).count();
    let buttons = (0..listing.entries.len())
        .filter(|i| app.built().node(&Target::PeekEntry(*i)).is_some())
        .count();
    assert_eq!(buttons, files);
    extract_entry(&mut app, "contract.docx");
    // the window is the system's folder choice now, at the archive's folder
    let pick = app.state.outside.pick.clone().expect("folder choice");
    assert!(pick.local.is_some());
    assert_eq!(
        app.state.folder,
        loc(ultar_files::fs::AreaId::Documents, &[])
    );
    let choose = node(&app, &Target::PickOk);
    click(&mut app, choose);
    assert!(
        app.state.outside.pick.is_none(),
        "the window is itself again"
    );
    assert_eq!(
        std::fs::read(root.path("documents/contract.docx")).unwrap(),
        b"docx"
    );
    assert!(
        !exists(&root.path("documents/front.png")),
        "only the one file"
    );
    assert!(!exists(&root.path("documents/office")), "no folder");
    assert_eq!(app.state.dialog, None);
    assert_eq!(
        app.state.notice.as_ref().map(|n| n.key),
        Some("files.notice.extracted")
    );
}

/// The system's folder choice decides where the one file goes; "Cancel" writes nothing.
#[test]
fn files_peek_extract_puts_the_file_where_the_person_chooses() {
    let root = Root::new();
    office(&root);
    let mut app = window(&root, Lang::Ar);
    extract_entry(&mut app, "pictures/front.png");
    let downloads = app
        .state
        .places
        .iter()
        .position(|a| *a == ultar_files::fs::AreaId::Downloads)
        .unwrap();
    let place = node(&app, &Target::Place(downloads));
    click(&mut app, place);
    let choose = node(&app, &Target::PickOk);
    click(&mut app, choose);
    assert_eq!(
        std::fs::read(root.path("downloads/front.png")).unwrap(),
        b"png"
    );
    assert!(!exists(&root.path("documents/front.png")), "not beside it");
    // "Cancel" of the choice writes nothing and keeps the window
    let mut app = window(&root, Lang::Ar);
    extract_entry(&mut app, "contract.docx");
    let cancel = node(&app, &Target::PickCancel);
    click(&mut app, cancel);
    assert!(app.state.outside.pick.is_none() && !app.is_done());
    assert!(!exists(&root.path("documents/contract.docx")));
}

#[test]
fn files_peek_extract_all_and_files_peek_close() {
    let root = Root::new();
    root.write(
        "documents/office.zip",
        &zip(&[("a.txt", b"a"), ("b.txt", b"b")], None),
    );
    let mut app = window(&root, Lang::En);
    run(&mut app, "office.zip", Command::Peek);
    let close = node(&app, &Target::DialogCancel);
    click(&mut app, close);
    assert_eq!(app.state.dialog, None);
    assert!(
        !exists(&root.path("documents/office")),
        "closing writes nothing"
    );
    run(&mut app, "office.zip", Command::Peek);
    let all = node(&app, &Target::DialogOk);
    click(&mut app, all);
    assert_eq!(
        std::fs::read_to_string(root.path("documents/office/b.txt")).unwrap(),
        "b"
    );
}

#[test]
fn files_peek_password_and_unlock_say_a_wrong_password_under_the_field() {
    let root = Root::new();
    root.write(
        "documents/tax.zip",
        &zip(&[("tax.txt", b"2026")], Some("sesam öffne")),
    );
    let mut app = window(&root, Lang::En);
    run(&mut app, "tax.zip", Command::Extract);
    assert_eq!(
        app.state.dialog,
        Some(Dialog::Password(
            loc(ultar_files::fs::AreaId::Documents, &["tax.zip"]),
            None,
            false
        ))
    );
    let field = app.built().rename.expect("password field");
    assert_eq!(app.ui.error(field), None);
    app.ui.set_text(field, "falsch").unwrap();
    let open = node(&app, &Target::DialogOk);
    click(&mut app, open);
    assert!(
        matches!(app.state.dialog, Some(Dialog::Password(_, None, true))),
        "{:?}",
        app.state.dialog
    );
    let field = app.built().rename.expect("password field");
    assert_eq!(
        app.ui.error(field),
        Some(&ultar_ui::widgets::Label::key("files.password.wrong")),
        "the question stays, with the error under the field (not 'could not be opened')"
    );
    assert!(!exists(&root.path("documents/tax")));
    app.ui.set_text(field, "sesam öffne").unwrap();
    let open = node(&app, &Target::DialogOk);
    click(&mut app, open);
    assert_eq!(app.state.dialog, None);
    assert_eq!(
        std::fs::read_to_string(root.path("documents/tax/tax.txt")).unwrap(),
        "2026"
    );
}

#[test]
fn one_file_of_a_locked_archive_asks_for_the_password_first() {
    let root = Root::new();
    root.write(
        "documents/tax.zip",
        &zip(&[("a.txt", b"a"), ("b.txt", b"b")], Some("pw")),
    );
    let mut app = window(&root, Lang::Ar);
    run(&mut app, "tax.zip", Command::Peek);
    let Some(Dialog::Contents(_, listing)) = &app.state.dialog else {
        // a locked zip still lists its names
        panic!("{:?}", app.state.dialog);
    };
    let at = listing
        .entries
        .iter()
        .position(|e| e.path == "b.txt")
        .unwrap();
    let one = node(&app, &Target::PeekEntry(at));
    click(&mut app, one);
    let choose = node(&app, &Target::PickOk);
    click(&mut app, choose);
    assert!(
        matches!(&app.state.dialog, Some(Dialog::Password(_, Some((p, _)), false)) if p == "b.txt"),
        "{:?}",
        app.state.dialog
    );
    let field = app.built().rename.unwrap();
    app.ui.set_text(field, "pw").unwrap();
    let open = node(&app, &Target::DialogOk);
    click(&mut app, open);
    assert_eq!(std::fs::read(root.path("documents/b.txt")).unwrap(), b"b");
    assert!(!exists(&root.path("documents/a.txt")));
}

#[test]
fn the_dialogs_read_as_on_the_boards() {
    let root = Root::new();
    root.write("documents/tax.zip", &zip(&[("t.txt", b"t")], Some("pw")));
    for (lang, title, open) in [
        (Lang::En, "“tax.zip” is protected", "Open"),
        (Lang::Ar, "«tax.zip» محمي بكلمة مرور", "فتح"),
    ] {
        let mut app = window(&root, lang);
        run(&mut app, "tax.zip", Command::Extract);
        let tr = app.ui.translator();
        let t = |k: &str, args: &[(&str, &str)]| {
            ultar_ui::widgets::Label::key_with(k, args)
                .resolve(tr)
                .chars()
                .filter(|c| !matches!(c, '\u{2066}'..='\u{2069}'))
                .collect::<String>()
        };
        assert_eq!(t("files.password.title", &[("name", "tax.zip")]), title);
        assert_eq!(t("files.password.open", &[]), open);
    }
}
