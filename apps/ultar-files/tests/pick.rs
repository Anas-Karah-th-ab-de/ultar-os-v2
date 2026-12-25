//! Files as the picker of a file or a folder (`docs/archiv/integration/file-picker.md`): started
//! with a request in its URI, it hands over exactly what the person chose – once, with the
//! requester's ticket – or "cancelled"; it never opens, installs or offers the trash.
mod common;

use common::*;
use ultar_bus::messages::filepick::{request_uri, Purpose};
use ultar_files::action::Target;
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::PointerButton;
use ultar_ui::tokens::ThemeKind;

const TICKET: &str = "00112233445566778899aabbccddeeff";

fn request(start: &str, purpose: Purpose) -> String {
    request_uri(start, purpose, TICKET).unwrap()
}

fn root() -> Root {
    let root = Root::new();
    root.write("documents/عقود/a.pdf", b"%PDF");
    root.write("documents/setup.deb", b"!<arch>");
    root.write("documents/b.txt", b"b");
    root.write("documents/عقود/sub/x.txt", b"x");
    root
}

#[test]
fn a_folder_request_hands_over_the_folder_the_person_walked_to() {
    let root = root();
    let uri = request("files://documents/", Purpose::Folder);
    let (mut app, fake) = app(&root, Mode::Window, Lang::De, Some(&uri));
    // a picker: no trash in the sidebar, the bar with Cancel and Choose
    assert!(app.built().node(&Target::TrashPlace).is_none());
    let folder = node(&app, &Target::Item("عقود".into()));
    double_click(&mut app, folder);
    // walked into a folder where the suggested name is free: "Save here" is on
    assert!(!app.ui.is_disabled(node(&app, &Target::PickOk)));
    assert_eq!(app.state.folder.parts, ["عقود"]);
    // a file is never opened or taken by a folder request
    let file = node(&app, &Target::Item("a.pdf".into()));
    double_click(&mut app, file);
    assert!(fake.borrow().opened.is_empty() && fake.borrow().picked.is_empty());
    assert!(!app.is_done());
    let ok = node(&app, &Target::PickOk);
    click(&mut app, ok);
    assert!(app.is_done());
    let picked = fake.borrow().picked.clone();
    assert_eq!(picked.len(), 1);
    assert_eq!(picked[0].ticket, TICKET);
    let choice = picked[0].choice.clone().unwrap();
    assert_eq!(choice.uri, "files://documents/عقود");
    assert_eq!(choice.path, "/data/ultar/areas/documents/عقود");
    assert_eq!(choice.name, "عقود");
    // closing afterwards says nothing more
    app.closed();
    assert_eq!(fake.borrow().picked.len(), 1);
}

#[test]
fn a_whole_place_and_a_drive_can_be_chosen() {
    let root = root();
    let uri = request("files://media-pictures/", Purpose::Folder);
    let (mut app, fake) = app(&root, Mode::Window, Lang::En, Some(&uri));
    let ok = node(&app, &Target::PickOk);
    click(&mut app, ok);
    let choice = fake.borrow().picked[0].choice.clone().unwrap();
    assert_eq!(choice.path, "/data/ultar/areas/media-pictures");
    assert_eq!(choice.name, "Pictures");

    let (mut app, fake) = common::app(&root, Mode::Window, Lang::En, Some(&uri));
    let usb = node(&app, &Target::Drive(0));
    click(&mut app, usb);
    let ok = node(&app, &Target::PickOk);
    click(&mut app, ok);
    let choice = fake.borrow().picked[0].choice.clone().unwrap();
    assert_eq!(choice.path, "/run/ultar/media/u/USB");
    // the name the drive has everywhere, not that of its folder
    assert_eq!(choice.name, "USB drive");
}

