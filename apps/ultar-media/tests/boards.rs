//! The boards MediaVideo and MediaMusic (OFFEN-PLAN 9.7c–e): every `media.*` action of
//! docs/referenz/CLICKS.md that they add, clicked on a real temporary folder.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_media::app::{Command, MediaApp};
use ultar_media::playlist::Repeat;
use ultar_playback::fixtures::{mkv_file, mp4_file, mp4_file_with_text, wav};
use ultar_playback::player::Status;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::widgets::Label;
use ultar_ui::Size;

static N: AtomicU32 = AtomicU32::new(0);
const FOLDER: &str = "files://media-music/%D8%A3%D8%BA%D8%A7%D9%86%D9%8A";
const WIDE: Size = Size::new(1200.0, 800.0);

struct Root(PathBuf);

impl Root {
    fn new() -> Root {
        let dir = std::env::temp_dir().join(format!(
            "ultar-media-boards-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("media-music/أغاني");
        std::fs::create_dir_all(&folder).unwrap();
        for n in ["a.wav", "b.wav", "c.wav", "d.wav"] {
            std::fs::write(folder.join(n), wav(48_000, 0.3)).unwrap();
        }
        Root(dir)
    }

    fn folder(&self) -> PathBuf {
        self.0.join("media-music/أغاني")
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open(root: &Root, name: &str, lang: Lang) -> MediaApp {
    sized(root, name, lang, WIDE)
}

fn sized(root: &Root, name: &str, lang: Lang, size: Size) -> MediaApp {
    let ui = Ui::new(
        PaintEnv::new(lang, ThemeKind::Light),
        InputMode::Pointer,
        size,
        ultar_media::i18n::translator(lang),
    )
    .unwrap();
    let uri = format!("{FOLDER}/{name}");
    let mut app = MediaApp::with(ui, root.0.clone(), Some(&uri), "/nonexistent").unwrap();
    app.ui.layout();
    app
}

fn until(app: &mut MediaApp, done: impl Fn(&MediaApp) -> bool) -> bool {
    let start = Instant::now();
    loop {
        app.poll().unwrap();
        if done(app) {
            return true;
        }
        if start.elapsed() > Duration::from_secs(20) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn act(app: &mut MediaApp, node: ultar_ui::ui::NodeId, kind: ActionKind) {
    app.actions(vec![Action { node, kind }]).unwrap();
}

fn press(app: &mut MediaApp, command: Command) {
    let node = app.button(command).unwrap_or_else(|| panic!("{command:?}"));
    act(app, node, ActionKind::Activated);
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

fn name(app: &MediaApp) -> String {
    app.position().unwrap().0.to_owned()
}

/// What is drawn at the button of `command`.
fn sign(app: &mut MediaApp, command: Command) -> Vec<u8> {
    app.ui.layout();
    let r = app.ui.rect(app.button(command).unwrap()).unwrap();
    let canvas = ultar_ui::snapshot::render(&mut app.ui).unwrap();
    let img = ultar_ui::snapshot::Image::from_canvas(&canvas);
    let (x, y, w, h) = (r.x as usize, r.y as usize, r.w as usize, r.h as usize);
    let row = |y: usize| &img.rgba[(y * img.width as usize + x) * 4..][..w * 4];
    (y..y + h).flat_map(row).copied().collect()
}

/// Boards MediaPictures and MediaMusic: in Arabic the previous file is at the right, and its sign
/// is the one every player has; beside the two sliders stands no share in percent.
#[test]
fn the_track_signs_do_not_turn_and_the_sliders_have_no_numbers() {
    let root = Root::new();
    // (long enough to be looked at)
    std::fs::write(root.folder().join("b.wav"), wav(48_000, 30.0)).unwrap();
    let mut signs = Vec::new();
    for lang in [Lang::En, Lang::Ar] {
        let mut app = open(&root, "b.wav", lang);
        assert!(until(&mut app, |a| a.enabled(Command::Prev)));
        press(&mut app, Command::Toggle);
        keep(&mut app, &format!("media-zeichen-{}", lang.code()));
        let signs_here = [Command::Prev, Command::Next].map(|c| sign(&mut app, c));
        assert_ne!(signs_here[0], signs_here[1]);
        signs.push(signs_here);
        let x = |c| app.ui.rect(app.button(c).unwrap()).unwrap().x;
        assert_eq!(x(Command::Prev) > x(Command::Next), lang == Lang::Ar);
        let draw = || ultar_ui::snapshot::render(&mut app.ui).unwrap();
        let (_, seen) = ultar_ui::audit::record(draw);
        let share = seen.texts.iter().find(|t| t.text.contains('%'));
        assert!(share.is_none(), "{lang:?}: {share:?}");
        // (a reader is still told how loud it is)
        let nodes = app.ui.a11y_tree();
        let tr = app.ui.translator().clone();
        let volume = tr.t("media.volume").into_owned();
        let said = nodes.iter().map(|n| n.describe(&tr));
        let said = said.filter(|t| t.contains(&volume)).collect::<Vec<_>>();
        assert!(said.iter().any(|t| t.contains("100")), "{said:?}");
    }
    assert!(signs[0] == signs[1], "the same signs in Arabic");
}

#[test]
fn media_volume_and_media_mute_are_the_apps_own() {
    let root = Root::new();
    let mut app = open(&root, "a.wav", Lang::Ar);
    assert_eq!(app.volume(), (1.0, false));
    let slider = app.volume_node().unwrap();
    act(&mut app, slider, ActionKind::ValueChanged(70.0));
    assert_eq!(app.volume(), (0.7, false));
    press(&mut app, Command::Mute);
    assert_eq!(app.volume(), (0.7, true));
    let slider = app.volume_node().unwrap();
    assert!(app.ui.is_disabled(slider), "muted: the slider rests");
    key(&mut app, Key::Char('m'));
    assert_eq!(app.volume(), (0.7, false));
    // the next file keeps the app's volume
    press(&mut app, Command::Next);
    assert_eq!(name(&app), "b.wav");
    assert_eq!(app.volume(), (0.7, false));
}

fn key(app: &mut MediaApp, key: Key) {
    let modifiers = Modifiers::default();
    app.key(Event::Key { key, modifiers }).unwrap();
}

#[test]
fn media_subtitles_lists_the_tracks_and_media_subtitle_track_chooses_one() {
    let root = Root::new();
    let with_text = mp4_file_with_text(50, &[(0, 900, "من الملف")]);
    std::fs::write(root.folder().join("v.mp4"), &with_text).unwrap();
    std::fs::write(
        root.folder().join("v.srt"),
        "1\n00:00:00,000 --> 00:00:00,900\nfrom the srt\n",
    )
    .unwrap();
    std::fs::write(
        root.folder().join("v.vtt"),
        "WEBVTT\n\n00:00.000 --> 00:00.900\nfrom the vtt\n",
    )
    .unwrap();
    let mut app = open(&root, "v.mp4", Lang::En);
    assert!(until(&mut app, |a| a.status() == Some(Status::Playing)));
    press(&mut app, Command::Toggle);
    // beside the file first, then the track inside it
    assert_eq!(
        app.tracks(),
        [
            (None, Some("v.srt")),
            (None, Some("v.vtt")),
            (Some("ara"), None)
        ]
    );
    assert_eq!(app.track(), Some(0));
    let seek = |app: &mut MediaApp| {
        let node = app.slider().unwrap();
        act(app, node, ActionKind::ValueChanged(0.5));
        app.poll().unwrap();
        app.subtitle().map(str::to_owned)
    };
    assert_eq!(seek(&mut app).as_deref(), Some("from the srt"));
    let menu = app.button(Command::Subtitles).unwrap();
    press(&mut app, Command::Subtitles);
    assert_eq!(app.ui.menu_owner(), Some(menu), "the list of tracks opens");
    // the third entry after "No subtitles": the track inside the file (menu id 10 + 2)
    act(&mut app, menu, ActionKind::MenuChosen(12));
    assert_eq!(app.track(), Some(2));
    assert_eq!(seek(&mut app).as_deref(), Some("من الملف"));
    act(&mut app, menu, ActionKind::MenuChosen(1));
    assert_eq!(app.track(), None);
    assert_eq!(seek(&mut app), None, "off");
}

/// `accessibility.captions` off: no track by itself – not of the first video, not of the next –
/// and the menu still shows one.
#[test]
fn without_captions_a_video_starts_without_subtitles() {
    let root = Root::new();
    let film = mp4_file_with_text(50, &[(0, 900, "inside")]);
    // (the second one comes before the music of the folder, `a.wav`)
    for name in ["a.mp4", "a.next.mp4"] {
        std::fs::write(root.folder().join(name), &film).unwrap();
    }
    let mut app = open(&root, "a.mp4", Lang::De);
    assert_eq!(app.track(), Some(0), "shown by itself");
    app.hide_captions().unwrap();
    assert_eq!((app.track(), app.tracks().len()), (None, 1));
    press(&mut app, Command::Next);
    assert!(until(&mut app, |a| a.status() == Some(Status::Playing)));
    assert_eq!((app.track(), app.tracks().len()), (None, 1));
    assert_eq!(app.subtitle(), None);
    let menu = app.button(Command::Subtitles).unwrap();
    press(&mut app, Command::Subtitles);
    act(&mut app, menu, ActionKind::MenuChosen(10));
    assert_eq!(app.track(), Some(0), "chosen in the menu");
}

#[test]
fn media_fullscreen_asks_for_full_screen_and_esc_leaves_it() {
    let root = Root::new();
    std::fs::write(root.folder().join("v.mp4"), mp4_file(50)).unwrap();
    let mut app = open(&root, "v.mp4", Lang::Ar);
    assert!(
        until(&mut app, |a| a.enabled(Command::Fullscreen)),
        "pictures come"
    );
    press(&mut app, Command::Fullscreen);
    assert!(app.fullscreen());
    key(&mut app, Key::Escape);
    assert!(!app.fullscreen());
    key(&mut app, Key::Char('f'));
    assert!(app.fullscreen());
}

#[test]
fn media_list_shuffle_repeat_and_the_entries() {
    let root = Root::new();
    let mut app = open(&root, "a.wav", Lang::En);
    assert!(
        app.list_item("a.wav").is_none(),
        "the list is hidden at first"
    );
    press(&mut app, Command::List);
    let c = app.list_item("c.wav").expect("the list shows the folder");
    act(&mut app, c, ActionKind::Activated);
    assert_eq!(name(&app), "c.wav", "media.list.item plays the entry");
    // repeat: off → the list → this file
    press(&mut app, Command::Repeat);
    assert_eq!(app.play_list().repeat, Repeat::List);
    press(&mut app, Command::Next);
    press(&mut app, Command::Next);
    assert_eq!(name(&app), "a.wav", "after the last the list starts again");
    press(&mut app, Command::Repeat);
    assert_eq!(app.play_list().repeat, Repeat::One);
    // the file plays to its end and again from the start
    let late = |a: &MediaApp| a.time().is_some_and(|t| t.0 > Duration::from_millis(200));
    assert!(until(&mut app, late));
    let again = until(&mut app, |a| {
        a.time().is_some_and(|t| t.0 < Duration::from_millis(150))
            && a.status() == Some(Status::Playing)
    });
    assert!(again && name(&app) == "a.wav");
    press(&mut app, Command::Repeat);
    // random order: every file once
    press(&mut app, Command::Shuffle);
    assert!(app.play_list().shuffle);
    let mut seen = vec![name(&app)];
    for _ in 0..3 {
        press(&mut app, Command::Next);
        seen.push(name(&app));
    }
    seen.sort();
    assert_eq!(seen, ["a.wav", "b.wav", "c.wav", "d.wav"]);
    assert!(
        !app.enabled(Command::Next),
        "the round is over without repeat"
    );
}

/// A folder with far more songs than a window is high: the list scrolls to its last one, and the
/// name of the song, its commands and its tools stay where they are.
#[test]
fn a_long_play_list_leaves_the_player_in_reach() {
    let root = Root::new();
    for n in 0..60 {
        let file = root.folder().join(format!("song {n:02}.wav"));
        std::fs::write(file, wav(8_000, 0.1)).unwrap();
    }
    for lang in [Lang::De, Lang::Ar] {
        for (w, h) in [
            (360.0, 640.0),
            (640.0, 360.0),
            (900.0, 600.0),
            (1200.0, 800.0),
        ] {
            let mut app = sized(&root, "a.wav", lang, Size::new(w, h));
            press(&mut app, Command::List);
            let last = app.list_item("song 59.wav").unwrap();
            app.ui.scroll_into_view(last).unwrap();
            app.ui.layout();
            keep(&mut app, &format!("media-liste-{}-{w}", lang.code()));
            let mut nodes = vec![last, app.lists_node().unwrap()];
            nodes.push(app.volume_node().unwrap());
            for command in [Command::Toggle, Command::List, Command::Save] {
                nodes.push(app.button(command).unwrap());
            }
            for (i, node) in nodes.into_iter().enumerate() {
                let r = app.ui.rect(node).unwrap();
                let inside =
                    r.x >= 0.0 && r.x + r.w <= w + 0.5 && r.y >= 0.0 && r.y + r.h <= h + 0.5;
                assert!(inside, "{lang:?} {w} × {h}: {i} at {r:?}");
            }
        }
    }
}

/// The list stays where the person scrolled it, brings the next song into view when it begins, and
/// in a folder of hundreds shows the part around the song that plays.
#[test]
fn the_play_list_stays_scrolled_and_follows_the_song() {
    let root = Root::new();
    for n in 0..300 {
        let file = root.folder().join(format!("song {n:03}.wav"));
        std::fs::write(file, wav(8_000, 0.2)).unwrap();
    }
    let mut app = sized(&root, "song 250.wav", Lang::En, Size::new(360.0, 640.0));
    press(&mut app, Command::Toggle);
    press(&mut app, Command::List);
    let seen = |app: &mut MediaApp, name: &str| {
        let node = app.list_item(name).unwrap_or_else(|| panic!("{name}"));
        app.ui.layout();
        let list = app.ui.rect(app.lists_node().unwrap()).unwrap();
        let r = app.ui.rect(node).unwrap();
        (r.y >= list.y + list.h && r.y + r.h <= 640.0).then_some(r.y)
    };
    assert!(seen(&mut app, "song 250.wav").is_some(), "it plays");
    assert!(app.list_item("song 000.wav").is_none(), "far from it");
    let last = app.list_item("song 299.wav").unwrap();
    app.ui.scroll_into_view(last).unwrap();
    let place = seen(&mut app, "song 299.wav");
    assert!(place.is_some());
    press(&mut app, Command::Mute);
    assert_eq!(seen(&mut app, "song 299.wav"), place, "not moved by a tool");
    press(&mut app, Command::Next);
    assert_eq!(name(&app), "song 251.wav");
    assert!(seen(&mut app, "song 251.wav").is_some(), "the next song");
    let count = Some(Label::key_count("media.list.count", "count", 304));
    assert!(app.ui.a11y_tree().iter().any(|n| n.name == count));
}

#[test]
fn media_list_save_and_media_list_choose() {
    let root = Root::new();
    let mut app = open(&root, "a.wav", Lang::En);
    press(&mut app, Command::List);
    // the name is asked: a name with a folder part is refused under the field
    press(&mut app, Command::Save);
    let field = app.name_field().expect("the question for the name");
    assert_eq!(app.ui.text(field).unwrap(), "List 1");
    app.ui.set_text(field, "../x").unwrap();
    press(&mut app, Command::SaveName);
    assert!(app.ui.error(field).is_some());
    app.ui.set_text(field, "Evening drive").unwrap();
    // the window is built anew (another size: the keyboard on the screen came): nothing is lost
    app.rebuild().unwrap();
    let field = app.name_field().unwrap();
    assert_eq!(app.ui.text(field).unwrap(), "Evening drive");
    press(&mut app, Command::SaveName);
    assert!(app.name_field().is_none(), "the question closed");
    let saved = std::fs::read_to_string(root.folder().join("Evening drive.m3u8")).unwrap();
    assert_eq!(saved, "#EXTM3U\na.wav\nb.wav\nc.wav\nd.wav\n");
    assert_eq!(app.saved_lists().1, Some("Evening drive.m3u8"));
    // a taken name is said too; Cancel saves nothing
    press(&mut app, Command::Save);
    let field = app.name_field().unwrap();
    app.ui.set_text(field, "Evening drive").unwrap();
    press(&mut app, Command::SaveName);
    assert!(app.ui.error(field).is_some());
    press(&mut app, Command::SaveCancel);
    assert!(app.name_field().is_none());
    std::fs::rename(
        root.folder().join("Evening drive.m3u8"),
        root.folder().join("List 1.m3u8"),
    )
    .unwrap();
    // a list written by hand: only its files, in its order; one that is gone is left out
    std::fs::write(
        root.folder().join("Evening.m3u8"),
        "#EXTM3U\nd.wav\nmissing.wav\nb.wav\n../x.wav\n",
    )
    .unwrap();
    let mut app = open(&root, "a.wav", Lang::En);
    press(&mut app, Command::List);
    assert_eq!(app.saved_lists().0, ["Evening.m3u8", "List 1.m3u8"]);
    let choose = app.lists_node().unwrap();
    act(&mut app, choose, ActionKind::Selected(1));
    assert_eq!(app.play_list().names, ["d.wav", "b.wav"]);
    assert_eq!(name(&app), "d.wav", "the list starts with its first file");
    press(&mut app, Command::Next);
    assert_eq!(name(&app), "b.wav");
    let choose = app.lists_node().unwrap();
    act(&mut app, choose, ActionKind::Selected(0));
    assert_eq!(app.play_list().names.len(), 4, "back to the folder");
}

#[test]
fn media_list_item_is_reordered_by_dragging() {
    let root = Root::new();
    let mut app = open(&root, "a.wav", Lang::Ar);
    press(&mut app, Command::List);
    let (d, b) = (
        app.list_item("d.wav").unwrap(),
        app.list_item("b.wav").unwrap(),
    );
    act(
        &mut app,
        d,
        ActionKind::DragEnded {
            delta: ultar_ui::geom::Point::new(0.0, -80.0),
            target: Some(b),
        },
    );
    assert_eq!(app.play_list().names, ["a.wav", "d.wav", "b.wav", "c.wav"]);
    press(&mut app, Command::Next);
    assert_eq!(name(&app), "d.wav", "the new order is played");
}

#[test]
fn a_subtitle_file_chosen_in_the_picker_becomes_a_track() {
    let root = Root::new();
    std::fs::write(root.folder().join("v.mp4"), mp4_file(50)).unwrap();
    let mut app = open(&root, "v.mp4", Lang::En);
    assert!(until(&mut app, |a| a.status() == Some(Status::Playing)));
    press(&mut app, Command::Toggle);
    assert!(app.tracks().is_empty());
    // a video without tracks still has the menu: "Add a subtitle file…" (id 2); without a bus
    // the picker cannot ask, which is said
    let menu = app.button(Command::Subtitles).unwrap();
    act(&mut app, menu, ActionKind::MenuChosen(2));
    assert!(app.subtitle_failed());
    let srt = "1\n00:00:00,000 --> 00:00:00,900\nfrom the picker\n";
    assert!(app.add_subtitles("other.srt", srt).unwrap());
    assert_eq!(app.tracks(), [(None, Some("other.srt"))]);
    assert_eq!(app.track(), Some(0));
    let node = app.slider().unwrap();
    act(&mut app, node, ActionKind::ValueChanged(0.5));
    app.poll().unwrap();
    assert_eq!(app.subtitle(), Some("from the picker"));
    // a file without lines is said
    assert!(!app.add_subtitles("empty.srt", "nothing").unwrap());
    assert!(app.subtitle_failed());
    // with tracks the menu has the entry; chosen without a picker it is said, nothing breaks
    let menu = app.button(Command::Subtitles).unwrap();
    act(&mut app, menu, ActionKind::MenuChosen(2));
    assert!(app.subtitle_failed());
}

/// OFFEN-PLAN 9.7d: a saved list may name files of folders below its own; it is followed from
/// folder to folder and back, and a file that is not there or leaves the folder is left out.
#[test]
fn a_saved_list_plays_through_several_folders() {
    let root = Root::new();
    for n in ["CD 1", "CD 2"] {
        std::fs::create_dir_all(root.folder().join(n)).unwrap();
        std::fs::write(root.folder().join(n).join("x.wav"), wav(48_000, 0.3)).unwrap();
    }
    std::fs::write(root.0.join("media-music/out.wav"), wav(48_000, 0.3)).unwrap();
    let list = "#EXTM3U\nCD 1/x.wav\n../out.wav\nb.wav\nCD 2/x.wav\nCD 3/x.wav\n";
    std::fs::write(root.folder().join("all.m3u8"), list).unwrap();
    let mut app = open(&root, "a.wav", Lang::En);
    app.command(Command::List).unwrap();
    let lists = app.lists_node().unwrap();
    let choose = |app: &mut MediaApp, node, i| {
        let kind = ActionKind::Selected(i);
        app.actions(vec![Action { node, kind }]).unwrap();
    };
    choose(&mut app, lists, 1);
    assert_eq!(app.play_list().names, ["CD 1/x.wav", "b.wav", "CD 2/x.wav"]);
    // the file that played is not in the list: its first one plays
    assert!(app.list_item("CD 1/x.wav").is_some());
    for next in ["b.wav", "x.wav"] {
        app.command(Command::Next).unwrap();
        assert_eq!(app.position().unwrap().0, next);
        assert_eq!(
            app.saved_lists().1,
            Some("all.m3u8"),
            "the list is followed"
        );
    }
    assert!(!app.enabled(Command::Next), "the last one");
    app.command(Command::Prev).unwrap();
    assert_eq!(app.position().unwrap().0, "b.wav");
    // by itself: b ends, the file of the other folder follows and the list stays
    assert!(until(&mut app, |a| a.position().unwrap().0 == "x.wav"));
    assert_eq!(
        app.saved_lists(),
        (&["all.m3u8".to_owned()][..], Some("all.m3u8"))
    );
    // "This folder" now means the folder of the file that plays
    let lists = app.lists_node().unwrap();
    choose(&mut app, lists, 0);
    assert_eq!(app.play_list().names, ["x.wav"]);
    assert!(app.saved_lists().0.is_empty());
}

/// OFFEN-PLAN 9.7c: the text tracks inside a Matroska file are listed; the first one is shown
/// unless a file lies beside the video.
#[test]
fn a_matroska_film_shows_its_pictures_and_its_own_subtitles() {
    let root = Root::new();
    std::fs::write(root.folder().join("film.mkv"), mkv_file()).unwrap();
    std::fs::write(root.folder().join("other.mkv"), mkv_file()).unwrap();
    let beside = "1\n00:00:00,000 --> 00:00:01,900\nbeside\n";
    std::fs::write(root.folder().join("other.srt"), beside).unwrap();
    let mut app = open(&root, "film.mkv", Lang::En);
    assert!(until(&mut app, |a| a.tracks().len() == 2));
    let languages: Vec<_> = app.tracks().iter().map(|t| t.0).collect();
    assert_eq!(languages, [Some("ara"), Some("eng")]);
    assert_eq!(app.track(), Some(0));
    assert!(until(&mut app, |a| a.picture_node().is_some()), "pictures");
    let at = |app: &mut MediaApp, seconds: f32| {
        let node = app.slider().unwrap();
        let kind = ActionKind::ValueChanged(seconds);
        app.actions(vec![Action { node, kind }]).unwrap();
        app.poll().unwrap();
        app.subtitle().map(str::to_owned)
    };
    if app.status() == Some(Status::Playing) {
        app.command(Command::Toggle).unwrap();
    }
    assert_eq!(at(&mut app, 0.6).as_deref(), Some("مرحبا بكم"));
    app.choose_track(Some(1)).unwrap();
    assert_eq!(at(&mut app, 0.6).as_deref(), Some("One, two"));
    let mut other = open(&root, "other.mkv", Lang::En);
    assert!(until(&mut other, |a| a.tracks().len() == 3));
    assert_eq!(other.track(), Some(0), "the file beside the video stays");
}
