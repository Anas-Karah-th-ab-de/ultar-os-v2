//! The gallery of the camera window (OFFEN-PLAN 11.7): the newest shot beside the main button,
//! the gallery with small pictures of photos and videos, a shot opened in Images or Media.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use ultar_camera::app::{CameraApp, Opener, Wish};
use ultar_camera::frame::Frame;
use ultar_camera::gallery::{Kind, Reader};
use ultar_camera::source::Source;
use ultar_camera::store::Places;
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::Label;
use ultar_ui::Size;

const WALL: u64 = 1_796_133_789;

#[derive(Clone, Default)]
struct Feed(Rc<RefCell<VecDeque<Vec<u8>>>>);

impl Source for Feed {
    fn take(&mut self) -> Option<Vec<u8>> {
        self.0.borrow_mut().pop_front()
    }
}

/// A picture of one colour, as the camera sends it.
fn jpeg(v: u8) -> Vec<u8> {
    let (w, h) = (320u32, 240u32);
    let rgb = vec![v; (w * h * 3) as usize];
    Frame::new(w, h, rgb).unwrap().to_jpeg(90, false).unwrap()
}

fn root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-camgal-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for area in ["media-pictures", "media-videos", "documents"] {
        std::fs::create_dir_all(dir.join(area)).unwrap();
    }
    dir
}

fn app(feed: &Feed, dir: &std::path::Path) -> CameraApp {
    let ui = Ui::new(
        PaintEnv::new(Lang::En, ThemeKind::Dark),
        InputMode::Pointer,
        Size::new(900.0, 600.0),
        ultar_camera::i18n::translator(Lang::En),
    )
    .unwrap();
    let feed = feed.clone();
    let opener: Opener = Box::new(move |_| Ok(Box::new(feed.clone()) as Box<dyn Source>));
    CameraApp::new(ui, opener, Places::in_areas(dir)).unwrap()
}

fn named(app: &mut CameraApp, name: &Label) -> Option<NodeId> {
    let tree = app.ui.a11y_tree();
    tree.into_iter()
        .find(|n| n.name.as_ref() == Some(name))
        .map(|n| n.id)
}

fn find(app: &mut CameraApp, key: &str) -> Option<NodeId> {
    named(app, &Label::key(key))
}

/// With `ULTAR_CAMERA_OUT` set, the window as a picture (to look at by hand).
fn dump(app: &mut CameraApp, name: &str) {
    if let Ok(dir) = std::env::var("ULTAR_CAMERA_OUT") {
        use ultar_ui::snapshot::{render, Image};
        let png = Image::from_canvas(&render(&mut app.ui).unwrap()).encode_png();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join(format!("{name}.png")),
            png.unwrap(),
        )
        .unwrap();
    }
}

fn act_on(app: &mut CameraApp, node: NodeId, kind: ActionKind) {
    app.actions(vec![Action { node, kind }], WALL, Instant::now())
        .unwrap();
}

fn act(app: &mut CameraApp, key: &str) {
    let node = find(app, key).unwrap_or_else(|| panic!("no {key}"));
    act_on(app, node, ActionKind::Activated);
}

#[test]
fn a_photo_is_shown_beside_the_button_and_opens_in_images() {
    let dir = root("photo");
    let feed = Feed::default();
    let mut app = app(&feed, &dir);
    assert!(find(&mut app, "camera.last").is_none(), "nothing taken yet");
    assert!(find(&mut app, "camera.gallery").is_some());
    feed.0.borrow_mut().push_back(jpeg(200));
    app.poll(Instant::now()).unwrap();
    act(&mut app, "camera.shoot");
    // the newest shot is beside the button: a click on it opens the gallery
    let last = find(&mut app, "camera.last").expect("the newest shot");
    dump(&mut app, "camera-bar");
    app.ui.layout();
    let pos = app.ui.rect(last).unwrap().center();
    app.pointer(Event::PointerUp {
        pos,
        button: PointerButton::Primary,
    })
    .unwrap();
    assert!(app.gallery_open());
    dump(&mut app, "camera-gallery");
    assert_eq!(app.shots().len(), 1);
    let name = "Foto_2026-12-01_14-03-09.jpg";
    let tile = named(&mut app, &Label::data(name)).expect("a tile");
    act_on(&mut app, tile, ActionKind::Activated);
    assert_eq!(
        app.take_wish(),
        Some(Wish::Open {
            app: "images",
            uri: format!("files://media-pictures/Kamera/{name}"),
        })
    );
    // Escape returns to the camera; Space takes nothing while the gallery shows
    let key = |key| Event::Key {
        key,
        modifiers: Modifiers::NONE,
    };
    app.show_gallery(true).unwrap();
    app.key(key(Key::Space), WALL, Instant::now()).unwrap();
    assert_eq!(app.shots().len(), 1);
    app.key(key(Key::Escape), WALL, Instant::now()).unwrap();
    assert!(!app.gallery_open());
    assert!(find(&mut app, "camera.shoot").is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_video_shows_its_first_picture_and_opens_in_media() {
    let dir = root("video");
    let feed = Feed::default();
    let mut app = app(&feed, &dir);
    let mode = find(&mut app, "camera.mode").unwrap();
    act_on(&mut app, mode, ActionKind::Selected(1));
    let start = Instant::now();
    feed.0.borrow_mut().push_back(jpeg(40));
    app.poll(start).unwrap();
    app.shoot(WALL, start).unwrap();
    assert!(app.recording());
    let gallery = find(&mut app, "camera.gallery").unwrap();
    assert!(app.ui.is_disabled(gallery), "not while recording");
    app.show_gallery(true).unwrap();
    assert!(!app.gallery_open());
    feed.0.borrow_mut().push_back(jpeg(40));
    app.poll(start + Duration::from_secs(1)).unwrap();
    app.stop_recording(start + Duration::from_secs(2)).unwrap();
    act(&mut app, "camera.gallery");
    assert!(app.gallery_open());
    let shot = app.shots()[0].clone();
    assert_eq!(shot.kind, Kind::Video);
    let thumb = Reader::default().thumb(&shot).expect("the first picture");
    assert!(thumb.rgba()[0] < 70, "the dark picture recorded");
    let tile = named(&mut app, &Label::data(&shot.name())).unwrap();
    act_on(&mut app, tile, ActionKind::Activated);
    let Some(Wish::Open { app: opener, uri }) = app.take_wish() else {
        panic!("no wish");
    };
    assert_eq!(opener, "media");
    assert!(uri.starts_with("files://media-videos/Kamera/Video_") && uri.ends_with(".avi"));
    act(&mut app, "camera.gallery.back");
    assert!(!app.gallery_open());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_empty_gallery_says_so() {
    let dir = root("empty");
    let feed = Feed::default();
    let mut app = app(&feed, &dir);
    act(&mut app, "camera.gallery");
    assert!(app.gallery_open());
    assert!(find(&mut app, "camera.gallery.empty").is_some());
    std::fs::remove_dir_all(dir).unwrap();
}