#[test]
fn a_file_request_takes_one_file_by_button_or_double_click() {
    let root = root();
    let uri = request("files://documents/", Purpose::File);
    let (mut app, fake) = app(&root, Mode::Window, Lang::Ar, Some(&uri));
    let ok = node(&app, &Target::PickOk);
    // nothing selected: nothing to hand over
    assert!(app.ui.is_disabled(ok));
    click(&mut app, ok);
    assert!(fake.borrow().picked.is_empty());
    // a folder is walked into, not taken
    let folder = node(&app, &Target::Item("عقود".into()));
    click(&mut app, folder);
    let ok = node(&app, &Target::PickOk);
    assert!(app.ui.is_disabled(ok));
    // a file selected: the button takes it
    let file = node(&app, &Target::Item("b.txt".into()));
    click(&mut app, file);
    let ok = node(&app, &Target::PickOk);
    assert!(!app.ui.is_disabled(ok));
    click(&mut app, ok);
    assert!(app.is_done());
    let choice = fake.borrow().picked[0].choice.clone().unwrap();
    assert_eq!(choice.path, "/data/ultar/areas/documents/b.txt");

    // a package of another system is a file like any other here: no install sheet
    let (mut app, fake) = common::app(&root, Mode::Window, Lang::Ar, Some(&uri));
    let deb = node(&app, &Target::Item("setup.deb".into()));
    double_click(&mut app, deb);
    assert!(app.state.dialog.is_none() && fake.borrow().inspected.is_empty());
    assert_eq!(
        fake.borrow().picked[0].choice.as_ref().unwrap().name,
        "setup.deb"
    );
}

#[test]
fn cancel_and_closing_answer_cancelled_once() {
    let root = root();
    let uri = request("files://documents/", Purpose::File);
    let (mut app, fake) = app(&root, Mode::Window, Lang::De, Some(&uri));
    let cancel = node(&app, &Target::PickCancel);
    click(&mut app, cancel);
    assert!(app.is_done());
    app.closed();
    let picked = fake.borrow().picked.clone();
    assert_eq!(picked.len(), 1);
    assert_eq!(
        (picked[0].ticket.as_str(), &picked[0].choice),
        (TICKET, &None)
    );

    let (mut app, fake) = common::app(&root, Mode::Window, Lang::De, Some(&uri));
    app.closed();
    assert_eq!(fake.borrow().picked.len(), 1);
    assert!(fake.borrow().picked[0].choice.is_none());
}

#[test]
fn an_ordinary_window_and_an_odd_request_are_no_picker() {
    let root = root();
    for uri in [
        "files://documents/".to_owned(),
        "files://documents/?pick=folder&ticket=short".to_owned(),
        "files://documents/?pick=drive&ticket=00112233445566778899aabbccddeeff".to_owned(),
    ] {
        let (mut app, fake) = app(&root, Mode::Window, Lang::En, Some(&uri));
        assert!(app.state.outside.pick.is_none(), "{uri}");
        assert!(app.built().node(&Target::PickOk).is_none());
        app.closed();
        assert!(fake.borrow().picked.is_empty());
    }
    // the desktop surface never becomes a picker
    let uri = request("files://desktop/", Purpose::Folder);
    let (app, _) = app(&root, Mode::Desk, Lang::En, Some(&uri));
    assert!(app.state.outside.pick.is_none());
}

#[test]
fn the_picker_is_drawn_in_arabic_and_english() {
    let root = root();
    for (lang, theme) in [(Lang::Ar, ThemeKind::Dark), (Lang::En, ThemeKind::Light)] {
        let uri = request("files://documents/", Purpose::Folder);
        let (mut app, _) = app(&root, Mode::Window, lang, Some(&uri));
        let _ = theme;
        app.ui.layout();
        let img = ultar_ui::snapshot::Image::from_canvas(
            &ultar_ui::snapshot::render(&mut app.ui).unwrap(),
        );
        let first = &img.rgba[..4];
        assert!(img.rgba.chunks(4).any(|p| p != first));
        // the bar's buttons lie inside the window
        let size = app.ui.size();
        for t in [Target::PickOk, Target::PickCancel] {
            let r = app.ui.rect(node(&app, &t)).unwrap();
            assert!(
                r.x >= 0.0 && r.x + r.w <= size.w && r.y + r.h <= size.h,
                "{t:?} {r:?}"
            );
        }
        if let Ok(dir) = std::env::var("ULTAR_FILES_SHOTS") {
            let png = img.encode_png().unwrap();
            let path = std::path::Path::new(&dir).join(format!("files-pick-{}.png", lang.code()));
            ultar_ui::snapshot::write_atomic(&path, &png).unwrap();
        }
    }
}

