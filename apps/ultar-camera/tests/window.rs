//! The camera window with a scripted camera: photo, document scan to PDF, the faults.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use ultar_camera::app::{CameraApp, Mode, Notice, Opener};
use ultar_camera::frame::Frame;
use ultar_camera::source::{Fault, Source};
use ultar_camera::store::Places;
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::Label;
use ultar_ui::Size;

/// Pictures a test hands to the window.
#[derive(Clone, Default)]
struct Feed(Rc<RefCell<VecDeque<Vec<u8>>>>);

impl Source for Feed {
    fn take(&mut self) -> Option<Vec<u8>> {
        self.0.borrow_mut().pop_front()
    }
}

/// A dark table with a bright sheet, as a camera JPEG.
fn sheet_jpeg() -> Vec<u8> {
    let (w, h) = (640u32, 480u32);
    let mut rgb = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let inside = (110..530).contains(&x) && (70..410).contains(&y);
            let v = if inside { 225 } else { 35 };
            rgb.extend_from_slice(&[v, v, v]);
        }
    }
    Frame::new(w, h, rgb).unwrap().to_jpeg(92, false).unwrap()
}

fn root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-camera-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("media-pictures")).unwrap();
    std::fs::create_dir_all(dir.join("documents")).unwrap();
    dir
}

fn app(camera: Result<Feed, Fault>, places: Places) -> CameraApp {
    let ui = Ui::new(
        PaintEnv::new(Lang::En, ThemeKind::Dark),
        InputMode::Pointer,
        Size::new(900.0, 600.0),
        ultar_camera::i18n::translator(Lang::En),
    )
    .unwrap();
    let opener: Opener = Box::new(move || camera.clone().map(|f| Box::new(f) as Box<dyn Source>));
    CameraApp::new(ui, opener, places).unwrap()
}

fn find(app: &mut CameraApp, key: &str) -> Option<NodeId> {
    let tree = app.ui.a11y_tree();
    let node = tree.into_iter().find(|n| n.name == Some(Label::key(key)));
    node.map(|n| n.id)
}

fn act(app: &mut CameraApp, key: &str, kind: ActionKind) {
    let node = find(app, key).unwrap_or_else(|| panic!("no {key}"));
    app.actions(vec![Action { node, kind }], 1_796_133_789)
        .unwrap();
}

#[test]
fn a_photo_is_the_cameras_own_picture_in_the_pictures_folder() {
    let dir = root("photo");
    let feed = Feed::default();
    let mut app = app(Ok(feed.clone()), Places::in_areas(&dir));
    act(&mut app, "camera.shoot", ActionKind::Activated);
    assert_eq!(
        app.notice(),
        &Notice::Ready,
        "no picture yet: nothing happens"
    );
    let jpeg = sheet_jpeg();
    feed.0.borrow_mut().push_back(jpeg.clone());
    app.poll().unwrap();
    let space = Event::Key {
        key: Key::Space,
        modifiers: Modifiers::default(),
    };
    app.key(space, 1_796_133_789).unwrap();
    let name = "Foto_2026-12-01_14-03-09.jpg";
    assert_eq!(app.notice(), &Notice::Saved(name.into()));
    let saved = std::fs::read(dir.join("media-pictures/Kamera").join(name)).unwrap();
    assert_eq!(saved, jpeg, "not encoded again");
    act(&mut app, "camera.shoot", ActionKind::Activated);
    assert_eq!(
        app.notice(),
        &Notice::Saved("Foto_2026-12-01_14-03-09-2.jpg".into())
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pages_are_found_straightened_and_saved_as_one_pdf() {
    let dir = root("scan");
    let feed = Feed::default();
    let mut app = app(Ok(feed.clone()), Places::in_areas(&dir));
    act(&mut app, "camera.mode", ActionKind::Selected(1));
    assert_eq!(app.mode(), Mode::Document);
    assert!(
        find(&mut app, "camera.finish").is_none(),
        "nothing to save yet"
    );
    feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll().unwrap();
    let quad = app.sheet().expect("the sheet is found");
    assert!((quad.0[0].0 - 110.0).abs() < 12.0 && (quad.0[2].1 - 410.0).abs() < 12.0);
    act(&mut app, "camera.tone", ActionKind::Selected(2));
    act(&mut app, "camera.scan", ActionKind::Activated);
    act(&mut app, "camera.scan", ActionKind::Activated);
    assert_eq!(app.notice(), &Notice::Page(2));
    let page = &app.pages()[0];
    assert!(page.gray && page.w > 380 && page.w < 440 && page.h > 310 && page.h < 360);
    let flat = Frame::from_jpeg(&page.jpeg).unwrap();
    assert!(flat.at(flat.w / 2, flat.h / 2)[0] > 240, "white paper");
    act(&mut app, "camera.finish", ActionKind::Activated);
    let name = "Scan_2026-12-01_14-03-09.pdf";
    assert_eq!(app.notice(), &Notice::Saved(name.into()));
    assert!(app.pages().is_empty());
    let pdf = std::fs::read(dir.join("documents/Scans").join(name)).unwrap();
    assert!(pdf.starts_with(b"%PDF-1.4"));
    assert!(String::from_utf8_lossy(&pdf).contains("/Count 2"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pages_can_be_discarded_and_a_missing_folder_is_said() {
    let feed = Feed::default();
    let none = Places {
        photos: None,
        scans: None,
    };
    let mut app = app(Ok(feed.clone()), none);
    feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll().unwrap();
    act(&mut app, "camera.shoot", ActionKind::Activated);
    assert_eq!(app.notice(), &Notice::NoPlace);
    act(&mut app, "camera.mode", ActionKind::Selected(1));
    act(&mut app, "camera.scan", ActionKind::Activated);
    act(&mut app, "camera.finish", ActionKind::Activated);
    assert_eq!(app.notice(), &Notice::NoPlace);
    assert_eq!(app.pages().len(), 1, "the pages stay when saving failed");
    act(&mut app, "camera.discard", ActionKind::Activated);
    assert!(app.pages().is_empty());
}

#[test]
fn without_a_camera_the_window_says_why_and_tries_again() {
    for (fault, title) in [
        (Fault::Missing, "camera.none.title"),
        (Fault::Busy, "camera.busy.title"),
        (Fault::Denied, "camera.denied.title"),
        (Fault::Broken, "camera.broken.title"),
    ] {
        let none = Places {
            photos: None,
            scans: None,
        };
        let mut app = app(Err(fault), none);
        assert_eq!(app.fault(), Some(fault));
        let shown = app.ui.a11y_tree();
        assert!(
            shown.iter().any(|n| n.name == Some(Label::key(title))),
            "{title}"
        );
        assert!(find(&mut app, "camera.shoot").is_none());
        act(&mut app, "camera.retry", ActionKind::Activated);
        assert_eq!(app.fault(), Some(fault), "still none");
    }
}
