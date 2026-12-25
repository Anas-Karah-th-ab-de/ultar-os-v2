//! The start surface (UI plan §3.4 "Start") as scenarios: each click or key gives its effect
//! (an app started, a pin moved and kept, Settings opened at a place) or its state (the
//! page shown, the caret in the search, a group of results). Every state of the surface
//! has its own words: no launcher, nothing pinned, nothing opened, history off, no results.

mod common;

use common::*;
use ultar_desktop::model::history::Record;
use ultar_desktop::model::search::Hit;
use ultar_desktop::model::{Open, StartView};
use ultar_desktop::shell::{Effect, Opening, Outcome};
use ultar_desktop::view::start_parts::item;
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_ui::event::ActionKind;
use ultar_ui::tokens::ThemeKind;

const SUPER: u16 = 125;
const TAB: u16 = 15;
const A: u16 = 30;
const S: u16 = 31;

fn harness() -> Harness {
    Harness::new(Lang::En, ThemeKind::Dark)
}

fn launched(h: &mut Harness) -> Vec<String> {
    h.take()
        .into_iter()
        .filter_map(|e| match e {
            Effect::Launch { app, .. } => Some(app),
            _ => None,
        })
        .collect()
}

/// What a screen reader says on the open popup contains `text`.
fn says(h: &mut Harness, text: &str) -> bool {
    let tr = h.shell.tr.clone();
    let p = h.popup.as_mut().expect("a popup is open");
    p.view
        .ui
        .a11y_tree()
        .iter()
        .any(|n| n.describe(&tr).contains(text))
}

/// The open popup says the catalog text of `key`.
fn has_text(h: &mut Harness, key: &str) -> bool {
    let wanted = h.shell.tr.t(key).into_owned();
    says(h, &wanted)
}

#[test]
fn the_start_button_and_super_open_the_start_surface_with_the_caret_in_the_search() {
    let mut h = harness();
    h.click_bar(Target::Start);
    assert_eq!(h.shell.d.open, Open::Start(StartView::Home));
    let p = h.popup.as_ref().unwrap();
    let field = p.view.node(&Target::SearchField).unwrap();
    assert_eq!(
        p.view.ui.focused(),
        Some(field),
        "typing goes to the search"
    );
    assert!(h.popup_target(&Target::StartPin("org.ultar.files".into())));
    // A second click closes it; Super opens and closes it the same way.
    h.click_bar(Target::Start);
    assert_eq!(h.shell.d.open, Open::None);
    let out = h.shell.on_shell_key(SUPER);
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::Start(StartView::Home));
    let out = h.shell.on_shell_key(SUPER);
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::None);
}

#[test]
fn the_search_button_and_super_s_open_start_on_its_search_and_never_close_it() {
    let mut h = harness();
    assert!(!h.bar.ui.is_disabled(h.bar.node(&Target::Search).unwrap()));
    h.click_bar(Target::Search);
    assert_eq!(h.shell.d.open, Open::Start(StartView::Home));
    h.click_bar(Target::Search);
    assert_eq!(h.shell.d.open, Open::Start(StartView::Home), "stays open");
    let out = h.shell.on_shell_key(S);
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::Start(StartView::Home));
}

#[test]
fn super_a_shows_every_app_and_super_tab_the_overview() {
    let mut h = harness();
    let out = h.shell.on_shell_key(A);
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::Start(StartView::All));
    assert!(has_text(&mut h, "desk.start.all"));
    assert!(h.popup_target(&Target::AppItem("org.mozilla.firefox".into())));
    // Back to the pinned apps in the same sheet, and Super+A again closes.
    h.click_popup(Target::StartHome);
    assert_eq!(h.shell.d.open, Open::Start(StartView::Home));
    h.click_popup(Target::StartAll);
    assert_eq!(h.shell.d.open, Open::Start(StartView::All));
    let out = h.shell.on_shell_key(A);
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::None);
    let out = h.shell.on_shell_key(TAB);
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::Overview);
}

#[test]
fn a_pinned_app_starts_and_goes_into_recent() {
    let mut h = harness();
    h.click_bar(Target::Start);
    h.click_popup(Target::StartPin("org.ultar.editor".into()));
    let effects = h.take();
    assert!(effects.contains(&Effect::Launch {
        app: "org.ultar.editor".into(),
        open: Opening::start()
    }));
    assert!(effects.contains(&Effect::History), "kept beside the shell");
    assert_eq!(h.shell.d.open, Open::None);
    // Opened again: "Recent" names it, a click starts it again.
    h.click_bar(Target::Start);
    assert!(h.popup_target(&Target::Recent(0)));
    h.click_popup(Target::Recent(0));
    assert_eq!(launched(&mut h), ["org.ultar.editor"]);
}

