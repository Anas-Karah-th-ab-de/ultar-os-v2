//! "Text" in the picture viewer: the picture goes to the text recognition service (here a
//! stand-in), the lines found are outlined on the picture, the bar copies them all or as a
//! table, a click on a line copies that line, dragging marks words; what goes wrong is said.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::ocr::Read;
use ultar_i18n::Lang;
use ultar_images::app::{Command, ImagesApp, Shown};
use ultar_images::app_text::{TextCommand, TextState};
use ultar_textscan::{Reader, TextError, TextLine};
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::finger::HOLD;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{Role, Ui};
use ultar_ui::widgets::Label;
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

/// A bill: what was read of it, with the places as large as the words.
fn bill() -> Vec<TextLine> {
    let line = |text: &str, x, y, w| TextLine {
        w,
        ..line(text, x, y)
    };
    vec![
        line("Tee mit Milch", 100, 100, 260),
        line("3,50", 600, 104, 80),
        line("Kuchen vom Blech", 100, 200, 320),
    ]
}

/// A window of `size` with this text on its picture.
fn with_text(lang: Lang, size: Size, lines: Vec<TextLine>) -> ImagesApp {
    let (reader, _) = service(Ok(lines));
    let mut app = open(&root(), lang, Some(reader));
    app.ui.set_size(size).unwrap();
    app.rebuild().unwrap();
    app.command(Command::Text).unwrap();
    app
}

/// The place `p` of the picture, in the window's points.
fn on(app: &mut ImagesApp, p: (u32, u32)) -> Point {
    let (x, y) = p;
    let at = TextLine {
        x,
        y,
        ..TextLine::default()
    };
    on_line(app, &at)
}

/// Drags the pointer or a finger from one place of the picture to another.
fn drag(app: &mut ImagesApp, from: (u32, u32), to: (u32, u32), finger: bool) {
    let (from, to) = (on(app, from), on(app, to));
    let middle = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    if finger {
        app.touch(Event::TouchDown { id: 1, pos: from }).unwrap();
        for pos in [middle, to] {
            app.touch(Event::TouchMove { id: 1, pos }).unwrap();
        }
        return app.touch(Event::TouchUp { id: 1, pos: to }).unwrap();
    }
    let button = PointerButton::Primary;
    app.pointer(Event::PointerDown { pos: from, button })
        .unwrap();
    for pos in [middle, to] {
        app.pointer(Event::PointerMove { pos }).unwrap();
    }
    app.pointer(Event::PointerUp { pos: to, button }).unwrap();
}

/// Presses "Copy" (or "Copy all") and says what it copied.
fn copies(app: &mut ImagesApp, command: TextCommand) -> String {
    let node = app.text_button(command).unwrap();
    press(app, node);
    app.take_copy().unwrap()
}

fn key(app: &mut ImagesApp, key: Key, modifiers: Modifiers) {
    app.key(Event::Key { key, modifiers }).unwrap();
}

/// Whether something in the window is called `label`.
fn says(app: &mut ImagesApp, label: Label) -> bool {
    let mut tree = app.ui.a11y_tree().into_iter();
    tree.any(|n| n.name.as_ref() == Some(&label))
}

/// Whether the white sheet has the colour of the marks at `at`.
fn tinted(app: &mut ImagesApp, at: Point) -> bool {
    let canvas = ultar_ui::snapshot::render(&mut app.ui).unwrap();
    let image = ultar_ui::snapshot::Image::from_canvas(&canvas);
    let i = (at.y as usize * image.width as usize + at.x as usize) * 4;
    image.rgba[i + 2] < 220
}

fn shot(app: &mut ImagesApp, name: &str) {
    if let Ok(dir) = std::env::var("ULTAR_IMAGES_SHOTS") {
        let canvas = ultar_ui::snapshot::render(&mut app.ui).unwrap();
        let png = ultar_ui::snapshot::Image::from_canvas(&canvas).encode_png();
        let path = std::path::Path::new(&dir).join(name);
        ultar_ui::snapshot::write_atomic(&path, &png.unwrap()).unwrap();
    }
}

