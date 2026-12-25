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
use ultar_playback::fixtures::{
    camera_avi, mp4_file, shade, turned_files, wav, wide_files, SQUARES,
};
use ultar_playback::player::Status;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers, PointerButton};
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
    let mut app = MediaApp::with(ui, root.0.clone(), uri.as_deref(), "/nonexistent").unwrap();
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
        let app = MediaApp::with(ui(), root.0.clone(), Some(uri), "/x").unwrap();
        assert_eq!(app.failed(), Some(OpenError::Missing), "{uri}");
    }
    assert_eq!(open(&root, None, Lang::En, WIDE).status(), None);
}

/// Keeps the window as a picture below `ULTAR_MEDIA_SHOTS`.
fn keep(app: &mut MediaApp, name: &str) {
    if let Ok(dir) = std::env::var("ULTAR_MEDIA_SHOTS") {
        let canvas = ultar_ui::snapshot::render(&mut app.ui).unwrap();
        let png = ultar_ui::snapshot::Image::from_canvas(&canvas).encode_png();
        let path = std::path::Path::new(&dir).join(format!("{name}.png"));
        ultar_ui::snapshot::write_atomic(&path, &png.unwrap()).unwrap();
    }
}

/// The tools below the commands.
const TOOLS: [Command; 6] = [
    Command::Shuffle,
    Command::Repeat,
    Command::Mute,
    Command::Subtitles,
    Command::List,
    Command::Fullscreen,
];

/// Everything that can be pressed or moved lies inside the window, nothing over anything else, no
/// word is shortened, and the tools leave the film its room: two rows at most.
fn assert_all_in_reach(app: &mut MediaApp, what: &str) {
    let mut nodes: Vec<_> = Command::ALL
        .into_iter()
        .chain(TOOLS)
        .map(|c| app.button(c).unwrap_or_else(|| panic!("{what}: {c:?}")))
        .collect();
    nodes.extend([app.volume_node().unwrap(), app.slider().unwrap()]);
    app.ui.layout();
    let size = app.ui.size();
    let rects: Vec<_> = nodes.iter().map(|n| app.ui.rect(*n).unwrap()).collect();
    for (i, r) in rects.iter().enumerate() {
        let (right, below) = (r.x + r.w, r.y + r.h);
        let inside = r.x >= 0.0 && right <= size.w + 0.5 && below <= size.h + 0.5;
        assert!(inside, "{what}: {i} at {r:?}");
        let over = |o: &&ultar_ui::Rect| {
            o.x < right - 0.5 && r.x < o.x + o.w - 0.5 && o.y < below - 0.5 && r.y < o.y + o.h - 0.5
        };
        assert_eq!(rects[i + 1..].iter().find(over), None, "{what}: over {i}");
    }
    let mut rows: Vec<_> = rects.iter().map(|r| (r.y + r.h / 2.0) as i32).collect();
    rows.sort_unstable();
    rows.dedup();
    // (the time and the commands stand above them)
    assert!(rows.len() <= 2 + 2, "{what}: {rows:?}");
    let (_, seen) = ultar_ui::audit::record(|| ultar_ui::snapshot::render(&mut app.ui).unwrap());
    let cut: Vec<_> = seen.texts.into_iter().filter(|t| t.truncated).collect();
    assert!(cut.is_empty(), "{what}: {cut:?}");
}

/// The tools of a phone's window are as near as those of a wide one, on and off: before, the
/// words of the first two took the whole width.
#[test]
fn every_tool_is_in_reach_in_every_window_and_language() {
    let root = Root::new();
    for lang in [Lang::En, Lang::De, Lang::Ar] {
        for (w, h) in [
            (360.0, 640.0),
            (640.0, 360.0),
            (900.0, 600.0),
            (1200.0, 800.0),
        ] {
            let what = format!("{lang:?} {w} × {h}");
            let mut app = open(&root, Some("a.wav"), lang, Size::new(w, h));
            until(&mut app, |a| a.status() == Some(Status::Playing));
            press(&mut app, Command::Toggle);
            assert_all_in_reach(&mut app, &what);
            for command in [Command::Shuffle, Command::Repeat, Command::Mute] {
                press(&mut app, command);
            }
            assert_all_in_reach(&mut app, &format!("{what}, on"));
            keep(&mut app, &format!("media-leiste-{}-{w}", lang.code()));
        }
    }
}