/// OFFEN-PLAN 9.6d: a program of another system may ask for several files at once.
#[test]
fn a_request_for_several_files_hands_over_every_selected_one_and_then_ends() {
    let root = root();
    let uri = request("files://documents/", Purpose::Several);
    let (mut app, fake) = app(&root, Mode::Window, Lang::De, Some(&uri));
    let item = |app: &App, name: &str| node(app, &Target::Item(name.into()));
    let first = item(&app, "b.txt");
    click(&mut app, first);
    let second = item(&app, "setup.deb");
    click_with(&mut app, second, ctrl(), PointerButton::Primary);
    // a folder among them: nothing can be handed over
    let folder = item(&app, "عقود");
    click_with(&mut app, folder, ctrl(), PointerButton::Primary);
    assert!(app.ui.is_disabled(node(&app, &Target::PickOk)));
    let folder = item(&app, "عقود");
    click_with(&mut app, folder, ctrl(), PointerButton::Primary);
    let ok = node(&app, &Target::PickOk);
    assert!(!app.ui.is_disabled(ok));
    click(&mut app, ok);
    assert!(app.is_done());
    let picked = fake.borrow().picked.clone();
    let paths: Vec<Option<String>> = (picked.iter())
        .map(|p| p.choice.as_ref().map(|c| c.path.clone()))
        .collect();
    let place = |name: &str| Some(format!("/data/ultar/areas/documents/{name}"));
    assert_eq!(paths, [place("b.txt"), place("setup.deb"), None]);
    assert!(picked.iter().all(|p| p.ticket == TICKET && !p.replace));
    // closing afterwards says nothing more
    app.closed();
    assert_eq!(fake.borrow().picked.len(), 3);
}

#[test]
fn save_as_hands_over_a_new_name_in_the_folder_the_person_walked_to() {
    use ultar_ui::event::ActionKind;
    let root = root();
    // the request suggests a name; that last part is not a folder to open
    let uri = request("files://documents/Bericht.docx", Purpose::Save);
    let (mut app, fake) = app(&root, Mode::Window, Lang::De, Some(&uri));
    assert!(app.state.folder.parts.is_empty());
    let pick = app.state.outside.pick.clone().unwrap();
    assert_eq!(
        (pick.purpose, pick.name.as_str()),
        (Purpose::Save, "Bericht.docx")
    );
    let folder = node(&app, &Target::Item("عقود".into()));
    double_click(&mut app, folder);
    // a name a folder has, one with a slash, an empty one: "Save here" is off and nothing is
    // handed over; the field says why (before, the button only went grey without a word)
    let field = node(&app, &Target::PickName);
    for (bad, why) in [
        ("sub", Some("files.error.exists")),
        ("x/y.docx", Some("files.error.bad_name")),
        ("  ", None),
        ("..", Some("files.error.bad_name")),
    ] {
        app.ui.set_text(field, bad).unwrap();
        act(&mut app, field, ActionKind::TextChanged);
        let ok = node(&app, &Target::PickOk);
        assert!(app.ui.is_disabled(ok), "{bad:?}");
        click(&mut app, ok);
        assert!(fake.borrow().picked.is_empty() && !app.is_done(), "{bad:?}");
        let field = node(&app, &Target::PickName);
        let why = why.map(ultar_ui::widgets::Label::key);
        assert_eq!(app.ui.error(field), why.as_ref(), "{bad:?}");
    }
    let field = node(&app, &Target::PickName);
    app.ui.set_text(field, "Vertrag neu.docx").unwrap();
    act(&mut app, field, ActionKind::TextChanged);
    assert_eq!(app.ui.error(field), None, "a free name: nothing to say");
    assert!(!app.ui.is_disabled(node(&app, &Target::PickOk)));
    let ok = node(&app, &Target::PickOk);
    click(&mut app, ok);
    assert!(app.is_done());
    let choice = fake.borrow().picked[0].choice.clone().unwrap();
    assert_eq!(choice.uri, "files://documents/عقود/Vertrag%20neu.docx");
    assert_eq!(
        choice.path,
        "/data/ultar/areas/documents/عقود/Vertrag neu.docx"
    );
    assert_eq!(choice.name, "Vertrag neu.docx");
    // Files itself wrote nothing: the requester saves
    assert!(!exists(&root.path("documents/عقود/Vertrag neu.docx")));
    assert!(!picked_replace(&fake));
    // a suggested name a folder has where the picker starts: said at once, "Save here" off
    let uri = request("files://documents/%D8%B9%D9%82%D9%88%D8%AF", Purpose::Save);
    let (start, _) = common::app(&root, Mode::Window, Lang::De, Some(&uri));
    let field = node(&start, &Target::PickName);
    let taken = ultar_ui::widgets::Label::key("files.error.exists");
    assert_eq!(start.ui.error(field), Some(&taken));
    assert!(start.ui.is_disabled(node(&start, &Target::PickOk)));
}

