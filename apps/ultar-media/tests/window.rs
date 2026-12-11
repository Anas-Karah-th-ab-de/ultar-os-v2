//! The media player's window on a real temporary folder: playing the file Files hands over,
//! pause, moving in the file, stepping through the folder, the keys, a video of the camera,
//! what cannot be played and why, and that nothing outside the granted places is reachable.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_media::app::{clock_text, Command, MediaApp};
use ultar_place::OpenError;
use ultar_playback::fixtures::{camera_avi, mp4_file, shade, wav};
use ultar_playback::player::Status;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

static N: AtomicU32 = AtomicU32::new(0);

struct Root(PathBuf);

impl Root {
    /// A music folder with two songs, a video and a text between them.
    fn new() -> Root {
        let dir = std::env::temp_dir().join(format!(
            "ultar-media-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("media-music/أغاني");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.wav"), wav(48_000, 30.0)).unwrap();
        std::fs::write(folder.join("b.wav"), wav(48_000, 0.3)).unwrap();
        std::fs::write(folder.join("c.mp4"), mp4_file(50)).unwrap();
        std::fs::write(folder.join("notes.txt"), b"not media").unwrap();
        Root(dir)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const FOLDER: &str = "files://media-music/%D8%A3%D8%BA%D8%A7%D9%86%D9%8A";

fn open(root: &Root, name: Option<&str>, lang: Lang, size: Size) -> MediaApp {
    let ui = Ui::new(
        PaintEnv::new(lang, ThemeKind::Dark),
        InputMode::Pointer,
        size,
        ultar_media::i18n::translator(lang),
    )
    .unwrap();
    let uri = name.map(|n| format!("{FOLDER}/{n}"));
    let mut app = MediaApp::with(ui, root.0.clone(), uri.as_deref(), Some("/nonexistent")).unwrap();
    app.ui.layout();
    app
}

/// Polls until `done` (at most 20 seconds).
fn until(app: &mut MediaApp, done: impl Fn(&MediaApp) -> bool) {
    let start = Instant::now();
    loop {
        app.poll().unwrap();
        if done(app) || start.elapsed() > Duration::from_secs(20) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn press(app: &mut MediaApp, command: Command) {
    let node = app.button(command).unwrap();
    let kind = ActionKind::Activated;
    app.actions(vec![Action { node, kind }]).unwrap();
}

fn key(app: &mut MediaApp, key: Key) {
    let modifiers = Modifiers::default();
    app.key(Event::Key { key, modifiers }).unwrap();
}

const WIDE: Size = Size::new(900.0, 600.0);

#[test]
fn a_song_plays_pauses_and_is_moved_in() {
    let root = Root::new();
    let mut app = open(&root, Some("a.wav"), Lang::En, WIDE);
    assert_eq!(
        app.position(),
        Some(("a.wav", 1, 3)),
        "the text file is no media file"
    );
    until(&mut app, |a| a.status() == Some(Status::Playing));
    assert_eq!(app.time().unwrap().1, Some(Duration::from_secs(30)));
    assert!(app.slider().is_some() && app.picture_node().is_none());
    assert!(!app.enabled(Command::Prev) && app.enabled(Command::Next));
    press(&mut app, Command::Toggle);
    assert_eq!(app.status(), Some(Status::Paused));
    // the slider moves in the file; the clock stands there while paused
    let node = app.slider().unwrap();
    let kind = ActionKind::ValueChanged(12.0);
    app.actions(vec![Action { node, kind }]).unwrap();
    assert_eq!(app.time().unwrap().0, Duration::from_secs(12));
    press(&mut app, Command::Forward);
    assert_eq!(app.time().unwrap().0, Duration::from_secs(22));
    key(&mut app, Key::ArrowLeft); // physical
    assert_eq!(app.time().unwrap().0, Duration::from_secs(12));
    press(&mut app, Command::Back);
    press(&mut app, Command::Back);
    assert_eq!(
        app.time().unwrap().0,
        Duration::ZERO,
        "not before the start"
    );
    app.poll().unwrap();
    assert_eq!(app.ui.value(node_of(&app)).unwrap(), 0.0);
    key(&mut app, Key::Char(' '));
    assert_eq!(app.status(), Some(Status::Playing));
}

fn node_of(app: &MediaApp) -> ultar_ui::ui::NodeId {
    app.slider().unwrap()
}

#[test]
fn in_arabic_the_arrows_follow_the_line() {
    let root = Root::new();
    let mut app = open(&root, Some("a.wav"), Lang::Ar, WIDE);
    until(&mut app, |a| a.status() == Some(Status::Playing));
    press(&mut app, Command::Toggle);
    let start = app.time().unwrap().0;
    key(&mut app, Key::ArrowLeft); // physical
    assert_eq!(app.time().unwrap().0, start + Duration::from_secs(10));
    key(&mut app, Key::ArrowRight); // physical
    assert_eq!(app.time().unwrap().0, start);
}

#[test]
fn a_song_that_ended_is_followed_by_the_next_file_and_a_video_shows_its_pictures() {
    let root = Root::new();
    let mut app = open(&root, Some("b.wav"), Lang::En, WIDE);
    assert_eq!(app.position(), Some(("b.wav", 2, 3)));
    // 0.3 seconds of sound, then the video after it in the folder
    until(&mut app, |a| a.position().map(|p| p.0) == Some("c.mp4"));
    assert_eq!(app.position(), Some(("c.mp4", 3, 3)));
    until(&mut app, |a| a.picture_node().is_some());
    assert!(app.moving() || app.status() == Some(Status::Ended));
    until(&mut app, |a| a.status() == Some(Status::Ended));
    // a video is not followed by anything; it can be played again
    assert_eq!(app.position().unwrap().0, "c.mp4");
    assert!(!app.enabled(Command::Next) && app.enabled(Command::Toggle));
    press(&mut app, Command::Toggle);
    assert_eq!(app.status(), Some(Status::Playing));
    key(&mut app, Key::PageUp);
    assert_eq!(app.position().unwrap().0, "b.wav");
}

#[test]
fn what_cannot_be_played_says_why_and_links_are_never_followed() {
    let root = Root::new();
    let folder = root.0.join("media-music/أغاني");
    std::fs::write(folder.join("d.mp3"), b"<html>not a song</html>").unwrap();
    std::fs::write(root.0.join("secret.wav"), wav(8000, 0.1)).unwrap();
    std::os::unix::fs::symlink(root.0.join("secret.wav"), folder.join("e.wav")).unwrap();
    let mut app = open(&root, Some("d.mp3"), Lang::En, WIDE);
    until(&mut app, |a| {
        matches!(a.status(), Some(Status::Unsupported(_)))
    });
    assert_eq!(app.status(), Some(Status::Unsupported("audio/mpeg".into())));
    assert!(!app.enabled(Command::Toggle) && app.slider().is_none());
    // the link is neither played nor listed; the next file is the next real one
    assert_eq!(app.position(), Some(("d.mp3", 4, 4)));
    for (name, why) in [
        ("e.wav", OpenError::Missing),
        ("gone.mp3", OpenError::Missing),
    ] {
        let app = open(&root, Some(name), Lang::En, WIDE);
        assert_eq!((app.failed(), app.status()), (Some(why), None), "{name}");
    }
    let ui = || open(&root, None, Lang::En, WIDE).ui;
    for uri in ["files://media-music/../secret.wav", "file:///etc/passwd"] {
        let app = MediaApp::with(ui(), root.0.clone(), Some(uri), Some("/x")).unwrap();
        assert_eq!(app.failed(), Some(OpenError::Missing), "{uri}");
    }
    assert_eq!(open(&root, None, Lang::En, WIDE).status(), None);
}

#[test]
fn every_button_is_inside_the_window_on_a_phone_and_wide() {
    let root = Root::new();
    for (lang, size, name) in [
        (Lang::Ar, Size::new(360.0, 640.0), "c.mp4"),
        (Lang::De, Size::new(360.0, 640.0), "a.wav"),
        (Lang::En, WIDE, "c.mp4"),
    ] {
        let mut app = open(&root, Some(name), lang, size);
        until(&mut app, |a| a.status() == Some(Status::Playing));
        if name == "c.mp4" {
            until(&mut app, |a| a.picture_node().is_some());
        }
        press(&mut app, Command::Toggle);
        app.ui.layout();
        for command in Command::ALL {
            let r = app.ui.rect(app.button(command).unwrap()).unwrap();
            assert!(
                r.x >= 0.0 && r.x + r.w <= size.w + 0.5 && r.y + r.h <= size.h + 0.5,
                "{lang:?} {command:?} {r:?}"
            );
        }
        let img = ultar_ui::snapshot::Image::from_canvas(
            &ultar_ui::snapshot::render(&mut app.ui).unwrap(),
        );
        if name == "c.mp4" {
            // the red of the video's first pictures is on the screen
            let red = img
                .rgba
                .chunks(4)
                .filter(|p| p[0] > 120 && p[1] < 70)
                .count();
            assert!(red > 2000, "{lang:?}: {red} red pixels");
        }
        if let Ok(dir) = std::env::var("ULTAR_MEDIA_SHOTS") {
            let file = format!("media-{}-{}.png", lang.code(), size.w as u32);
            let png = img.encode_png().unwrap();
            ultar_ui::snapshot::write_atomic(&std::path::Path::new(&dir).join(file), &png).unwrap();
        }
    }
    assert_eq!(clock_text(Duration::from_secs(75)), "1:15");
    assert_eq!(clock_text(Duration::from_secs(3725)), "1:02:05");
}

#[test]
fn a_video_shows_the_lines_of_the_srt_file_beside_it() {
    let root = Root::new();
    let folder = root.0.join("media-music/أغاني");
    let srt = "1\n00:00:00,000 --> 00:00:00,900\n<i>first</i> line\n\n2\n00:00:01,200 --> 00:00:01,900\nالسطر الثاني\n";
    std::fs::write(folder.join("c.srt"), srt).unwrap();
    // a subtitle file that is a link is not read
    std::fs::write(root.0.join("other.srt"), srt).unwrap();
    std::fs::copy(folder.join("c.mp4"), folder.join("d.mp4")).unwrap();
    std::os::unix::fs::symlink(root.0.join("other.srt"), folder.join("d.srt")).unwrap();
    let mut app = open(&root, Some("c.mp4"), Lang::En, WIDE);
    until(&mut app, |a| a.status() == Some(Status::Playing));
    press(&mut app, Command::Toggle);
    let node = app.slider().unwrap();
    let seek = |app: &mut MediaApp, seconds: f32| {
        let kind = ActionKind::ValueChanged(seconds);
        app.actions(vec![Action { node, kind }]).unwrap();
        app.poll().unwrap();
        app.subtitle().map(str::to_owned)
    };
    assert_eq!(seek(&mut app, 0.5).as_deref(), Some("first line"));
    assert_eq!(seek(&mut app, 1.0), None, "between two lines");
    assert_eq!(seek(&mut app, 1.5).as_deref(), Some("السطر الثاني"));
    let mut other = open(&root, Some("d.mp4"), Lang::En, WIDE);
    until(&mut other, |a| a.status() == Some(Status::Playing));
    assert_eq!(other.subtitle(), None);
}

/// The colour in the middle of the picture area, as the window paints it.
fn middle_colour(app: &mut MediaApp) -> [u8; 3] {
    let node = app.picture_node().unwrap();
    let r = app.ui.rect(node).unwrap();
    let scale = app.ui.env().scale;
    let canvas = ultar_ui::snapshot::render(&mut app.ui).unwrap();
    let img = ultar_ui::snapshot::Image::from_canvas(&canvas);
    let (x, y) = (
        ((r.x + r.w / 2.0) * scale) as usize,
        ((r.y + r.h / 2.0) * scale) as usize,
    );
    let at = (y * img.width as usize + x) * 4;
    [img.rgba[at], img.rgba[at + 1], img.rgba[at + 2]]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 32)
}

/// A recording of the camera app (written by its own recorder: Motion JPEG in AVI) plays in
/// the window: its pictures, its length, moving in it; a damaged one says so.
#[test]
fn a_video_of_the_camera_plays_and_a_damaged_one_says_so() {
    let root = Root::new();
    let videos = root.0.join("media-videos/Kamera");
    std::fs::create_dir_all(&videos).unwrap();
    // three seconds, ten pictures a second, from red to blue
    let avi = camera_avi(30, 64, 48, 3_000_000);
    std::fs::write(videos.join("Video_2026-12-10_10-00-00.avi"), &avi).unwrap();
    std::fs::write(videos.join("Video_2026-12-10_10-05-00.avi"), &avi[..300]).unwrap();
    let ui = open(&root, None, Lang::Ar, WIDE).ui;
    let uri = "files://media-videos/Kamera/Video_2026-12-10_10-00-00.avi";
    let mut app = MediaApp::with(ui, root.0.clone(), Some(uri), Some("/nonexistent")).unwrap();
    until(&mut app, |a| a.picture_node().is_some());
    assert_eq!(app.time().unwrap().1, Some(Duration::from_secs(3)));
    assert!(app.slider().is_some() && app.enabled(Command::Forward));
    press(&mut app, Command::Toggle);
    assert_eq!(app.status(), Some(Status::Paused));
    // moved to 2 s while paused: the picture there is shown
    let node = app.slider().unwrap();
    let kind = ActionKind::ValueChanged(2.0);
    app.actions(vec![Action { node, kind }]).unwrap();
    assert_eq!(app.time().unwrap().0, Duration::from_secs(2));
    let start = Instant::now();
    while !near(middle_colour(&mut app), shade(20, 30)) {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "no picture at 2 s"
        );
        app.poll().unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    press(&mut app, Command::Back);
    assert_eq!(app.time().unwrap().0, Duration::ZERO);
    press(&mut app, Command::Toggle);
    until(&mut app, |a| a.status() == Some(Status::Ended));
    app.poll().unwrap();
    assert!(
        near(middle_colour(&mut app), shade(29, 30)),
        "the last picture stays"
    );
    // the cut file beside it: the window says that it cannot be played
    press(&mut app, Command::Next);
    assert_eq!(app.position().unwrap().0, "Video_2026-12-10_10-05-00.avi");
    until(&mut app, |a| {
        matches!(a.status(), Some(Status::Unsupported(_)))
    });
    assert_eq!(
        app.status(),
        Some(Status::Unsupported("video/x-msvideo".into()))
    );
    assert!(!app.enabled(Command::Toggle) && app.picture_node().is_none());
    let tree = app.ui.a11y_tree();
    let said = |key: &str| {
        tree.iter()
            .filter_map(|n| n.name.as_ref())
            .any(|l| matches!(l, ultar_ui::widgets::Label::Key { key: k, .. } if k == key))
    };
    assert!(said("media.error.title"), "the window says why");
}

/// A key as the window feeds it: the widgets first, the app's own keys for what they left.
fn remote_key(app: &mut MediaApp, key: Key) {
    let event = Event::Key {
        key,
        modifiers: Modifiers::default(),
    };
    let response = app.ui.handle(event);
    app.actions(response.actions.clone()).unwrap();
    if !response.consumed {
        app.key(event).unwrap();
    }
}

/// A TV box (`Ui::set_remote`): Up and Down reach every control, also past the bar that moves
/// in the file; Left and Right move the bar, and OK on a button presses it.
#[test]
fn with_a_remote_control_every_control_is_reached_and_the_bar_is_moved_sideways() {
    let root = Root::new();
    let mut app = open(&root, Some("a.wav"), Lang::En, WIDE);
    app.ui.set_remote(true);
    until(&mut app, |a| a.status() == Some(Status::Playing));
    assert!(
        app.ui.is_remote(),
        "the window is built again while it plays"
    );
    let order = app.ui.focus_order();
    let bar = app.slider().unwrap();
    let toggle = app.button(Command::Toggle).unwrap();
    assert!(order.contains(&bar) && order.contains(&toggle));
    let mut passed = Vec::new();
    for _ in 0..order.len() {
        remote_key(&mut app, Key::ArrowDown);
        passed.push(app.ui.focused().unwrap());
    }
    assert_eq!(
        passed, order,
        "one press, one control – the bar does not hold Down"
    );
    for _ in 0..order.len() {
        if app.ui.focused() == Some(toggle) {
            break;
        }
        remote_key(&mut app, Key::ArrowUp);
    }
    assert_eq!(app.ui.focused(), Some(toggle), "Up leads back");
    remote_key(&mut app, Key::Enter);
    assert_eq!(app.status(), Some(Status::Paused), "OK presses the button");
}