/// OFFEN-PLAN 5.17: words are marked on the picture itself, across its lines, with the pointer and
/// with a finger; the bar copies them then and stays as large as it was.
#[test]
fn dragging_marks_words_across_lines_and_copies_them() {
    let phone = Size::new(360.0, 760.0);
    // (so narrow that what is said takes two lines, and the buttons three)
    let small = Size::new(320.0, 640.0);
    for (size, lang, finger, name) in [
        (SIZE, Lang::En, false, "desk-en"),
        (small, Lang::De, true, "small-de"),
        (phone, Lang::De, true, "phone-de"),
        (phone, Lang::Ar, true, "phone-ar"),
    ] {
        let mut app = with_text(lang, size, bill());
        let picture = app.picture_node().unwrap();
        let place = app.ui.rect(picture).unwrap();
        assert!(says(&mut app, Label::key("textscan.copy_all")));
        // from "mit" to "vom"
        drag(&mut app, (200, 120), (270, 220), finger);
        assert_eq!(app.take_copy(), None, "marked, not copied yet");
        let marked = Label::key_count("textscan.marked", "count", 5);
        assert!(says(&mut app, marked), "{name}");
        assert!(says(&mut app, Label::key("textscan.copy")));
        assert!(!says(&mut app, Label::key("textscan.copy_all")));
        app.ui.layout();
        assert_eq!(app.ui.rect(picture).unwrap(), place, "{name}: it stays");
        shot(&mut app, &format!("images-marked-{name}.png"));
        let text = copies(&mut app, TextCommand::CopyAll);
        assert_eq!(text, "mit Milch\n3,50\nKuchen vom");
        let table = copies(&mut app, TextCommand::CopyTable);
        assert_eq!(table, "mit Milch\t3,50\nKuchen vom");
        // a tap beside the text takes the marks away
        drag(&mut app, (500, 350), (500, 350), finger);
        assert!(says(&mut app, Label::key("textscan.copy_all")));
        assert_eq!(
            copies(&mut app, TextCommand::CopyAll),
            "Tee mit Milch\n3,50\nKuchen vom Blech"
        );
    }
}

#[test]
fn marks_lie_as_the_text_does_turned_slanted_and_from_the_right() {
    // a slanted sheet: the lines rise by 10 degrees
    let slanted = |text: &str, x, y| TextLine {
        w: 270,
        h: 86,
        turn: 3500,
        ..line(text, x, y)
    };
    let lines = vec![
        slanted("شاي بالنعناع ساخن", 400, 80),
        slanted("كعك طازج اليوم", 416, 160),
    ];
    let mut app = with_text(Lang::Ar, SIZE, lines.clone());
    for _ in 0..4 {
        // from the first word on the right to the first of the next line
        drag(&mut app, (650, 100), (660, 180), false);
        let text = copies(&mut app, TextCommand::CopyAll);
        assert_eq!(text, "شاي بالنعناع ساخن\nكعك");
        // the picture is turned; what is marked lies on the same words, for the eye and the reader
        app.command(Command::Turn).unwrap();
        assert!(says(&mut app, Label::key("textscan.copy")));
        let (first, last) = (on(&mut app, (650, 100)), on(&mut app, (450, 215)));
        assert!(tinted(&mut app, first), "{first:?}");
        assert!(!tinted(&mut app, last), "{last:?}");
        let line = on_line(&mut app, &lines[0]);
        let name = Some(Label::data(&lines[0].text));
        let tree = app.ui.a11y_tree();
        let there = tree.iter().find(|n| n.name == name).unwrap();
        let far = there.rect.center();
        let far = (far.x - line.x).hypot(far.y - line.y);
        assert!(far < 2.0, "{line:?} {:?}", there.rect);
    }
    // along a line, to the left
    drag(&mut app, (650, 100), (540, 122), false);
    assert_eq!(copies(&mut app, TextCommand::CopyAll), "شاي بالنعناع");
    shot(&mut app, "images-marked-slanted-ar.png");
}

/// Beside the text a drag moves the picture as before; two fingers mark nothing.
#[test]
fn beside_the_text_the_picture_is_moved() {
    for finger in [false, true] {
        let mut app = with_text(Lang::En, SIZE, bill());
        for _ in 0..3 {
            app.command(Command::ZoomIn).unwrap();
        }
        let before = on(&mut app, (400, 300));
        drag(&mut app, (400, 300), (380, 280), finger);
        let after = on(&mut app, (400, 300));
        assert!(after.x < before.x - 5.0, "{before:?} {after:?}");
        assert!(says(&mut app, Label::key("textscan.copy_all")));
        // on the text it stays where it is
        drag(&mut app, (270, 220), (400, 220), finger);
        assert_eq!(on(&mut app, (400, 300)), after);
        assert_eq!(copies(&mut app, TextCommand::CopyAll), "vom Blech");
    }
    let mut app = with_text(Lang::En, SIZE, bill());
    let (a, b) = (on(&mut app, (150, 120)), on(&mut app, (400, 220)));
    for (id, pos) in [(1, a), (2, b)] {
        app.touch(Event::TouchDown { id, pos }).unwrap();
    }
    let pos = Point::new(b.x + 40.0, b.y);
    app.touch(Event::TouchMove { id: 2, pos }).unwrap();
    for (id, pos) in [(1, a), (2, pos)] {
        app.touch(Event::TouchUp { id, pos }).unwrap();
    }
    assert_eq!(app.take_copy(), None);
    assert!(says(&mut app, Label::key("textscan.copy_all")));
}

