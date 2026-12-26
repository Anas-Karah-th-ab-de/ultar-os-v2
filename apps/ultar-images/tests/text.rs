//! "Text" in the picture viewer: the picture goes to the text recognition service (here a
//! stand-in), the lines found are outlined on the picture, the bar copies them all or as a
//! table, a click on a line copies that line; what goes wrong is said.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use ultar_bus::messages::ocr::Read;
use ultar_i18n::Lang;
use ultar_images::app::{Command, ImagesApp};
use ultar_images::app_text::{TextCommand, TextState};
use ultar_textscan::{Reader, TextError, TextLine};
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::{Point, Size};

static N: AtomicU32 = AtomicU32::new(0);
const SIZE: Size = Size {
    w: 1000.0,
    h: 700.0,
};

fn root() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ultar-images-text-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("documents")).unwrap();
    // a white sheet, 800 x 400, and a second picture
    image::RgbImage::from_pixel(800, 400, image::Rgb([250, 250, 250]))
        .save(dir.join("documents/receipt.png"))
        .unwrap();
    image::RgbImage::from_pixel(64, 64, image::Rgb([20, 20, 20]))
        .save(dir.join("documents/z.png"))
        .unwrap();
    dir
}

fn line(text: &str, x: u32, y: u32) -> TextLine {
    TextLine {
        text: text.into(),
        x,
        y,
        w: 200,
        h: 40,
        sure: 95,
        ..TextLine::default()
    }
}

/// The pictures a service was handed.
type Seen = Arc<Mutex<Vec<Vec<u8>>>>;

/// A service that answers `answer` and keeps the pictures it was handed.
fn service(answer: Result<Vec<TextLine>, TextError>) -> (Arc<Reader>, Seen) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = seen.clone();
    let reader: Arc<Reader> = Arc::new(move |asked: Read| {
        keep.lock().unwrap().push(asked.data);
        answer.clone()
    });
    (reader, seen)
}

fn open(root: &Path, lang: Lang, reader: Option<Arc<Reader>>) -> ImagesApp {
    let ui = Ui::new(
        PaintEnv::new(lang, ThemeKind::Dark),
        InputMode::Pointer,
        SIZE,
        ultar_images::i18n::translator(lang),
    )
    .unwrap();
    let uri = Some("files://documents/receipt.png");
    let mut app = ImagesApp::with(ui, root.to_path_buf(), uri, true).unwrap();
    if let Some(reader) = reader {
        app.set_reader(reader).unwrap();
    }
    app.ui.layout();
    app
}

fn press(app: &mut ImagesApp, node: ultar_ui::ui::NodeId) {
    app.actions(vec![Action {
        node,
        kind: ActionKind::Activated,
    }])
    .unwrap();
    app.ui.layout();
}

fn receipt() -> Vec<TextLine> {
    vec![
        line("شاي", 100, 100),
        line("3,50", 500, 104),
        line("Total", 100, 300),
        line("   ", 100, 360),
    ]
}

#[test]
fn text_is_read_outlined_and_copied() {
    let root = root();
    let (reader, seen) = service(Ok(receipt()));
    let mut app = open(&root, Lang::En, Some(reader));
    assert_eq!(app.text(), &TextState::Off);
    assert!(app.enabled(Command::Text));
    let node = app.button(Command::Text).unwrap();
    press(&mut app, node);
    // the service got one JPEG of the picture, and the empty line is dropped
    let sent = seen.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    let jpeg = image::load_from_memory(&sent[0]).unwrap();
    assert_eq!((jpeg.width(), jpeg.height()), (800, 400));
    let TextState::Lines(lines) = app.text().clone() else {
        panic!("{:?}", app.text());
    };
    assert_eq!(lines.len(), 3);
    // the lines are outlined in the accent colour on the picture
    let img =
        ultar_ui::snapshot::Image::from_canvas(&ultar_ui::snapshot::render(&mut app.ui).unwrap());
    let accent = app
        .ui
        .env()
        .palette()
        .get(ultar_ui::tokens::ColorRole::Accent);
    let marked = img
        .rgba
        .chunks(4)
        .filter(|p| p[0] == accent.r && p[1] == accent.g && p[2] == accent.b)
        .count();
    assert!(marked > 1500, "{marked} outline pixels");
    if let Ok(dir) = std::env::var("ULTAR_IMAGES_SHOTS") {
        let png = img.encode_png().unwrap();
        let path = std::path::Path::new(&dir).join("images-text-en.png");
        ultar_ui::snapshot::write_atomic(&path, &png).unwrap();
    }
    // everything, and as a table (cells of one row separated by tabs)
    let node = app.text_button(TextCommand::CopyAll).unwrap();
    press(&mut app, node);
    assert_eq!(app.take_copy().as_deref(), Some("شاي\n3,50\nTotal"));
    assert_eq!(app.take_copy(), None);
    let node = app.text_button(TextCommand::CopyTable).unwrap();
    press(&mut app, node);
    assert_eq!(app.take_copy().as_deref(), Some("شاي\t3,50\nTotal"));
    // closing puts the text away; T reads again
    let node = app.text_button(TextCommand::Close).unwrap();
    press(&mut app, node);
    assert_eq!(app.text(), &TextState::Off);
    assert!(app.text_button(TextCommand::CopyAll).is_none());
    app.key(Event::Key {
        key: Key::Char('t'),
        modifiers: Modifiers::default(),
    })
    .unwrap();
    assert!(matches!(app.text(), TextState::Lines(_)));
    assert_eq!(seen.lock().unwrap().len(), 2);
}

