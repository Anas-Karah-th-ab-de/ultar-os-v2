//! The notice of the launcher that an app ended without anybody having asked it to
//! (`ultar-launcher`, `unexpected.rs`), as the desktop shows it: which app, what happened, and a
//! button that opens it again. `ULTAR_UPDATE_SNAPSHOTS=1` writes the references.

mod common;

use common::shots::*;
use common::*;
use ultar_bus::messages::notify::{Action, Body, Category, Post, Posted, OPEN_APP};
use ultar_bus::{Text, TextArg};
use ultar_desktop::model::services::Call;
use ultar_desktop::shell::{Effect, Opening};
use ultar_desktop::view::{banners, wallpaper, Target};
use ultar_i18n::Lang;
use ultar_ui::geom::Size;
use ultar_ui::tokens::ThemeKind;

/// The notices as the launcher posts them: the app, its name, the title, why, the button.
const CRASHED: [&str; 3] = ["crashed", "crashed", "again"];
const NOT_OPENED: [&str; 3] = ["not_opened", "ended", "retry"];

/// The banner about `app` appears.
fn fell(h: &mut Harness, (id, app): (u64, &str), name: &str, [title, why, again]: [&str; 3]) {
    let key = |word: &str| Text::key(&format!("launcher.fell.{word}"));
    h.shell.d.notes.add(Posted {
        id,
        timestamp_ms: BOARD_MS,
        sender: "system.launcher".into(),
        post: Post {
            urgency: Default::default(),
            category: Category::System,
            app_id: app.into(),
            title: key(title).with(TextArg::Verbatim(name.into())),
            body: Body::Localized(key(&format!("{why}.why"))),
            actions: vec![Action {
                id: OPEN_APP.into(),
                label: key(again),
            }],
        },
        show: Default::default(),
    });
    assert!(h.shell.d.notes.show_banner(id, BOARD_MS));
}

#[test]
fn its_button_opens_the_app_again() {
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    fell(&mut h, (7, "camera"), "Camera", CRASHED);
    h.click_bar(Target::Clock);
    h.take();
    h.click_popup(Target::NoteAction(7, 0));
    let effects = h.take();
    let app = "org.ultar.camera".to_owned();
    let open = Opening::start();
    let told = Effect::Service(Call::NoteAction(7, OPEN_APP.into()));
    for wanted in [Effect::Launch { app, open }, told] {
        assert!(effects.contains(&wanted), "{wanted:?} in {effects:?}");
    }
}

#[test]
fn the_notice_looks_as_its_references() {
    let looks = [
        (Lang::Ar, ThemeKind::Dark, ["الكاميرا", "المتصفح"]),
        (Lang::De, ThemeKind::Light, ["Kamera", "Browser"]),
        (Lang::En, ThemeKind::Dark, ["Camera", "Browser"]),
    ];
    let mut problems = Vec::new();
    for (lang, theme, [camera, browser]) in looks {
        let mut h = Harness::new(lang, theme);
        fell(&mut h, (7, "camera"), camera, NOT_OPENED);
        fell(&mut h, (8, "browser"), browser, CRASHED);
        let mut screen = blank_of(theme, SCREEN);
        let shape = ultar_desktop::model::Shape::default();
        let tr = &h.shell.tr;
        let mut ground = wallpaper::build(&h.shell.d, h.look, SCREEN, shape, tr).unwrap();
        over(&mut screen, &mut ground, SCREEN, (0, 0));
        let top = (SCREEN.h - 56.0) as i32;
        let card = banners::build(&h.shell.d, (BOARD_MS, 0), h.look, SCREEN, tr).unwrap();
        let (mut card, place) = card.expect("the banners");
        let at = (place.offset.0, top + place.offset.1);
        over(&mut screen, &mut card, place.surface, at);
        let bar = Size::new(SCREEN.w, 56.0);
        over(&mut screen, &mut h.bar, bar, (0, top));
        check("fell", lang, theme, &screen, &mut problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
