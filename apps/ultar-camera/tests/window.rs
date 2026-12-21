//! The camera window with a scripted camera: photo, document scan to PDF, the faults.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use ultar_camera::app::{CameraApp, Mode, Notice, Opener, Wish};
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
    std::fs::create_dir_all(dir.join("media-videos")).unwrap();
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
    app.actions(vec![Action { node, kind }], 1_796_133_789, Instant::now())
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
    app.poll(Instant::now()).unwrap();
    let space = Event::Key {
        key: Key::Space,
        modifiers: Modifiers::default(),
    };
    app.key(space, 1_796_133_789, Instant::now()).unwrap();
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
    act(&mut app, "camera.mode", ActionKind::Selected(2));
    assert_eq!(app.mode(), Mode::Document);
    assert!(
        find(&mut app, "camera.finish").is_none(),
        "nothing to save yet"
    );
    feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll(Instant::now()).unwrap();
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
    let none = Places::default();
    let mut app = app(Ok(feed.clone()), none);
    feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll(Instant::now()).unwrap();
    act(&mut app, "camera.shoot", ActionKind::Activated);
    assert_eq!(app.notice(), &Notice::NoPlace);
    act(&mut app, "camera.mode", ActionKind::Selected(2));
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
        let none = Places::default();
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

