//! The sound of a video (OFFEN-PLAN 4.1c): the camera window with a scripted camera and a scripted
//! microphone – only after the yes, silent after a no, the rest silent when it is taken back.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use ultar_camera::app::{CameraApp, Notice, Opener};
use ultar_camera::frame::Frame;
use ultar_camera::source::{Fault, Source};
use ultar_camera::store::Places;
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind};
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
    let opener: Opener = Box::new(move |_| camera.clone().map(|f| Box::new(f) as Box<dyn Source>));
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

/// The clicks of the boards CameraMic and CompactCameraMic on the camera itself: `camera.mode`
/// chooses Video, `camera.record` starts (the question runs, then the recording) and stops; after
/// "Don't allow" the line says "video without sound" (the answers `perm.allow` and `perm.deny`
/// are the system dialog's: platform/ultar-desktop/tests/mic_question.rs, ultar-mobile
/// tests/dialog_clicks.rs).
#[test]
fn the_board_clicks_record_and_name_a_silent_video() {
    let dir = root("video-sound-clicks");
    let feed = Feed::default();
    let (ask, _) = asking(|| None);
    let mut app = app(Ok(feed.clone()), Places::in_areas(&dir)).with_mic(ask);
    act(&mut app, "camera.mode", ActionKind::Selected(1));
    feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll(Instant::now()).unwrap();
    act(&mut app, "camera.record", ActionKind::Activated);
    let until = Instant::now() + Duration::from_secs(10);
    while !app.recording() {
        assert!(Instant::now() < until, "the recording never started");
        std::thread::sleep(Duration::from_millis(5));
        app.poll(Instant::now()).unwrap();
    }
    let silent = Label::key_with("camera.recording.silent", &[("time", "00:00")]);
    assert_eq!(
        app.notice_label(),
        silent,
        "the line says \"video without sound\""
    );
    feed.0.borrow_mut().push_back(sheet_jpeg());
    app.poll(Instant::now()).unwrap();
    act(&mut app, "camera.stop", ActionKind::Activated);
    assert!(!app.recording());
    std::fs::remove_dir_all(dir).unwrap();
}