#[test]
fn a_long_press_marks_a_word() {
    let mut app = with_text(Lang::De, SIZE, bill());
    let pos = on(&mut app, (260, 220));
    app.touch(Event::TouchDown { id: 1, pos }).unwrap();
    // (the window asks again soon while the finger rests)
    let wait = app.wait(Duration::from_secs(9));
    assert!(wait < Duration::from_millis(100), "{wait:?}");
    assert!(!app.poll().unwrap());
    std::thread::sleep(HOLD + Duration::from_millis(20));
    assert!(app.poll().unwrap());
    app.touch(Event::TouchUp { id: 1, pos }).unwrap();
    assert_eq!(app.take_copy(), None);
    assert_eq!(copies(&mut app, TextCommand::CopyAll), "vom");
}

#[test]
fn the_keyboard_and_a_screen_reader_pick_lines() {
    let mut app = with_text(Lang::En, SIZE, bill());
    let picture = app.picture_node().unwrap();
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    key(&mut app, Key::Char('c'), ctrl);
    assert_eq!(app.take_copy(), None, "no line is chosen yet");
    for _ in 0..3 {
        key(&mut app, Key::ArrowDown, Modifiers::NONE);
    }
    assert_eq!(app.ui.focused(), Some(picture), "the reader says the line");
    key(&mut app, Key::Enter, Modifiers::NONE);
    assert_eq!(app.take_copy().as_deref(), Some("Kuchen vom Blech"));
    key(&mut app, Key::Char('a'), ctrl);
    key(&mut app, Key::Char('c'), ctrl);
    let all = "Tee mit Milch\n3,50\nKuchen vom Blech";
    assert_eq!(app.take_copy().as_deref(), Some(all));
    // every line lies where it is seen and is pressed as a button
    let middle = on_line(&mut app, &bill()[1]);
    let tree = app.ui.a11y_tree();
    let name = Some(Label::data("3,50"));
    let line = tree.iter().find(|n| n.name == name).unwrap();
    assert_eq!((line.id, line.role), (picture, Role::Button));
    let at = line.rect.center();
    assert!((at.x - middle.x).hypot(at.y - middle.y) < 2.0);
    app.ui.a11y_press(line.id, line.part);
    let pressed = app.ui.take_actions();
    app.actions(pressed).unwrap();
    assert_eq!(app.take_copy().as_deref(), Some("3,50"));
    // the marks go first, then the text; the arrows to the side still change the picture
    key(&mut app, Key::Char('a'), ctrl);
    key(&mut app, Key::Escape, Modifiers::NONE);
    assert!(says(&mut app, Label::key("textscan.copy_all")));
    key(&mut app, Key::Escape, Modifiers::NONE);
    assert_eq!(app.text(), &TextState::Off);
    let tree = app.ui.a11y_tree();
    let mut lines = tree.iter().filter(|n| n.id == picture && n.part.is_some());
    assert!(lines.next().is_none());
    key(&mut app, Key::ArrowRight, Modifiers::NONE); // physical
    assert_eq!(app.position().unwrap().0, "z.png");
}

/// "Black out" takes over what is marked; nothing is copied while it is chosen.
#[test]
fn marked_words_are_taken_over_to_be_blacked_out() {
    let mut app = with_text(Lang::En, SIZE, bill());
    drag(&mut app, (110, 120), (210, 120), false);
    let node = app.text_button(TextCommand::Black).unwrap();
    press(&mut app, node);
    assert_eq!(app.black_marks(), Some(2), "Tee, mit");
    drag(&mut app, (110, 120), (110, 120), false);
    assert_eq!(app.black_marks(), Some(1), "a tap takes one back");
    assert_eq!(app.take_copy(), None);
    key(&mut app, Key::Enter, Modifiers::NONE);
    let Shown::Picture(picture) = app.shown() else {
        panic!("{:?}", app.shown());
    };
    let (kept, gone) = (picture.pixel(110, 120), picture.pixel(200, 120));
    assert_eq!((kept[0], gone[0]), (250, 0));
}