/// How much of the window is red, as the first pictures of the test video are.
fn red_pixels(app: &mut MediaApp) -> usize {
    let canvas = ultar_ui::snapshot::render(&mut app.ui).unwrap();
    let img = ultar_ui::snapshot::Image::from_canvas(&canvas);
    let red = img.rgba.chunks(4).filter(|p| p[0] > 120 && p[1] < 70);
    red.count()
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
        if name == "c.mp4" {
            // back at its start, however late a busy machine paused it (it is two seconds long
            // and turns blue): the red of its first pictures is on the screen
            press(&mut app, Command::Back);
            let start = Instant::now();
            while red_pixels(&mut app) <= 2000 && start.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(5));
                app.poll().unwrap();
            }
            let red = red_pixels(&mut app);
            assert!(red > 2000, "{lang:?}: {red} red pixels");
        }
        keep(&mut app, &format!("media-{}-{}", lang.code(), size.w));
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

#[test]
fn a_video_without_a_file_beside_it_shows_its_own_text_track_and_a_vtt_file_wins() {
    let root = Root::new();
    let folder = root.0.join("media-music/أغاني");
    let with_text = ultar_playback::fixtures::mp4_file_with_text(
        50,
        // the gap between two lines is an empty sample, as tools write it
        &[
            (0, 900, "<i>من</i> الملف"),
            (900, 300, ""),
            (1200, 700, "second"),
        ],
    );
    std::fs::write(folder.join("t.mp4"), &with_text).unwrap();
    std::fs::write(folder.join("v.mp4"), &with_text).unwrap();
    std::fs::write(
        folder.join("v.vtt"),
        "WEBVTT\n\n00:00.000 --> 00:00.900\nfrom the vtt\n",
    )
    .unwrap();
    let mut app = open(&root, Some("t.mp4"), Lang::En, WIDE);
    until(&mut app, |a| a.status() == Some(Status::Playing));
    press(&mut app, Command::Toggle);
    let node = app.slider().unwrap();
    let seek = |app: &mut MediaApp, seconds: f32| {
        let kind = ActionKind::ValueChanged(seconds);
        app.actions(vec![Action { node, kind }]).unwrap();
        app.poll().unwrap();
        app.subtitle().map(str::to_owned)
    };
    assert_eq!(seek(&mut app, 0.5).as_deref(), Some("من الملف"));
    assert_eq!(seek(&mut app, 1.0), None, "between two lines");
    assert_eq!(seek(&mut app, 1.5).as_deref(), Some("second"));
    let mut other = open(&root, Some("v.mp4"), Lang::En, WIDE);
    until(&mut other, |a| a.status() == Some(Status::Playing));
    press(&mut other, Command::Toggle);
    assert_eq!(seek(&mut other, 0.5).as_deref(), Some("from the vtt"));
}

/// A film whose points are not square, as every DVD's, is not squeezed: 64 × 48 points stand
/// there as 16:9.
#[test]
fn a_dvds_film_keeps_its_shape() {
    let root = Root::new();
    for (name, file) in wide_files() {
        std::fs::write(root.0.join("media-music/أغاني").join(name), file).unwrap();
        let mut app = open(&root, Some(name), Lang::En, WIDE);
        until(&mut app, |a| a.picture_node().is_some());
        let r = app.ui.rect(app.picture_node().unwrap()).unwrap();
        let canvas = ultar_ui::snapshot::render(&mut app.ui).unwrap();
        let img = ultar_ui::snapshot::Image::from_canvas(&canvas);
        let red = |x: usize, y: usize| {
            let at = (y * img.width as usize + x) * 4;
            img.rgba[at] > 200 && img.rgba[at + 1] < 60
        };
        let (x, y) = ((r.x + r.w / 2.0) as usize, (r.y + r.h / 2.0) as usize);
        let wide = (0..img.width as usize).filter(|x| red(*x, y)).count();
        let high = (r.y as usize..(r.y + r.h) as usize).filter(|y| red(x, *y));
        let ratio = wide as f32 / high.count() as f32;
        assert!((ratio - 16.0 / 9.0).abs() < 0.03, "{name}: {ratio}");
    }
}