/// The middle of a line of the picture, in the window's points.
fn on_line(app: &mut ImagesApp, line: &TextLine) -> Point {
    app.ui.layout();
    let node = app.picture_node().unwrap();
    let r = app.ui.rect(node).unwrap();
    let area = ((r.w).round() as u32, (r.h).round() as u32);
    let middle = (
        line.x as f32 + line.w as f32 / 2.0,
        line.y as f32 + line.h as f32 / 2.0,
    );
    let at = app.view().place((800, 400), area, middle);
    Point::new(r.x + at.0, r.y + at.1)
}

fn click_at(app: &mut ImagesApp, down: Point, up: Point) {
    app.pointer(Event::PointerDown {
        pos: down,
        button: PointerButton::Primary,
    })
    .unwrap();
    app.pointer(Event::PointerUp {
        pos: up,
        button: PointerButton::Primary,
    })
    .unwrap();
}

#[test]
fn a_click_on_a_line_copies_it_also_turned_and_zoomed() {
    let root = root();
    let (reader, _) = service(Ok(receipt()));
    let mut app = open(&root, Lang::De, Some(reader));
    app.command(Command::Text).unwrap();
    let lines = receipt();
    let at = on_line(&mut app, &lines[1]);
    click_at(&mut app, at, at);
    assert_eq!(app.take_copy().as_deref(), Some("3,50"));
    // beside every line: nothing
    let beside = Point::new(at.x, at.y + 80.0);
    click_at(&mut app, beside, beside);
    assert_eq!(app.take_copy(), None);
    // a drag is no click
    click_at(&mut app, at, Point::new(at.x + 30.0, at.y));
    assert_eq!(app.take_copy(), None);
    // turned and larger, the line is still where its outline is
    app.command(Command::Turn).unwrap();
    app.command(Command::ZoomIn).unwrap();
    let at = on_line(&mut app, &lines[0]);
    click_at(&mut app, at, at);
    assert_eq!(app.take_copy().as_deref(), Some("شاي"));
    // another picture: its text is not read yet
    app.command(Command::Next).unwrap();
    assert_eq!(app.text(), &TextState::Off);
}

#[test]
fn no_text_and_every_failure_are_said() {
    let root = root();
    let (reader, _) = service(Ok(Vec::new()));
    let mut app = open(&root, Lang::En, Some(reader));
    app.command(Command::Text).unwrap();
    assert_eq!(app.text(), &TextState::Lines(Vec::new()));
    // nothing to copy: only Close
    assert!(app.text_button(TextCommand::CopyAll).is_none());
    assert!(app.text_button(TextCommand::Close).is_some());
    for error in [
        TextError::NoService,
        TextError::Resting,
        TextError::NoModels,
        TextError::Busy,
        TextError::Failed,
    ] {
        let (reader, _) = service(Err(error));
        let mut app = open(&root, Lang::Ar, Some(reader));
        app.command(Command::Text).unwrap();
        assert_eq!(app.text(), &TextState::Failed(error));
        // the message is in the catalogue of every language
        for lang in [Lang::Ar, Lang::En, Lang::De] {
            assert!(
                ultar_images::i18n::translator(lang).has(error.key()),
                "{error:?}"
            );
        }
        // it can be tried again
        assert!(app.enabled(Command::Text));
    }
    // without the service the command is there but cannot be used
    let app = open(&root, Lang::En, None);
    assert!(!app.enabled(Command::Text));
    assert!(app.ui.is_disabled(app.button(Command::Text).unwrap()));
}

#[test]
fn the_answer_arrives_from_the_reading_thread() {
    let root = root();
    let (reader, _) = service(Ok(receipt()));
    let ui = Ui::new(
        PaintEnv::new(Lang::En, ThemeKind::Dark),
        InputMode::Pointer,
        SIZE,
        ultar_images::i18n::translator(Lang::En),
    )
    .unwrap();
    let uri = Some("files://documents/receipt.png");
    let mut app = ImagesApp::new(ui, root.clone(), uri, Default::default()).unwrap();
    app.set_reader(reader).unwrap();
    let wait = |app: &mut ImagesApp, done: &dyn Fn(&ImagesApp) -> bool| {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !done(app) {
            assert!(std::time::Instant::now() < end, "never arrived");
            app.poll().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    wait(&mut app, &|a| a.enabled(Command::Text));
    app.command(Command::Text).unwrap();
    assert_eq!(app.text(), &TextState::Reading);
    assert!(!app.enabled(Command::Text));
    wait(&mut app, &|a| a.text() != &TextState::Reading);
    assert!(matches!(app.text(), TextState::Lines(l) if l.len() == 3));
}