#[test]
fn a_recording_holds_every_picture_and_ends_with_stop_or_a_tab_change() {
    let dir = root("video");
    let feed = Feed::default();
    let mut app = app(Ok(feed.clone()), Places::in_areas(&dir));
    act(&mut app, "camera.mode", ActionKind::Selected(1));
    assert_eq!(app.mode(), Mode::Video);
    let start = Instant::now();
    feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll(start).unwrap();
    app.shoot(1_796_133_789, start).unwrap();
    assert!(app.recording());
    assert!(find(&mut app, "camera.stop").is_some());
    for _ in 0..3 {
        feed.0.borrow_mut().push_back(sheet_jpeg());
    }
    app.poll(start + Duration::from_secs(2)).unwrap();
    assert_eq!(app.notice(), &Notice::Recording(2));
    // changing the tab ends the recording
    let node = find(&mut app, "camera.mode").unwrap();
    let kind = ActionKind::Selected(0);
    let later = start + Duration::from_secs(3);
    app.actions(vec![Action { node, kind }], 0, later).unwrap();
    assert!(!app.recording());
    let file = dir.join("media-videos/Kamera/Video_2026-12-01_14-03-09.avi");
    let avi = std::fs::read(&file).unwrap();
    assert_eq!(&avi[..4], b"RIFF");
    assert_eq!(
        u32::from_le_bytes([avi[48], avi[49], avi[50], avi[51]]),
        3,
        "pictures"
    );
    assert_eq!(
        u32::from_le_bytes([avi[32], avi[33], avi[34], avi[35]]),
        1_000_000
    );
    assert_eq!(
        std::fs::read_dir(file.parent().unwrap()).unwrap().count(),
        1
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_corner_of_the_outline_is_dragged_and_the_search_leaves_it_alone() {
    use ultar_ui::event::PointerButton;
    use ultar_ui::Point;
    let feed = Feed::default();
    let mut app = app(Ok(feed.clone()), Places::default());
    act(&mut app, "camera.mode", ActionKind::Selected(2));
    feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll(Instant::now()).unwrap();
    let found = app.sheet().unwrap();
    // where the first corner is in the window
    app.ui.layout();
    let area = find(&mut app, "camera.picture").unwrap();
    let rect = app.ui.rect(area).unwrap();
    let fit = ultar_camera::frame::fit((640, 480), (rect.w as u32, rect.h as u32));
    let to_window = |p: (f32, f32)| {
        Point::new(
            rect.x + fit.x as f32 + p.0 * fit.w as f32 / 640.0,
            rect.y + fit.y as f32 + p.1 * fit.h as f32 / 480.0,
        )
    };
    assert!(find(&mut app, "camera.auto").is_none());
    app.pointer(Event::PointerDown {
        pos: to_window(found.0[0]),
        button: PointerButton::Primary,
    })
    .unwrap();
    app.pointer(Event::PointerMove {
        pos: to_window((60.0, 40.0)),
    })
    .unwrap();
    app.pointer(Event::PointerUp {
        pos: to_window((60.0, 40.0)),
        button: PointerButton::Primary,
    })
    .unwrap();
    let moved = app.sheet().unwrap();
    assert!((moved.0[0].0 - 60.0).abs() < 3.0 && (moved.0[0].1 - 40.0).abs() < 3.0);
    assert_eq!(moved.0[2], found.0[2], "the other corners stay");
    // new pictures do not put the outline back
    for _ in 0..5 {
        feed.0.borrow_mut().push_back(sheet_jpeg());
        app.poll(Instant::now()).unwrap();
    }
    assert_eq!(app.sheet(), Some(moved));
    act(&mut app, "camera.auto", ActionKind::Activated);
    feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll(Instant::now()).unwrap();
    assert!(app.sheet().is_some());
}

/// A camera picture of a QR code saying `text`, with a quiet border, 6 pixels per module.
fn code_jpeg(text: &str) -> Vec<u8> {
    let code = qrcode::QrCode::new(text.as_bytes()).unwrap();
    let n = code.width();
    let dark = code.to_colors();
    let (scale, border) = (6usize, 40usize);
    let side = n * scale + 2 * border;
    let mut rgb = vec![235u8; side * side * 3];
    for y in 0..n * scale {
        for x in 0..n * scale {
            if dark[(y / scale) * n + x / scale] == qrcode::Color::Dark {
                let i = ((y + border) * side + x + border) * 3;
                rgb[i..i + 3].copy_from_slice(&[20, 20, 20]);
            }
        }
    }
    let frame = Frame::new(side as u32, side as u32, rgb).unwrap();
    frame.to_jpeg(92, false).unwrap()
}

#[test]
fn a_code_is_read_shown_and_copied() {
    let feed = Feed::default();
    let mut app = app(Ok(feed.clone()), Places::default());
    act(&mut app, "camera.mode", ActionKind::Selected(3));
    assert_eq!(app.mode(), Mode::Code);
    assert!(find(&mut app, "camera.copy").is_none(), "nothing read yet");
    let text = "https://ultar.code-craft.tech/hilfe?x=1";
    feed.0.borrow_mut().push_back(code_jpeg(text));
    app.poll(Instant::now()).unwrap();
    let code = app.code().expect("the code is read").clone();
    assert_eq!(code.text, text);
    assert_eq!(code.link(), Some(text));
    assert!(
        code.corners[0].0 < code.corners[1].0,
        "corners in the picture"
    );
    // a picture without a code keeps the last one on show
    feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll(Instant::now()).unwrap();
    assert!(app.code().is_some());
    act(&mut app, "camera.copy", ActionKind::Activated);
    assert_eq!(app.take_wish(), Some(Wish::Copy(text.into())));
    assert_eq!(app.notice(), &Notice::Copied);
}

/// The QR code a device of the mesh shows to be paired (a TV box): the camera names it,
/// shows the code as the other screen does and hands the pairing to Settings, where the
/// person confirms. The raw address is neither shown nor copied.
#[test]
fn a_pairing_code_of_the_mesh_is_handed_to_settings() {
    use ultar_bus::messages::mesh::PairJoin;
    let feed = Feed::default();
    let mut app = app(Ok(feed.clone()), Places::default());
    act(&mut app, "camera.mode", ActionKind::Selected(3));
    let join = PairJoin {
        device: "abcdefghij234567klmn".into(),
        code: "042917".into(),
    };
    feed.0.borrow_mut().push_back(code_jpeg(&join.link()));
    app.poll(Instant::now()).unwrap();
    let code = app.code().expect("the code is read").clone();
    assert_eq!(code.pairing(), Some(join.clone()));
    assert!(find(&mut app, "camera.copy").is_none());
    let named = Label::key_with("camera.pair.found", &[("code", "042 917")]);
    let tree = app.ui.a11y_tree();
    assert!(tree.iter().any(|n| n.name == Some(named.clone())), "named");
    assert!(
        !tree
            .iter()
            .any(|n| n.name == Some(Label::data(&join.link()))),
        "the raw address is not shown"
    );
    assert_eq!(app.take_wish(), None, "reading a code asks for nothing");
    act(&mut app, "camera.pair", ActionKind::Activated);
    let wish = Wish::Open {
        app: "settings",
        uri: join.link(),
    };
    assert_eq!(app.take_wish(), Some(wish));
    assert_eq!(app.notice(), &Notice::Pairing("042 917".into()));
}

/// A camera whose stream a test can end (unplugged, permission taken back).
#[derive(Clone, Default)]
struct Ending {
    feed: Feed,
    end: Rc<RefCell<Option<Fault>>>,
}

impl Source for Ending {
    fn take(&mut self) -> Option<Vec<u8>> {
        self.feed.take()
    }

    fn ended(&mut self) -> Option<Fault> {
        *self.end.borrow()
    }
}

fn app_on(camera: Ending, places: Places) -> CameraApp {
    let ui = Ui::new(
        PaintEnv::new(Lang::En, ThemeKind::Dark),
        InputMode::Pointer,
        Size::new(900.0, 600.0),
        ultar_camera::i18n::translator(Lang::En),
    )
    .unwrap();
    let opener: Opener = Box::new(move || Ok(Box::new(camera.clone()) as Box<dyn Source>));
    CameraApp::new(ui, opener, places).unwrap()
}

fn says(app: &mut CameraApp, key: &str) -> bool {
    app.ui
        .a11y_tree()
        .iter()
        .any(|n| n.name == Some(Label::key(key)))
}

/// The camera goes away while the window runs (unplugged: the service ends the stream with
/// "no camera"). Before, the last picture stayed on the screen as if it were live and "Take
/// photo" saved it again and again; now the window says why, a running recording is completed
/// and kept, scanned pages can still be saved, and "Try again" brings the camera back.
#[test]
fn a_camera_that_goes_away_is_said_and_nothing_recorded_is_lost() {
    let dir = root("gone");
    let camera = Ending::default();
    let mut app = app_on(camera.clone(), Places::in_areas(&dir));
    act(&mut app, "camera.mode", ActionKind::Selected(1));
    let start = Instant::now();
    camera.feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll(start).unwrap();
    app.shoot(1_796_133_789, start).unwrap();
    assert!(app.recording());
    for _ in 0..2 {
        camera.feed.0.borrow_mut().push_back(sheet_jpeg());
    }
    app.poll(start + Duration::from_secs(1)).unwrap();
    // unplugged: no more pictures, the stream ended with "no camera"
    *camera.end.borrow_mut() = Some(Fault::Missing);
    app.poll(start + Duration::from_secs(2)).unwrap();
    assert_eq!(app.fault(), Some(Fault::Missing));
    assert!(!app.recording(), "the recording is completed");
    let name = "Video_2026-12-01_14-03-09.avi";
    assert_eq!(app.notice(), &Notice::Saved(name.into()));
    let avi = std::fs::read(dir.join("media-videos/Kamera").join(name)).unwrap();
    assert_eq!(
        u32::from_le_bytes([avi[48], avi[49], avi[50], avi[51]]),
        2,
        "the pictures that came before"
    );
    assert!(says(&mut app, "camera.none.title"));
    assert!(find(&mut app, "camera.stop").is_none() && find(&mut app, "camera.record").is_none());
    assert!(app
        .ui
        .a11y_tree()
        .iter()
        .all(|n| n.name != Some(Label::key("camera.picture"))));
    // "Try again" with the camera back: the picture runs again
    *camera.end.borrow_mut() = None;
    act(&mut app, "camera.retry", ActionKind::Activated);
    assert_eq!(app.fault(), None);
    // the person takes the permission back while pages are scanned: they can still be saved
    act(&mut app, "camera.mode", ActionKind::Selected(2));
    camera.feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll(start + Duration::from_secs(3)).unwrap();
    act(&mut app, "camera.scan", ActionKind::Activated);
    assert_eq!(app.notice(), &Notice::Page(1));
    *camera.end.borrow_mut() = Some(Fault::Denied);
    app.poll(start + Duration::from_secs(4)).unwrap();
    assert_eq!(app.fault(), Some(Fault::Denied));
    assert!(says(&mut app, "camera.denied.title"));
    assert!(find(&mut app, "camera.scan").is_none());
    act(&mut app, "camera.finish", ActionKind::Activated);
    let pdf = "Scan_2026-12-01_14-03-09.pdf";
    assert_eq!(app.notice(), &Notice::Saved(pdf.into()));
    assert!(dir.join("documents/Scans").join(pdf).is_file());
    std::fs::remove_dir_all(dir).unwrap();
}

/// A microphone that gives `chunk` samples at every look, until it is taken back.
struct FakeMic {
    chunk: usize,
    left: Option<usize>,
}

impl ultar_camera::mic::Mic for FakeMic {
    fn pull(&mut self, out: &mut Vec<i16>) -> bool {
        if let Some(left) = self.left.as_mut() {
            if *left == 0 {
                return false;
            }
            *left -= 1;
        }
        out.extend(std::iter::repeat_n(700i16, self.chunk));
        true
    }
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Records with the window until the answer about the microphone came and three pictures were
/// taken; the file's bytes.
fn record_with(app: &mut CameraApp, feed: &Feed, dir: &std::path::Path, wall: u64) -> Vec<u8> {
    let start = Instant::now();
    feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll(start).unwrap();
    app.shoot(wall, start).unwrap();
    // the question runs on its own thread; the recording starts with its answer
    let until = Instant::now() + Duration::from_secs(10);
    while !app.recording() {
        assert!(Instant::now() < until, "the recording never started");
        assert_eq!(app.notice(), &Notice::AskingMic);
        std::thread::sleep(Duration::from_millis(5));
        app.poll(start).unwrap();
    }
    for n in 1..=3 {
        feed.0.borrow_mut().push_back(sheet_jpeg());
        app.poll(start + Duration::from_millis(100 * n)).unwrap();
    }
    app.shoot(wall, start + Duration::from_millis(400)).unwrap();
    assert!(!app.recording());
    let videos = dir.join("media-videos/Kamera");
    let file = std::fs::read_dir(&videos)
        .unwrap()
        .map(|e| e.unwrap().path())
        .max()
        .unwrap();
    let bytes = std::fs::read(&file).unwrap();
    std::fs::remove_file(file).unwrap();
    bytes
}

/// A way to ask for the microphone that counts its questions and answers with `mic`.
fn asking(
    mic: impl Fn() -> Option<Box<dyn ultar_camera::mic::Mic>> + Send + Sync + 'static,
) -> (
    ultar_camera::mic::MicAsk,
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let asked = std::sync::Arc::new(AtomicUsize::new(0));
    let n = asked.clone();
    let ask: ultar_camera::mic::MicAsk = std::sync::Arc::new(move || {
        n.fetch_add(1, Ordering::SeqCst);
        mic()
    });
    (ask, asked)
}

fn fake(left: Option<usize>) -> Option<Box<dyn ultar_camera::mic::Mic>> {
    Some(Box::new(FakeMic { chunk: 480, left }))
}

/// The video tab of a window whose microphone is asked with `ask`.
fn video_app(feed: &Feed, dir: &std::path::Path, ask: ultar_camera::mic::MicAsk) -> CameraApp {
    let mut app = app(Ok(feed.clone()), Places::in_areas(dir)).with_mic(ask);
    act(&mut app, "camera.mode", ActionKind::Selected(1));
    app
}

/// OFFEN-PLAN 4.1c: with the person's yes the video has the microphone's sound as a second
/// stream, asked once.
#[test]
fn a_video_has_sound_after_the_yes() {
    use std::sync::atomic::Ordering;
    let dir = root("video-sound");
    let feed = Feed::default();
    let (ask, asked) = asking(|| fake(None));
    let mut app = video_app(&feed, &dir, ask);
    let avi = record_with(&mut app, &feed, &dir, 1_796_133_789);
    assert_eq!(u32_at(&avi, 56), 2, "a video stream and a sound stream");
    assert_eq!(u32_at(&avi, 48), 3, "pictures");
    let strh = 224 - 12 + 20;
    assert_eq!(&avi[strh..strh + 4], b"auds");
    assert!(u32_at(&avi, strh + 32) >= 480 * 3, "frames of sound");
    assert!(avi.windows(4).any(|w| w == b"01wb"));
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The person takes the microphone back mid-way: the rest of the video is silent, it ends well.
#[test]
fn a_microphone_taken_back_leaves_the_rest_silent() {
    let dir = root("video-sound-back");
    let feed = Feed::default();
    let (ask, _) = asking(|| fake(Some(1)));
    let mut app = video_app(&feed, &dir, ask);
    let avi = record_with(&mut app, &feed, &dir, 1_796_133_790);
    assert_eq!(u32_at(&avi, 56), 2);
    let frames = u32_at(&avi, 224 - 12 + 20 + 32);
    assert_eq!(frames, 480, "only what came before");
    std::fs::remove_dir_all(dir).unwrap();
}

/// No (or no sound server): silent like before, and not asked again while the window runs.
#[test]
fn after_a_no_videos_are_silent_and_nobody_asks_again() {
    use std::sync::atomic::Ordering;
    let dir = root("video-sound-no");
    let feed = Feed::default();
    let (ask, asked) = asking(|| None);
    let mut app = video_app(&feed, &dir, ask);
    for wall in [1_796_133_791, 1_796_133_792] {
        let start = Instant::now();
        feed.0.borrow_mut().push_back(sheet_jpeg());
        app.poll(start).unwrap();
        app.shoot(wall, start).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while !app.recording() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
            app.poll(start).unwrap();
        }
        assert!(!app.recording_sound());
        feed.0.borrow_mut().push_back(sheet_jpeg());
        app.poll(start + Duration::from_millis(500)).unwrap();
        app.shoot(wall, start + Duration::from_secs(1)).unwrap();
    }
    assert_eq!(asked.load(Ordering::SeqCst), 1, "asked again after a no");
    let silent: Vec<_> = std::fs::read_dir(dir.join("media-videos/Kamera"))
        .unwrap()
        .map(|e| std::fs::read(e.unwrap().path()).unwrap())
        .collect();
    assert_eq!(silent.len(), 2);
    for avi in silent {
        assert_eq!(u32_at(&avi, 56), 1, "one stream: no sound");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