/// A start from the bar goes into "Recent" as well (G1 18.12., OFFEN-PLAN 11.24 (c)); raising
/// a running app's window is no start and adds nothing (counter-check).
#[test]
fn an_app_started_from_the_bar_goes_into_recent() {
    let mut h = harness();
    let tiles = h.shell.d.bar_apps();
    let index = tiles
        .iter()
        .position(|t| t.windows.is_empty())
        .expect("a pinned app without a window");
    let app = tiles[index].app.id.clone();
    if let Some(running) = tiles.iter().position(|t| t.windows.len() == 1) {
        h.click_bar(Target::App(running));
        assert!(!h.take().contains(&Effect::History), "raising is no start");
    }
    h.click_bar(Target::App(index));
    let effects = h.take();
    assert!(effects.contains(&Effect::Launch {
        app: app.clone(),
        open: Opening::start()
    }));
    assert!(effects.contains(&Effect::History), "kept beside the shell");
    assert_eq!(
        h.shell.d.overview.history.entries.first(),
        Some(&Record::App(app))
    );
}

/// Finding on the G1 (25.12.2026): "Recent" stayed empty although Settings, the editor and Files
/// had been opened – from another device's screen and by other apps, not from the shell. The first
/// window of an app puts it there, a second one or the return of a hidden one does not; what runs
/// when the shell starts is no news.
#[test]
fn an_app_opened_from_anywhere_goes_into_recent_with_its_first_window() {
    let mut h = harness();
    let running = h.shell.d.windows.clone();
    assert!(!running.is_empty());
    h.shell.d.windows.clear();
    let out = h.shell.on_windows(running.clone());
    h.apply(out);
    assert!(!h.take().contains(&Effect::History));
    assert!(h.shell.d.overview.history.entries.is_empty(), "they ran before");

    let another = |id: u32, app: &str| {
        let mut w = running[0].clone();
        (w.id, w.app_id) = (id, app.to_owned());
        w
    };
    let apps = |h: &Harness| -> Vec<Record> { h.shell.d.overview.history.entries.clone() };
    let named = |id: &str| Record::App(id.to_owned());
    let mut windows = running.clone();
    windows.push(another(91, "org.ultar.settings"));
    windows.push(another(90, "org.ultar.pdf"));
    let out = h.shell.on_windows(windows.clone());
    h.apply(out);
    assert!(h.take().contains(&Effect::History), "kept beside the shell");
    let both = [named("org.ultar.settings"), named("org.ultar.pdf")];
    assert_eq!(apps(&h), both, "the newest first");

    // a second window of the same app, and one that goes: nothing new
    windows.push(another(92, "org.ultar.pdf"));
    let out = h.shell.on_windows(windows.clone());
    h.apply(out);
    windows.pop();
    let out = h.shell.on_windows(windows);
    h.apply(out);
    assert!(!h.take().contains(&Effect::History));
    assert_eq!(apps(&h), both);

    // the history is off: nothing is written down
    h.shell.d.overview.sources.history = false;
    let mut windows = h.shell.d.windows.clone();
    windows.push(another(93, "org.ultar.editor"));
    let out = h.shell.on_windows(windows);
    h.apply(out);
    assert!(!h.take().contains(&Effect::History));
    assert_eq!(apps(&h), both);
}

#[test]
fn a_running_pinned_app_is_raised_not_started_twice() {
    let mut h = harness();
    h.click_bar(Target::Start);
    h.click_popup(Target::StartPin("org.ultar.files".into()));
    let effects = h.take();
    assert!(effects.contains(&Effect::Window(
        2,
        ultar_surface::proto::WindowAction::Activate
    )));
}

#[test]
fn pins_are_ordered_by_dragging_and_by_their_menu_and_released_and_kept() {
    let mut h = harness();
    h.click_bar(Target::Start);
    let first = h.shell.d.places.start[0].clone();
    let third = h.shell.d.places.start[2].clone();
    // Dragged onto the first cell it takes its place.
    h.drop_popup(
        Target::StartPin(third.clone()),
        Target::StartPin(first.clone()),
    );
    assert_eq!(h.shell.d.places.start[0], third);
    assert_eq!(h.shell.d.places.start[1], first);
    assert_eq!(h.take(), vec![Effect::StartPins]);
    // The keyboard's way: the menu moves it one place later.
    h.act(
        Target::StartPin(third.clone()),
        ActionKind::MenuChosen(item::LATER),
    );
    assert_eq!(h.shell.d.places.start[1], third);
    assert_eq!(h.take(), vec![Effect::StartPins]);
    // Released: gone from the grid, kept.
    h.act(
        Target::StartPin(third.clone()),
        ActionKind::MenuChosen(item::UNPIN),
    );
    assert!(!h.shell.d.places.start.contains(&third));
    assert!(!h.popup_target(&Target::StartPin(third.clone())));
    assert_eq!(h.take(), vec![Effect::StartPins]);
    // Pinned again from "All apps" (the app's menu).
    h.click_popup(Target::StartAll);
    h.act(
        Target::AppItem(third.clone()),
        ActionKind::MenuChosen(ultar_desktop::view::apps::item::START),
    );
    assert!(h.shell.d.places.start.contains(&third));
    assert_eq!(h.take(), vec![Effect::StartPins]);
}