/// Gerätelauf 25.12.2026 (9.12): the person presses Ctrl+S and Enter; the file is saved under the
/// suggested name. Before, Enter did nothing in this window.
#[test]
fn enter_saves_under_the_suggested_name() {
    use ultar_ui::event::{ActionKind, Key, Modifiers};
    let root = root();
    let uri = request("files://documents/Bericht.docx", Purpose::Save);
    let (mut app, fake) = app(&root, Mode::Window, Lang::De, Some(&uri));
    assert_eq!(app.ui.focused(), Some(node(&app, &Target::PickName)));
    // a name that cannot be used: Enter hands over nothing
    let field = node(&app, &Target::PickName);
    app.ui.set_text(field, "x/y.docx").unwrap();
    act(&mut app, field, ActionKind::TextChanged);
    key(&mut app, Key::Enter, Modifiers::default());
    assert!(fake.borrow().picked.is_empty() && !app.is_done());
    let field = node(&app, &Target::PickName);
    app.ui.set_text(field, "Bericht.docx").unwrap();
    act(&mut app, field, ActionKind::TextChanged);
    key(&mut app, Key::Enter, Modifiers::default());
    assert!(app.is_done());
    let choice = fake.borrow().picked[0].choice.clone().unwrap();
    assert_eq!(choice.uri, "files://documents/Bericht.docx");
}

fn picked_replace(fake: &std::rc::Rc<std::cell::RefCell<ultar_files::service::Fake>>) -> bool {
    fake.borrow().picked[0].replace
}

/// OFFEN-PLAN 9.2e: "Save here" onto a file that is there asks first; "Cancel" goes back to
/// the picker with nothing handed over, "Replace" hands the file over marked as such.
#[test]
fn save_as_onto_a_file_asks_before_it_replaces() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let root = root();
        let uri = request("files://documents/b.txt", Purpose::Save);
        let (mut app, fake) = app(&root, Mode::Window, lang, Some(&uri));
        let field = node(&app, &Target::PickName);
        assert_eq!(app.ui.error(field), None, "taken by a file: no error");
        let ok = node(&app, &Target::PickOk);
        click(&mut app, ok);
        assert!(fake.borrow().picked.is_empty() && !app.is_done(), "asked");
        assert!(app.state.dialog.is_some());
        let cancel = node(&app, &Target::DialogCancel);
        click(&mut app, cancel);
        assert!(app.state.dialog.is_none() && fake.borrow().picked.is_empty());
        assert!(!app.is_done());
        let ok = node(&app, &Target::PickOk);
        click(&mut app, ok);
        let replace = node(&app, &Target::DialogOk);
        click(&mut app, replace);
        assert!(app.is_done() && picked_replace(&fake));
        let choice = fake.borrow().picked[0].choice.clone().unwrap();
        assert_eq!(choice.path, "/data/ultar/areas/documents/b.txt");
        // Files itself changed nothing: the requester saves
        assert_eq!(std::fs::read(root.path("documents/b.txt")).unwrap(), b"b");
    }
}

