//! "Scan text" on a picture (OFFEN-PLAN 5.2b): the entry in its menu, the dialog that reads it (the
//! service is a stand-in here) and what goes to the clipboard. `ULTAR_FILES_OUT=<dir>` writes
//! pictures of the window.

mod common;

use common::*;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::ocr::Read;
use ultar_files::action::{Command, Target};
use ultar_files::model::Dialog;
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_textscan::{Reader, TextError, TextLine};
use ultar_ui::event::{ActionKind, Key, Modifiers, PointerButton};
use ultar_ui::ui::{NodeId, Role};
use ultar_ui::widgets::Label;

/// A receipt 600 x 200 with something dark on it.
fn receipt() -> Vec<u8> {
    let (w, h) = (600_usize, 200_usize);
    let dark = |x: usize, y: usize| y % 50 > 20 && y % 50 < 40 && !(200..=400).contains(&x);
    let pixel = |i: usize| [if dark(i % w, i / w) { 30 } else { 250 }; 3];
    let rgb: Vec<u8> = (0..w * h).flat_map(pixel).collect();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().expect("header");
    writer.write_image_data(&rgb).expect("pixels");
    writer.finish().expect("end");
    out
}

fn read() -> Vec<TextLine> {
    let line = |(text, x, y): (&str, u32, u32)| TextLine {
        text: text.to_owned(),
        x,
        y,
        w: 160,
        h: 20,
        sure: 95,
        ..TextLine::default()
    };
    let lines = [
        ("Tee", 10, 20),
        ("3,50", 420, 21),
        ("Kaffee", 10, 70),
        ("4,20", 420, 70),
    ];
    lines.map(line).to_vec()
}

/// The app at the pictures, its text reader answering with one answer after the other.
fn shown(root: &Root, lang: Lang, answers: Vec<Result<Vec<TextLine>, TextError>>) -> App {
    root.write("documents/Beleg.png", &receipt());
    root.write("documents/Notiz.txt", b"x");
    let uri = Some("files://documents");
    let (mut app, _) = app(root, Mode::Window, lang, uri);
    let answers = Mutex::new(answers.into_iter());
    let reader: Arc<Reader> = Arc::new(move |asked: Read| {
        let there = asked.data.len() > 100 && !asked.screen;
        assert!(there, "the picture goes with the question, no screenshot");
        let next = answers.lock().expect("answers").next();
        next.unwrap_or(Err(TextError::Failed))
    });
    app.set_text_reader(Some(reader));
    app
}

/// The button called `key`.
fn named(app: &mut App, key: &str) -> Option<NodeId> {
    let label = Label::key(key);
    let mut tree = app.ui.a11y_tree().into_iter();
    tree.find(|n| n.role == Role::Button && n.name.as_ref() == Some(&label))
        .map(|n| n.id)
}

fn press(app: &mut App, key: &str) {
    let id = named(app, key).unwrap_or_else(|| panic!("no button {key}"));
    click(app, id);
}

fn choose(app: &mut App, name: &str) {
    app.state.selected = vec![name.to_owned()];
    app.rebuild().expect("rebuild");
    let item = node(app, &Target::Item(name.into()));
    act(app, item, ActionKind::MenuChosen(Command::ScanText.id()));
}

fn picture(app: &mut App, name: &str) {
    let Some(dir) = std::env::var_os("ULTAR_FILES_OUT") else {
        return;
    };
    let canvas = ultar_ui::snapshot::render(&mut app.ui).expect("render");
    let png = ultar_ui::snapshot::Image::from_canvas(&canvas).encode_png();
    let path = std::path::Path::new(&dir).join(format!("{name}.png"));
    std::fs::write(path, png.expect("png")).expect("write");
}

#[test]
fn the_text_of_a_picture_is_shown_and_copied() {
    for lang in [Lang::De, Lang::Ar, Lang::En] {
        let root = Root::new();
        let mut app = shown(&root, lang, vec![Ok(read())]);
        // by its menu, as a person does it
        let item = node(&app, &Target::Item("Beleg.png".into()));
        click(&mut app, item);
        let item = node(&app, &Target::Item("Beleg.png".into()));
        click_with(
            &mut app,
            item,
            Modifiers::default(),
            PointerButton::Secondary,
        );
        let menu = ultar_files::view::item_menu(&app.state).items;
        let mut usable = menu.iter().filter(|i| !i.disabled);
        let at = usable.position(|i| i.id == Command::ScanText.id());
        let way = std::iter::repeat_n(Key::ArrowDown, at.expect("the entry") + 1);
        for next in way.chain([Key::Enter]) {
            key(&mut app, next, Modifiers::default());
        }
        let picture_of = match &app.state.dialog {
            Some(Dialog::Text(loc)) => loc.name(),
            _ => None,
        };
        assert_eq!(picture_of, Some("Beleg.png"));
        picture(&mut app, &format!("files-text-{}", lang.code()));
        // Enter copies everything
        key(&mut app, Key::Enter, Modifiers::default());
        assert_eq!(app.take_copied(), ["Tee\n3,50\nKaffee\n4,20"]);
        press(&mut app, "textscan.copy_table");
        assert_eq!(app.take_copied(), ["Tee\t3,50\nKaffee\t4,20"]);
        assert!(app.take_copied().is_empty(), "offered once");
        press(&mut app, "textscan.close");
        assert!(app.state.dialog.is_none());
    }
}

#[test]
fn a_busy_service_is_asked_again_and_escape_closes() {
    let root = Root::new();
    let answers = vec![Err(TextError::Busy), Ok(read())];
    let mut app = shown(&root, Lang::En, answers);
    choose(&mut app, "Beleg.png");
    assert!(named(&mut app, "textscan.copy_all").is_none());
    press(&mut app, "textscan.again");
    assert!(named(&mut app, "textscan.copy_all").is_some());
    key(&mut app, Key::Escape, Modifiers::default());
    assert!(app.state.dialog.is_none());
}

#[test]
fn only_one_picture_has_the_entry() {
    let root = Root::new();
    let mut app = shown(&root, Lang::De, Vec::new());
    let select = |app: &mut App, names: &[&str]| {
        app.state.selected = names.iter().map(|n| (*n).to_owned()).collect();
        ultar_files::update::scannable(&app.state)
    };
    assert!(select(&mut app, &["Beleg.png"]));
    assert!(!select(&mut app, &["Notiz.txt"]));
    assert!(!select(&mut app, &["Beleg.png", "Notiz.txt"]));
    assert!(!select(&mut app, &[]));
    // chosen for something else it reads nothing
    choose(&mut app, "Notiz.txt");
    assert!(app.state.dialog.is_none());
}
