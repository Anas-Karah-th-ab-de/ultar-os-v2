//! Subtitles that are pictures (OFFEN-PLAN 9.7c): a Blu-ray's `.sup` and a DVD's `.idx` with its
//! `.sub` beside the film, the tracks of both kinds in a Matroska file, and a file chosen in the
//! picker. They lie over the film at their place, for their time, and are chosen like text.
//! `ULTAR_MEDIA_SHOTS=<dir>` keeps the pictures of the window.
#![allow(clippy::unwrap_used)]

use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_media::app::{Command, MediaApp};
use ultar_playback::fixtures::subtitles::{blu_ray, dvd, idx, sub, sup, Spots};
use ultar_playback::fixtures::{mkv_file_with_pictures, mp4_file};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::layout::Flex;
use ultar_ui::paint::{PaintEnv, TextSpec};
use ultar_ui::snapshot::{render, Image};
use ultar_ui::text::Weight;
use ultar_ui::tokens::{InputMode, ThemeKind, TypeSize};
use ultar_ui::ui::Ui;
use ultar_ui::widgets::{Label, Text};
use ultar_ui::Size;

static N: AtomicU32 = AtomicU32::new(0);
const WIDE: Size = Size::new(1200.0, 800.0);
const PHONE: Size = Size::new(360.0, 640.0);
/// Menu ids: "no subtitles", then the tracks.
const OFF: u32 = 1;
const TRACK: u32 = 10;

/// The person's videos in a folder of their own, gone with the test.
struct Videos(PathBuf);

impl Videos {
    fn new(files: &[(&str, Vec<u8>)]) -> Videos {
        let n = N.fetch_add(1, Ordering::Relaxed);
        let name = format!("ultar-media-pictures-{}-{n}", std::process::id());
        let videos = Videos(std::env::temp_dir().join(name));
        let _ = std::fs::remove_dir_all(&videos.0);
        std::fs::create_dir_all(videos.0.join("media-videos")).unwrap();
        for (name, bytes) in files {
            std::fs::write(videos.path(name), bytes).unwrap();
        }
        videos
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join("media-videos").join(name)
    }

    /// The window on the film `name` as the app starts it: nothing has been taken in yet.
    fn start(&self, name: &str, lang: Lang, size: Size) -> MediaApp {
        let tr = ultar_media::i18n::translator(lang);
        let env = PaintEnv::new(lang, ThemeKind::Dark);
        let ui = Ui::new(env, InputMode::Pointer, size, tr).unwrap();
        let uri = format!("files://media-videos/{name}");
        MediaApp::with(ui, self.0.clone(), Some(&uri), "/nonexistent").unwrap()
    }

    /// The window on the film `name`, held at its beginning.
    fn open(&self, name: &str, lang: Lang, size: Size) -> MediaApp {
        let mut app = self.start(name, lang, size);
        hold(&mut app);
        app
    }
}

