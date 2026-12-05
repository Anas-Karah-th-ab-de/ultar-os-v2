//! The start page of Settings (UI plan §3.4, L6d): opened when no area is asked for, a
//! greeting with the person's name, six cards from the real states – each opens its area –,
//! the security card green only when every line is proven, "Install now" installs, and the
//! last changes with "Take back" and "Show all".

mod common;

use common::living::*;
use common::*;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::areas::{index_of, AREAS};
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;

fn home(world: &ultar_settings::service::fake::Shared, lang: Lang) -> App {
    app(
        world,
        lang,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "home",
    )
}

fn texts(app: &mut App) -> Vec<String> {
    app.ui
        .a11y_tree()
        .iter()
        .flat_map(|n| [n.name.clone(), n.value.clone()])
        .flatten()
        // without the isolation marks around the data in a text
        .map(|l| {
            l.resolve(app.ui.translator())
                .replace(['\u{2068}', '\u{2069}'], "")
        })
        .collect()
}

fn shows(app: &mut App, part: &str) -> bool {
    texts(app).iter().any(|t| t.contains(part))
}

fn cards(app: &App) -> Vec<&'static str> {
    app.view
        .entries()
        .into_iter()
        .filter_map(|(_, a)| match a {
            Act::HomeCard(i) => Some(AREAS[i].id),
            _ => None,
        })
        .collect()
}

#[test]
fn the_start_page_greets_and_shows_six_cards_from_the_real_states() {
    let world = living_world();
    let mut app = home(&world, Lang::En);
    assert!(shows(&mut app, "Hello, Anas"), "{:?}", texts(&mut app));
    assert_eq!(
        cards(&app),
        [
            "wifi",
            "sound",
            "appearance",
            "privacy",
            "updates",
            "storage"
        ]
    );
    for line in ["Werkstatt · signal 71 %", "Speakers · 40 %"] {
        assert!(shows(&mut app, line), "{line} in {:?}", texts(&mut app));
    }
    assert!(shows(&mut app, "of"), "storage used of total");
    // the start page is the first entry of the sidebar, marked
    assert_eq!(app.view.nav_areas.first().copied(), index_of("home"));
}

#[test]
fn a_card_opens_its_area_and_the_sidebar_marks_it() {
    let world = living_world();
    let mut app = home(&world, Lang::Ar);
    let sound = index_of("sound").unwrap();
    let card = app.view.node(Act::HomeCard(sound)).expect("sound card");
    click(&mut app, card);
    assert_eq!(app.state.area, sound);
    assert!(app.view.node(Act::SoundVolume).is_some(), "the Sound page");
}

#[test]
fn the_security_card_is_green_only_when_everything_is_proven() {
    use ultar_settings::view::security::{standing, Standing};
    let world = living_world();
    // a release waits: one thing needs the person, no green mark
    let mut app = home(&world, Lang::En);
    assert_eq!(standing(&app.state), Standing::Tasks(1));
    assert!(shows(&mut app, "1 thing needs you"));
    let proven = app
        .ui
        .translator()
        .t("app.settings.security.proven")
        .into_owned();
    assert!(!shows(&mut app, &proven), "no green mark");
    // up to date: every line proven
    world.borrow_mut().system.security.2 = Some(("update.state.idle".into(), None));
    let mut app = home(&world, Lang::En);
    assert_eq!(standing(&app.state), Standing::Protected);
    assert!(shows(&mut app, "Everything is protected"));
    // nothing reported: not checked, never green
    world.borrow_mut().system.security.1 = None;
    let app = home(&world, Lang::En);
    assert_eq!(standing(&app.state), Standing::Unchecked);
}

#[test]
fn install_now_installs_the_downloaded_release() {
    let world = living_world();
    let mut app = home(&world, Lang::En);
    let install = app.view.node(Act::UpdateInstall).expect("Install now");
    click(&mut app, install);
    assert!(
        log(&world).iter().any(|l| l == "update.apply"),
        "{:?}",
        log(&world)
    );
    assert_eq!(
        app.state.drivers.firmware.as_ref().map(|f| f.0.as_str()),
        Some("update.state.applying")
    );
}

#[test]
fn the_last_changes_are_five_with_take_back_and_show_all() {
    let world = living_world();
    let mut app = home(&world, Lang::En);
    assert!(app.view.node(Act::HistoryUndo(4)).is_some());
    assert!(app.view.node(Act::HistoryUndo(5)).is_none(), "five at most");
    let undo = app.view.node(Act::HistoryUndo(0)).expect("take back");
    click(&mut app, undo);
    assert!(
        log(&world).iter().any(|l| l == "settings.undo 7"),
        "the newest"
    );
    let all = app.view.node(Act::OpenHistory).expect("Show all");
    click(&mut app, all);
    assert_eq!(AREAS[app.state.area].id, "history");
    assert!(
        app.view.node(Act::HistoryUndo(6)).is_some(),
        "all seven there"
    );
}

#[test]
fn services_that_are_missing_leave_their_card_saying_so() {
    let world = board_world(1, true);
    let mut app = home(&world, Lang::En);
    assert_eq!(cards(&app).len(), 6, "every card stays");
    let missing = app
        .ui
        .translator()
        .t("app.settings.summary.no_service")
        .into_owned();
    assert!(shows(&mut app, &missing));
    assert!(shows(&mut app, "Welcome"), "no name: a plain greeting");
}

/// Every page with a state of its own says it in one line under its title (UI plan §3.4).
#[test]
fn a_page_says_its_state_under_its_title() {
    let world = living_world();
    for (area, line) in [
        ("wifi", "Werkstatt · signal 71 %"),
        ("sound", "Speakers · 40 %"),
        ("history", "7 changes"),
        ("storage", "of 476.8 GB used"),
    ] {
        let mut app = app(
            &world,
            Lang::En,
            ThemeKind::Dark,
            content_size(1440.0, 900.0),
            area,
        );
        assert!(
            shows(&mut app, line),
            "{area}: {line} in {:?}",
            texts(&mut app)
        );
    }
}