/// A film from a phone held upright (its pictures lie on their side, the file says how to turn
/// them) stands upright and is higher than wide.
#[test]
fn a_film_recorded_upright_stands_upright() {
    let root = Root::new();
    for (name, file) in turned_files() {
        std::fs::write(root.0.join("media-music/أغاني").join(name), file).unwrap();
        let mut app = open(&root, Some(name), Lang::En, WIDE);
        until(&mut app, |a| a.picture_node().is_some());
        let r = app.ui.rect(app.picture_node().unwrap()).unwrap();
        let canvas = ultar_ui::snapshot::render(&mut app.ui).unwrap();
        let img = ultar_ui::snapshot::Image::from_canvas(&canvas);
        let (h, w) = (r.h, r.h * 48.0 / 64.0);
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let quarters = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(x, y)| {
            let (x, y) = (cx + x * w / 4.0, cy + y * h / 4.0);
            let at = (y as usize * img.width as usize + x as usize) * 4;
            let point = [img.rgba[at], img.rgba[at + 1], img.rgba[at + 2]];
            SQUARES.iter().position(|square| near(*square, point))
        });
        assert_eq!(quarters, [2, 0, 3, 1].map(Some), "{name}");
    }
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
    let mut app = MediaApp::with(ui, root.0.clone(), Some(uri), "/nonexistent").unwrap();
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

/// A file that ended is said once, for the log of the device: how long, how many pictures, and
/// how much of its sound the sound server took (here is none, so nothing was heard).
#[test]
fn what_a_file_did_is_said_when_it_ended() {
    let root = Root::new();
    let mut app = open(&root, Some("b.wav"), Lang::En, WIDE);
    until(&mut app, |a| a.position().is_some_and(|p| p.0 == "c.mp4"));
    let song = app.take_played().expect("the song ended");
    assert!(
        song.time >= Duration::from_millis(290) && song.pictures == 0,
        "{song:?}"
    );
    assert_eq!(app.take_played(), None, "said once");
    until(&mut app, |a| a.status() == Some(Status::Ended));
    app.poll().unwrap();
    let film = app.take_played().expect("the film ended");
    assert!(
        film.pictures > 0 && film.heard == Duration::ZERO,
        "{film:?}"
    );
    let line = film.to_string();
    assert!(line.starts_with("played to its end: "), "{line}");
    assert!(line.ends_with(" pictures, 0.0 s of sound taken"), "{line}");
}

/// The player's sound goes to its own socket at the sound server, which the shipped service file
/// makes for this app (`ultar-audiod` `tests/shipped_rights.rs`), never to another app's.
#[test]
fn the_window_plays_at_its_own_sound_socket() {
    let root = Root::new();
    let ui = Ui::new(
        PaintEnv::new(Lang::En, ThemeKind::Dark),
        InputMode::Pointer,
        Size::new(800.0, 600.0),
        ultar_media::i18n::translator(Lang::En),
    )
    .unwrap();
    let app = MediaApp::new(ui, root.0.clone(), None).unwrap();
    assert_eq!(app.pcm, ultar_media::app::SOUND_SOCKET);
    assert_eq!(app.pcm, "/run/ultar/audio/app.media.sock");
}

/// The song ends between the press on a button and the release: the button does what it says; the
/// next file waits for the release, but not until an open list is closed.
#[test]
fn a_button_that_is_held_outlives_the_end_of_the_song() {
    let root = Root::new();
    let mut app = open(&root, Some("b.wav"), Lang::En, WIDE);
    until(&mut app, |a| a.status() == Some(Status::Playing));
    app.ui.layout();
    let mute = app.button(Command::Mute).unwrap();
    let pos = app.ui.rect(mute).unwrap().center();
    let button = PointerButton::Primary;
    app.ui.handle(Event::PointerDown { pos, button });
    std::thread::sleep(Duration::from_secs(1));
    app.poll().unwrap();
    assert_eq!(app.position().unwrap().0, "b.wav");
    let actions = app.ui.handle(Event::PointerUp { pos, button }).actions;
    let pressed = |a: &Action| a.node == mute && a.kind == ActionKind::Activated;
    assert!(actions.iter().any(pressed), "{actions:?}");
    app.actions(actions).unwrap();
    until(&mut app, |a| a.position().unwrap().0 == "c.mp4");
}