/// The phone (OFFEN-PLAN 9.2b): the picker's bar stands in rows of its own; every button, the
/// name field and what the asking app gets lie inside 360 points, in all three languages.
#[test]
fn on_a_phone_the_bar_names_the_asking_app_and_stays_inside() {
    use ultar_bus::messages::filepick::with_asker;
    let root = root();
    let width = 356.0; // the work area less the ring of the frame
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        for (purpose, start, who) in [
            (Purpose::Edit, "files://documents/", "editor"),
            (
                Purpose::Save,
                "files://documents/Bericht.docx",
                "acme.notes",
            ),
        ] {
            let uri = with_asker(&request(start, purpose), who);
            let (mut app, _) = app(&root, Mode::Window, lang, Some(&uri));
            app.ui.set_size(ultar_ui::Size::new(width, 680.0)).unwrap();
            app.rebuild().unwrap();
            app.ui.layout();
            let mut targets = vec![Target::PickOk, Target::PickCancel];
            targets.extend((purpose == Purpose::Save).then_some(Target::PickName));
            for t in targets {
                let r = app.ui.rect(node(&app, &t)).unwrap();
                let inside = r.x >= 0.0 && r.x + r.w <= width && r.y + r.h <= 680.0;
                assert!(inside && r.w > 100.0, "{lang:?} {t:?} {r:?}");
            }
            let texts: Vec<(String, f32)> = (app.ui.a11y_tree().into_iter())
                .filter_map(|n| n.name.map(|l| (l, n.rect.y + n.rect.h)))
                .map(|(l, end)| (l.resolve(app.ui.translator()).to_string(), end))
                .collect();
            let name = match (who, lang) {
                ("editor", Lang::Ar) => "محرر النصوص",
                ("editor", Lang::De) => "Texteditor",
                ("editor", _) => "Text editor",
                (id, _) => id,
            };
            // the words stand above the buttons in a row of their own, not squeezed beside them
            let buttons = app.ui.rect(node(&app, &Target::PickOk)).unwrap().y;
            let said = texts.iter().find(|(t, _)| t.contains(name));
            assert!(said.is_some_and(|(_, end)| *end <= buttons), "{texts:?}");
            if let Ok(dir) = std::env::var("ULTAR_FILES_SHOTS") {
                let shot = ultar_ui::snapshot::render(&mut app.ui).unwrap();
                let png = ultar_ui::snapshot::Image::from_canvas(&shot).encode_png();
                let file = format!("files-pick-phone-{}-{who}.png", lang.code());
                let path = std::path::Path::new(&dir).join(file);
                ultar_ui::snapshot::write_atomic(&path, &png.unwrap()).unwrap();
            }
        }
    }
}

/// The window the picker opens in, and a narrow one: the name field and both buttons stand in the
/// bar beside the words, in all three languages (CI 25.12.2026, APPS-FUNKTION: "Save as" showed the
/// words alone, and nothing could be saved).
#[test]
fn in_a_window_the_bar_has_its_field_and_its_buttons() {
    use ultar_bus::messages::filepick::with_asker;
    let root = root();
    for (lang, width) in [Lang::Ar, Lang::De, Lang::En]
        .into_iter()
        .flat_map(|l| [640.0, 768.0, 1200.0].map(|w| (l, w)))
    {
        for (purpose, start) in [
            (Purpose::Edit, "files://documents/"),
            (Purpose::Save, "files://documents/Bericht.docx"),
        ] {
            let uri = with_asker(&request(start, purpose), "editor");
            let (mut app, _) = app(&root, Mode::Window, lang, Some(&uri));
            app.ui.set_size(ultar_ui::Size::new(width, 456.0)).unwrap();
            app.rebuild().unwrap();
            app.ui.layout();
            let save = purpose == Purpose::Save;
            let targets = [
                (Target::PickOk, 40.0),
                (Target::PickCancel, 40.0),
                (Target::PickName, 120.0),
            ];
            for (t, least) in &targets[..if save { 3 } else { 2 }] {
                let r = app.ui.rect(node(&app, t)).unwrap();
                let inside = r.x >= 0.0 && r.x + r.w <= width && r.y + r.h <= 456.0;
                assert!(inside && r.w >= *least, "{lang:?} {width} {t:?} {r:?}");
            }
            if let (Ok(dir), true) = (std::env::var("ULTAR_FILES_SHOTS"), save) {
                let shot = ultar_ui::snapshot::render(&mut app.ui).unwrap();
                let png = ultar_ui::snapshot::Image::from_canvas(&shot).encode_png();
                let file = format!("files-save-{}-{width}.png", lang.code());
                let path = std::path::Path::new(&dir).join(file);
                ultar_ui::snapshot::write_atomic(&path, &png.unwrap()).unwrap();
            }
        }
    }
}