impl Drop for Videos {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn until(app: &mut MediaApp, what: &str, done: impl Fn(&MediaApp) -> bool) {
    let start = Instant::now();
    loop {
        app.poll().unwrap();
        if done(app) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Waits for the film and halts it.
fn hold(app: &mut MediaApp) {
    until(app, "the film", |a| a.picture_node().is_some());
    let toggle = app.button(Command::Toggle).unwrap();
    act(app, toggle, ActionKind::Activated);
}

fn act(app: &mut MediaApp, node: ultar_ui::ui::NodeId, kind: ActionKind) {
    app.actions(vec![Action { node, kind }]).unwrap();
}

/// Moves the film to `seconds` and waits until the subtitle there is painted, or none is.
fn at(app: &mut MediaApp, seconds: f32, painted: bool) {
    let slider = app.slider().unwrap();
    act(app, slider, ActionKind::ValueChanged(seconds));
    let there = |a: &MediaApp| {
        let (now, _) = a.time().unwrap();
        (now.as_secs_f32() - seconds).abs() < 0.2 && a.paints_subtitle() == painted
    };
    until(app, &format!("{seconds} s"), there);
}

fn choose(app: &mut MediaApp, id: u32) {
    let node = app.button(Command::Subtitles).unwrap();
    act(app, node, ActionKind::MenuChosen(id));
}

fn shot(app: &mut MediaApp, name: &str) -> Image {
    let image = Image::from_canvas(&render(&mut app.ui).unwrap());
    if let Ok(dir) = std::env::var("ULTAR_MEDIA_SHOTS") {
        let path = PathBuf::from(dir).join(format!("{name}.png"));
        std::fs::write(path, image.encode_png().unwrap()).unwrap();
    }
    image
}

/// The colour of the window over the point `x`, `y` of a film of 64 × 48.
fn over(app: &mut MediaApp, x: f32, y: f32) -> [u8; 3] {
    let image = shot(app, "last");
    let r = app.ui.rect(app.picture_node().unwrap()).unwrap();
    let k = (r.w / 64.0).min(r.h / 48.0);
    let (x, y) = (
        r.x + r.w / 2.0 + (x - 32.0) * k,
        r.y + r.h / 2.0 + (y - 24.0) * k,
    );
    let pixel = (y as usize * image.width as usize + x as usize) * 4;
    image.rgba[pixel..pixel + 3].try_into().unwrap()
}

/// The framed box at 12, 36 of 40 × 9: its white and its black, painted at this moment.
fn sees_the_box(app: &mut MediaApp) -> bool {
    let white = over(app, 22.0, 40.5).iter().all(|c| *c > 240);
    let black = over(app, 12.6, 40.5).iter().all(|c| *c < 60);
    white && black
}

fn languages(app: &MediaApp) -> Vec<(Option<&str>, Option<&str>)> {
    app.tracks()
}

#[test]
fn a_blu_rays_subtitles_beside_the_film_lie_over_it() {
    let box_ = Spots::framed(40, 9);
    let sets = [
        (300, blu_ray((64, 48), Some((&box_, (12, 36))))),
        (900, blu_ray((64, 48), None)),
    ];
    let files = [("v.mp4", mp4_file(50)), ("v.sup", sup(&sets))];
    let videos = Videos::new(&files);
    let mut app = videos.open("v.mp4", Lang::De, WIDE);
    until(&mut app, "its track", |a| !a.tracks().is_empty());
    assert_eq!(languages(&app), [(None, Some("v.sup"))]);
    assert_eq!(app.track(), Some(0), "shown by itself, as text would be");
    at(&mut app, 0.6, true);
    assert!(sees_the_box(&mut app));
    assert_eq!(app.subtitle(), None, "no line of text below the film");
    at(&mut app, 1.4, false);
    assert!(!sees_the_box(&mut app));
    // off and on again in the menu, while the film is held
    at(&mut app, 0.6, true);
    choose(&mut app, OFF);
    assert!(!app.paints_subtitle() && !sees_the_box(&mut app));
    choose(&mut app, TRACK);
    until(&mut app, "again", MediaApp::paints_subtitle);
    assert!(sees_the_box(&mut app));
}

#[test]
fn both_kinds_of_tracks_in_a_matroska_film_are_chosen_in_the_menu() {
    let videos = Videos::new(&[("v.mkv", mkv_file_with_pictures())]);
    let mut app = videos.open("v.mkv", Lang::En, WIDE);
    until(&mut app, "both tracks", |a| a.tracks().len() == 2);
    let inside = [(Some("ger"), None), (Some("ara"), None)];
    assert_eq!(languages(&app), inside);
    let node = app.button(Command::Subtitles).unwrap();
    act(&mut app, node, ActionKind::Activated);
    let menu = format!("{:?}", app.ui.a11y_tree());
    for name in ["Deutsch", "العربية"] {
        assert!(menu.contains(name), "{name} is not in {menu}");
    }
    for track in [TRACK + 1, TRACK] {
        choose(&mut app, track);
        at(&mut app, 0.5, true);
        assert!(sees_the_box(&mut app), "track {track}");
    }
}

#[test]
fn a_dvds_subtitles_have_a_track_for_each_language() {
    let box_ = Spots::framed(40, 9);
    let line = || dvd(&box_, (12, 36), None);
    let (packets, at_) = sub(&[(0, 0, line()), (1, 0, line())]);
    let index = idx(
        (64, 48),
        &[("de", 0, &[(0, at_[0])]), ("ar", 1, &[(0, at_[1])])],
    );
    let files = [
        ("v.mp4", mp4_file(50)),
        ("v.idx", index.into_bytes()),
        ("v.sub", packets),
    ];
    let videos = Videos::new(&files);
    let mut app = videos.open("v.mp4", Lang::Ar, WIDE);
    until(&mut app, "both tracks", |a| a.tracks().len() == 2);
    let file = Some("v.idx");
    assert_eq!(languages(&app), [(Some("de"), file), (Some("ar"), file)]);
    until(&mut app, "painted", MediaApp::paints_subtitle);
    assert!(sees_the_box(&mut app));
}

/// A file chosen in the picker: shown at once; one that holds nothing is said to be unreadable;
/// an `.idx` finds its `.sub` beside the film.
#[test]
fn a_chosen_file_of_pictures_becomes_the_track_shown() {
    let box_ = Spots::framed(40, 9);
    let sets = [(0, blu_ray((64, 48), Some((&box_, (12, 36)))))];
    let (packets, at_) = sub(&[(0, 0, dvd(&box_, (12, 36), None))]);
    let index = idx((64, 48), &[("fr", 0, &[(0, at_[0])])]);
    let files = [
        ("v.mp4", mp4_file(50)),
        (
            "v.srt",
            b"1\n00:00:00,000 --> 00:00:01,900\nas text\n".to_vec(),
        ),
        ("other.sup", sup(&sets)),
        ("empty.sup", b"nothing of the kind".to_vec()),
        ("french.idx", index.into_bytes()),
        ("french.sub", packets),
    ];
    let videos = Videos::new(&files);
    let mut app = videos.open("v.mp4", Lang::De, WIDE);
    assert_eq!(app.subtitle(), Some("as text"));
    for (name, language) in [("other.sup", None), ("french.idx", Some("fr"))] {
        let before = app.tracks().len();
        let file = File::open(videos.path(name)).unwrap();
        app.add_pictures(file, name).unwrap();
        until(&mut app, name, |a| a.tracks().len() == before + 1);
        assert_eq!(app.track(), Some(before), "{name} is shown");
        assert_eq!(languages(&app)[before], (language, Some(name)));
        until(&mut app, "painted", MediaApp::paints_subtitle);
        assert!(sees_the_box(&mut app) && app.subtitle().is_none());
        assert!(!app.subtitle_failed());
    }
    let shown = app.track();
    let file = File::open(videos.path("empty.sup")).unwrap();
    app.add_pictures(file, "empty.sup").unwrap();
    until(&mut app, "said", MediaApp::subtitle_failed);
    assert_eq!((app.track(), app.tracks().len()), (shown, 3));
}

/// `accessibility.captions` off, as the app is started: the tracks are found after that, none is
/// shown by itself, the menu has them.
#[test]
fn without_captions_no_picture_is_shown_by_itself() {
    let videos = Videos::new(&[("v.mkv", mkv_file_with_pictures())]);
    let mut app = videos.start("v.mkv", Lang::En, WIDE);
    app.hide_captions().unwrap();
    until(&mut app, "both tracks", |a| a.tracks().len() == 2);
    assert_eq!(app.track(), None);
    hold(&mut app);
    let slider = app.slider().unwrap();
    act(&mut app, slider, ActionKind::ValueChanged(0.5));
    for _ in 0..40 {
        app.poll().unwrap();
        assert!(!app.paints_subtitle());
        std::thread::sleep(Duration::from_millis(5));
    }
    choose(&mut app, TRACK);
    until(&mut app, "chosen", MediaApp::paints_subtitle);
}

/// `text` as a disc has it: white letters with a dark edge.
fn written(text: &str, lang: Lang) -> Spots {
    let mut env = PaintEnv::new(lang, ThemeKind::Dark);
    env.scale = 2.0;
    let tr = ultar_media::i18n::translator(lang);
    let size = Size::new(460.0, 34.0);
    let mut ui = Ui::new(env, InputMode::Pointer, size, tr).unwrap();
    let middle = Flex::row().main(ultar_ui::layout::MainAlign::Center);
    ui.set_root_flex(middle);
    let bold = TextSpec::new(TypeSize::S20).weight(Weight::Semibold);
    let root = ui.root();
    let line = Text::new(Label::data(text)).spec(bold);
    ui.add(root, line).unwrap();
    let image = Image::from_canvas(&render(&mut ui).unwrap());
    let (w, h) = (image.width as i32, image.height as i32);
    let light = |x: i32, y: i32| {
        let inside = (0..w).contains(&x) && (0..h).contains(&y);
        inside && image.rgba[((y * w + x) * 4) as usize] > 140
    };
    let colour = |x: i32, y: i32| match () {
        () if light(x, y) => 1,
        () if (-2..=2).any(|i| (-2..=2).any(|k| light(x + i, y + k))) => 2,
        () => 0,
    };
    let rows = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
    Spots {
        width: w as u16,
        height: h as u16,
        colours: rows.map(|(x, y)| colour(x, y)).collect(),
    }
}

/// Real letters on a film in HD, in the window and on a phone upright: the line lies inside the
/// window, on the phone large enough to be read.
#[test]
fn real_letters_can_be_read_on_every_screen() {
    for (lang, text) in [
        (Lang::Ar, "لا أحد يعرف إلى أين يمضي هذا الطريق."),
        (Lang::De, "Niemand weiß, wohin dieser Weg führt."),
    ] {
        let line = written(text, lang);
        let place = ((1920 - line.width) / 2, 960);
        let set = blu_ray((1920, 1080), Some((&line, place)));
        let files = [("v.mp4", mp4_file(50)), ("v.sup", sup(&[(0, set)]))];
        let videos = Videos::new(&files);
        for size in [WIDE, PHONE] {
            let mut app = videos.open("v.mp4", lang, size);
            until(&mut app, "painted", MediaApp::paints_subtitle);
            let name = format!("media-bilduntertitel-{}-{}", lang.code(), size.w);
            let image = shot(&mut app, &name);
            let row = |y: usize| {
                let from = y * image.width as usize * 4;
                &image.rgba[from..from + image.width as usize * 4]
            };
            let r = app.ui.rect(app.picture_node().unwrap()).unwrap();
            let light = |y: &usize| {
                let bright = |p: &&[u8]| p[..3].iter().all(|c| *c > 200);
                row(*y).chunks(4).filter(bright).count() > 3
            };
            let lines: Vec<usize> = (r.y as usize..(r.y + r.h) as usize).filter(light).collect();
            let high = lines.last().unwrap() - lines[0];
            let readable = (9..60).contains(&high);
            assert!(readable, "{lang:?} {size:?}: letters {high} high");
        }
    }
}