#[test]
fn the_menu_of_the_first_pin_offers_no_move_towards_the_start() {
    let h = harness();
    let first = h.shell.d.places.start[0].clone();
    let menu = ultar_desktop::view::start_parts::pin_menu(&h.shell.d, &first);
    let ids: Vec<u32> = menu.items.iter().map(|i| i.id).collect();
    assert!(ids.contains(&item::LATER) && !ids.contains(&item::EARLIER));
}

#[test]
fn typing_searches_and_the_results_are_grouped_by_kind() {
    let mut h = harness();
    h.click_bar(Target::Start);
    h.type_popup("files");
    assert_eq!(h.shell.d.overview.query, "files");
    assert!(h.popup_target(&Target::Result(Hit::App("org.ultar.files".into()))));
    assert!(has_text(&mut h, "desk.ov.group.apps"));
    // A calculation is its own group.
    h.shell.d.overview.query = "2+3".into();
    h.apply(Outcome::surfaces());
    assert!(h.popup_target(&Target::Result(Hit::Calc("5".into()))));
    assert!(has_text(&mut h, "desk.ov.group.calc"));
    // Nothing found says so.
    h.shell.d.overview.query = "zzqqxx".into();
    h.apply(Outcome::surfaces());
    assert!(has_text(&mut h, "desk.ov.no_results"));
}

#[test]
fn a_settings_result_jumps_to_its_place_and_enter_runs_the_first_result() {
    let mut h = harness();
    h.click_bar(Target::Start);
    h.type_popup("display");
    h.click_popup(Target::Result(Hit::Setting("display")));
    assert_eq!(
        h.take().first(),
        Some(&Effect::Launch {
            app: "org.ultar.settings".into(),
            open: Opening::settings_page("displays")
        })
    );
    h.click_bar(Target::Start);
    // Enter: the first result – the terminal runs already, so its window comes forward.
    h.type_popup("terminal");
    h.key_popup(ultar_ui::event::Key::Enter);
    assert!(h.take().contains(&Effect::Window(
        1,
        ultar_surface::proto::WindowAction::Activate
    )));
}

#[test]
fn every_state_of_the_start_surface_says_what_it_is() {
    let mut h = harness();
    h.click_bar(Target::Start);
    // Nothing opened yet.
    assert!(has_text(&mut h, "desk.start.no_recent"));
    // History off: why "Recent" is empty.
    h.shell.d.overview.sources.history = false;
    h.apply(Outcome::surfaces());
    assert!(has_text(&mut h, "desk.start.recent_off"));
    // Nothing pinned.
    h.shell.d.places.start.clear();
    h.apply(Outcome::surfaces());
    assert!(has_text(&mut h, "desk.start.no_pins"));
    // Without the launcher: the warning, and the apps cannot be started.
    h.shell.d.places.start = vec!["org.ultar.editor".into()];
    h.shell.d.presence.launcher = false;
    h.apply(Outcome::surfaces());
    assert!(has_text(&mut h, "desk.start.no_launcher"));
    let p = h.popup.as_ref().unwrap();
    let cell = p
        .view
        .node(&Target::StartPin("org.ultar.editor".into()))
        .unwrap();
    assert!(p.view.ui.is_disabled(cell));
}

#[test]
fn recent_files_open_with_their_app_and_the_person_and_power_are_at_the_bottom() {
    let mut h = harness();
    h.shell.d.overview.history.record(Record::File(
        "files:///home/anas/Desktop/plan.txt".into(),
        "plan.txt".into(),
    ));
    h.click_bar(Target::Start);
    h.click_popup(Target::Recent(0));
    assert!(h.take().contains(&Effect::OpenFile {
        uri: "files:///home/anas/Desktop/plan.txt".into(),
        name: "plan.txt".into()
    }));
    h.click_bar(Target::Start);
    // The account service's name replaces the session's.
    h.shell.d.svc.more.account = Some("Anas K.".into());
    h.apply(Outcome::surfaces());
    assert!(says(&mut h, "Anas K."));
    h.click_popup(Target::StartUser);
    assert_eq!(
        h.take(),
        vec![Effect::Launch {
            app: "org.ultar.settings".into(),
            open: Opening::settings_page("accounts")
        }]
    );
    h.click_bar(Target::Start);
    h.click_popup(Target::Power);
    assert_eq!(h.shell.d.open, Open::PowerMenu);
}

#[test]
fn the_start_button_s_secondary_click_opens_the_quick_menu() {
    let mut h = harness();
    h.right_bar(Target::Start);
    assert_eq!(h.shell.d.open, Open::SystemMenu);
}
