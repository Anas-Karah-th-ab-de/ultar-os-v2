//! A file whose name is meant to be read as another one: a mark of direction that nobody sees
//! puts its ending in front, and `Bild.jpg.exe` reads `exe.Bild.jpg`. Files shows the marks
//! wherever the name stands – in its lists, its questions and as the picker of another app.
mod common;

use common::*;
use ultar_bus::messages::filepick::{request_uri, Purpose};
use ultar_bus::messages::mesh::DeviceKind;
use ultar_files::action::Target;
use ultar_files::fs::AreaId;
use ultar_files::model::Dialog;
use ultar_files::service::{Device, Mounted};
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::snapshot::render;

/// A program: a mark at the beginning and one before its ending.
const STRANGE: &str = "\u{200F}Bild.jpg\u{200F}.exe";
/// The same with the marks to be seen.
const SEEN: &str = "\u{FFFD}Bild.jpg\u{FFFD}.exe";
/// A name without any: it stands as it always did.
const PLAIN: &str = "صورة 1.jpg";

fn root() -> Root {
    let root = Root::new();
    root.write(&format!("documents/{STRANGE}"), b"MZ");
    root.write(&format!("documents/{PLAIN}"), b"x");
    root.write("documents/\u{61C}Reise\u{200E}/x.txt", b"x");
    root
}

/// The texts the window draws.
fn drawn(app: &mut App) -> Vec<String> {
    app.ui.layout();
    let (_, seen) = ultar_ui::audit::record(|| render(&mut app.ui).unwrap());
    seen.texts.into_iter().map(|t| t.text).collect()
}

/// The marks stand in no name that is drawn, and they are to be seen in it (a tile cuts a name
/// off behind the second one).
fn shown_in(app: &mut App, place: &str) {
    let texts = drawn(app);
    let hidden = ['\u{200E}', '\u{200F}', '\u{61C}'];
    let strange = texts.iter().find(|t| t.contains(hidden));
    assert_eq!(strange, None, "{place}");
    let seen = |t: &String| t.contains("\u{FFFD}Bild.jpg\u{FFFD}");
    assert!(texts.iter().any(seen), "{place}: {texts:?}");
}

#[test]
fn a_list_shows_the_marks_in_a_name_and_leaves_the_others_alone() {
    let root = root();
    for (mode, uri) in [
        (Mode::Window, "files://documents/".to_owned()),
        // the window in which another app lets the person choose a file
        (
            Mode::Window,
            request_uri("files://documents/", Purpose::File, &"0a".repeat(16)).unwrap(),
        ),
    ] {
        let (mut app, _) = app(&root, mode, Lang::De, Some(&uri));
        shown_in(&mut app, "tiles");
        let view = node(&app, &Target::ViewMode);
        click(&mut app, view);
        shown_in(&mut app, "list");
        let plain = ultar_ui::text::isolate(PLAIN);
        assert!(drawn(&mut app).contains(&plain));
        // chosen, it is the file it is
        let folder = node(&app, &Target::ViewMode);
        click(&mut app, folder);
        let tile = node(&app, &Target::Item(STRANGE.into()));
        click(&mut app, tile);
        assert_eq!(app.state.selected, [STRANGE]);
    }
}

#[test]
fn a_question_names_the_file_with_its_marks() {
    let root = root();
    let file = loc(AreaId::Documents, &[STRANGE]);
    let title = |dialog: Dialog| {
        let start = Some("files://documents/");
        let (mut app, _) = app(&root, Mode::Window, Lang::De, start);
        app.state.dialog = Some(dialog);
        app.rebuild().unwrap();
        // (the tiles behind it have the name, too: the question is what holds more than the name)
        let texts = drawn(&mut app).into_iter();
        let more = |t: &String| t.contains("Bild") && t.chars().count() > SEEN.chars().count() + 2;
        texts.filter(more).collect::<Vec<_>>()
    };
    for dialog in [
        Dialog::Rename(file.clone()),
        Dialog::Properties(file.clone()),
        Dialog::Replace(file.clone()),
        Dialog::Password(file.clone(), None, false),
    ] {
        let asked = title(dialog.clone());
        assert_eq!(asked.len(), 1, "{dialog:?}: {asked:?}");
        assert!(asked[0].contains(SEEN), "{dialog:?}: {asked:?}");
    }
}

/// The folders on the way are names as well.
#[test]
fn the_way_to_a_folder_shows_the_marks_in_it() {
    let root = root();
    let (mut app, _) = app(&root, Mode::Window, Lang::De, Some("files://documents/"));
    let folder = node(&app, &Target::Item("\u{61C}Reise\u{200E}".into()));
    double_click(&mut app, folder);
    assert_eq!(app.state.folder.parts, ["\u{61C}Reise\u{200E}"]);
    let texts = drawn(&mut app);
    let named: Vec<_> = texts.iter().filter(|t| t.contains("Reise")).collect();
    assert!(!named.is_empty(), "{texts:?}");
    let seen = |t: &&String| t.contains("\u{FFFD}Reise\u{FFFD}");
    assert!(named.iter().all(seen), "{named:?}");
}

/// A stick that was found, a device somebody else named: their names stand in the sidebar.
#[test]
fn the_names_of_drives_and_devices_hide_nothing() {
    let root = root();
    let strange = "FOTOS\u{202E}PYEK\u{200B}\u{7}";
    let seen = "FOTOS\u{FFFD}PYEK\u{FFFD}\u{FFFD}";
    for (name, seen) in [(strange, seen), ("قرص أنس", "قرص أنس")] {
        let (mut app, fake) = app(&root, Mode::Window, Lang::De, Some("files://documents/"));
        fake.borrow_mut().mesh.devices = vec![Device {
            id: "pc".into(),
            name: name.into(),
            kind: DeviceKind::Phone,
            reachable: true,
        }];
        let stick = Mounted {
            label: name.into(),
            ..usb()
        };
        fake.borrow_mut().drive_states.push_back(vec![stick]);
        app.poll().unwrap();
        assert_eq!(app.state.drives[0].name, seen);
        assert_eq!(app.send_targets()[0].name, seen);
        let texts = drawn(&mut app);
        let hidden = |t: &&String| t.contains(['\u{202E}', '\u{200B}', '\u{7}']);
        assert_eq!(texts.iter().find(hidden), None);
        assert!(texts.iter().any(|t| t.contains(seen)), "{texts:?}");
    }
}
