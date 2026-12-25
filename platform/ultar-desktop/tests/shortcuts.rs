//! The shell's shortcuts as on Windows (DESKTOP-SPEC §5.4) and the quick menu of Super+X:
//! what each key does to the state and which effect it asks for; the menu opens at the
//! start button, lists only what works, is driven by the arrows, Enter and Esc, and closes
//! on a second Super+X. (That no key arrives while the session is locked is the
//! compositor's part: its `tests/shortcuts.rs`.)

mod common;

use common::*;
use ultar_desktop::model::apps::installed;
use ultar_desktop::model::services::Call;
use ultar_desktop::model::{Open, QuickPage, Shape, StartView};
use ultar_desktop::shell::{open_menu, Effect, MenuKind, Opening};
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_surface::proto::{ShellWindow, WindowAction, WindowState, ALL_WORKSPACES};
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Label;

const SUPER_X: u16 = 45;
const SUPER_D: u16 = 32;
const SUPER_M: u16 = 50;
const DISKS: &str = "org.ultar.disks";

fn harness(lang: Lang) -> Harness {
    Harness::new(lang, ThemeKind::Dark)
}

/// A shell key as the host hands it on: the state changes, the surfaces follow.
fn press(h: &mut Harness, code: u16, shift: bool) {
    let out = h.shell.on_shell_key_with(code, shift);
    h.shell.opened_at(Open::None, None);
    h.apply(out);
}

/// The quick menu's entries: (item id, text as shown).
fn entries(h: &Harness) -> Vec<(u32, String)> {
    let (kind, menu) = open_menu(&h.shell).expect("the quick menu is open");
    assert_eq!(kind, MenuKind::System);
    let text = |l: &Label| match l {
        Label::Key { key, .. } => h.shell.tr.t(key).into_owned(),
        // Data is stored direction-isolated.
        Label::Data(d) => d.trim_matches(['\u{2068}', '\u{2069}']).to_owned(),
    };
    menu.items.iter().map(|i| (i.id, text(&i.label))).collect()
}

fn names(h: &Harness) -> Vec<String> {
    entries(h).into_iter().map(|(_, name)| name).collect()
}

/// Chooses the entry called `name` and returns what the shell asks for.
fn choose(h: &mut Harness, name: &str) -> Vec<Effect> {
    press(h, SUPER_X, false);
    let all = entries(h);
    let found = all.iter().find(|(_, n)| n == name);
    let id = found.unwrap_or_else(|| panic!("no entry {name:?}")).0;
    h.take();
    let out = h.shell.on_menu(id);
    h.apply(out);
    h.take()
}

fn page(page: &str) -> Vec<Effect> {
    app("org.ultar.settings", Opening::settings_page(page))
}

fn app(app: &str, open: Opening) -> Vec<Effect> {
    vec![Effect::Launch {
        app: app.into(),
        open,
    }]
}

#[test]
fn super_x_opens_the_quick_menu_and_a_second_one_closes_it() {
    let mut h = harness(Lang::En);
    press(&mut h, SUPER_X, false);
    assert_eq!(h.shell.d.open, Open::SystemMenu);
    assert!(h.popup.is_some(), "the menu is shown");
    assert!(h.take().is_empty(), "opening asks for nothing");
    press(&mut h, SUPER_X, false);
    assert_eq!(h.shell.d.open, Open::None);
    assert!(h.popup.is_none());
    // It replaces another sheet, and Esc closes it.
    h.click_bar(Target::Status);
    press(&mut h, SUPER_X, false);
    assert_eq!(h.shell.d.open, Open::SystemMenu);
    h.key_popup(Key::Escape);
    assert_eq!(h.shell.d.open, Open::None);
    assert!(h.take().is_empty());
}

#[test]
fn the_menu_lists_only_what_works_in_windows_order() {
    let mut h = harness(Lang::En);
    press(&mut h, SUPER_X, false);
    // The board's system: no Drives app installed.
    let base = [
        "Installed apps",
        "Power options",
        "System",
        "Drivers and hardware",
        "Network connections",
        "Terminal",
        "Settings",
        "Files",
        "Search",
        "Show desktop",
        "Lock",
        "Shut down or sign out",
    ];
    assert_eq!(names(&h), base);
    let (_, menu) = open_menu(&h.shell).unwrap();
    let lines: Vec<&str> = (menu.items.iter().zip(base))
        .filter(|(i, _)| i.separated)
        .map(|(_, name)| name)
        .collect();
    assert_eq!(lines, ["Settings", "Show desktop"], "three groups");
    assert!(menu.items.iter().all(|i| !i.disabled), "no dead line");
    // Drives installed: it has its line, after the network.
    h.shell.d.catalog.push(installed(DISKS));
    h.apply(ultar_desktop::shell::Outcome::surfaces());
    assert_eq!(
        names(&h)[4..7],
        ["Network connections", "Drives", "Terminal"]
    );
    // The terminal removed: its line goes, the group's line stays where it was.
    h.shell.d.catalog.retain(|a| a.id != "org.ultar.terminal");
    assert!(!names(&h).contains(&"Terminal".to_owned()));
    // The launcher does not answer: nothing that starts an app is offered.
    h.shell.d.presence.launcher = false;
    let rest = ["Search", "Show desktop", "Lock", "Shut down or sign out"];
    assert_eq!(names(&h), rest);
    let (_, menu) = open_menu(&h.shell).unwrap();
    assert!(!menu.items[0].separated && menu.items[1].separated);
}

#[test]
fn every_entry_leads_to_its_place() {
    let mut h = harness(Lang::En);
    h.shell.d.catalog.push(installed(DISKS));
    assert_eq!(choose(&mut h, "Installed apps"), page("apps"));
    assert_eq!(choose(&mut h, "Power options"), page("power"));
    assert_eq!(choose(&mut h, "System"), page("about"));
    assert_eq!(choose(&mut h, "Drivers and hardware"), page("drivers"));
    assert_eq!(choose(&mut h, "Network connections"), page("network"));
    assert_eq!(choose(&mut h, "Drives"), app(DISKS, Opening::start()));
    let terminal = app("org.ultar.terminal", Opening::start());
    assert_eq!(choose(&mut h, "Terminal"), terminal);
    let settings = app("org.ultar.settings", Opening::start());
    assert_eq!(choose(&mut h, "Settings"), settings);
    let files = app("org.ultar.files", Opening::start());
    assert_eq!(choose(&mut h, "Files"), files);
    assert_eq!(h.shell.d.open, Open::None, "a chosen entry closes the menu");
    // Every page is an area of the real Settings app (a wrong word opens nothing).
    for area in ["apps", "power", "about", "drivers", "network"] {
        assert!(ultar_settings::areas::index_of(area).is_some(), "{area}");
    }
    // Search: the start surface with its field; show desktop: the windows go; lock.
    choose(&mut h, "Search");
    assert_eq!(h.shell.d.open, Open::Start(StartView::Home));
    let hidden = choose(&mut h, "Show desktop");
    assert_eq!(hidden, vec![minimise(1), minimise(2)]);
    assert_eq!(choose(&mut h, "Lock"), vec![Effect::Lock]);
    // Power: the menu the quick settings open, with its own entries and calls.
    assert!(choose(&mut h, "Shut down or sign out").is_empty());
    assert_eq!(h.shell.d.open, Open::PowerMenu);
    assert_eq!(open_menu(&h.shell).unwrap().0, MenuKind::Power);
    assert!(h.popup.is_some());
    // An id of a line that is not offered does nothing.
    h.shell.d.presence.launcher = false;
    press(&mut h, SUPER_X, false);
    h.shell.d.open = Open::SystemMenu;
    let out = h.shell.on_menu(500);
    assert!(out.effects.is_empty(), "{:?}", out.effects);
}

/// REAL-INPUT: the arrows walk the menu, Enter chooses, as the toolkit's menu does it.
#[test]
fn arrows_and_enter_drive_the_menu() {
    let mut h = harness(Lang::En);
    press(&mut h, SUPER_X, false);
    h.take();
    h.key_popup(Key::ArrowDown);
    h.key_popup(Key::ArrowDown);
    h.key_popup(Key::ArrowDown);
    h.key_popup(Key::ArrowUp);
    assert_eq!(h.shell.d.open, Open::SystemMenu, "the arrows keep it open");
    h.key_popup(Key::Enter);
    assert_eq!(h.take(), page("power"), "the second line");
    assert_eq!(h.shell.d.open, Open::None);
    assert!(h.popup.is_none());
    // End + Enter: the last line, the power menu; Esc closes that.
    press(&mut h, SUPER_X, false);
    h.key_popup(Key::End);
    h.key_popup(Key::Enter);
    assert_eq!(h.shell.d.open, Open::PowerMenu);
    h.key_popup(Key::Escape);
    assert_eq!(h.shell.d.open, Open::None);
}

/// The menu's card in screen points (horizontally) and the middle of the start button.
fn card_and_button(h: &Harness) -> (ultar_ui::geom::Rect, f32) {
    let p = h.popup.as_ref().expect("the menu is open");
    let r = p.view.ui.menu_rect(0).expect("the menu is open");
    let card = ultar_ui::geom::Rect::new(p.offset.0 as f32 + r.x, r.y, r.w, r.h);
    let node = h
        .bar
        .node(&Target::Start)
        .or_else(|| h.bar.node(&Target::Overview))
        .unwrap();
    let b = h.bar.ui.rect(node).unwrap();
    (card, b.x + b.w / 2.0)
}

#[test]
fn it_opens_at_the_start_button_in_both_directions_and_shapes() {
    for lang in [Lang::En, Lang::Ar, Lang::De] {
        for shape in [Shape::default(), Shape::TOP] {
            let d = board_desktop(lang, ThemeKind::Dark);
            let mut h = Harness::shaped(d, lang, ThemeKind::Dark, shape, SCREEN);
            // By the key, and by the secondary button on the start button.
            for by_key in [true, false] {
                if by_key {
                    press(&mut h, SUPER_X, false);
                } else {
                    // the bottom bar's start button, the top bar's overview button
                    let start = if shape.is_top() {
                        Target::Overview
                    } else {
                        Target::Start
                    };
                    h.right_bar(start);
                }
                assert_eq!(h.shell.d.open, Open::SystemMenu);
                let (card, button) = card_and_button(&h);
                let centred = (card.x + card.w / 2.0 - button).abs() <= 1.0;
                let at_edge =
                    (card.x - 8.0).abs() <= 1.0 || (SCREEN.w - card.right() - 8.0).abs() <= 1.0;
                assert!(
                    centred
                        || (at_edge && card.x <= button + 28.0 && button - 28.0 <= card.right()),
                    "{lang:?} {shape:?} key={by_key}: card {card:?}, button at {button}"
                );
                if shape.is_top() {
                    assert!(card.y < 100.0, "below the top bar: {card:?}");
                }
                h.key_popup(Key::Escape);
            }
            // Every text is in the language's catalog.
            press(&mut h, SUPER_X, false);
            for name in names(&h) {
                assert!(
                    !name.starts_with("desk.") && !name.starts_with("app."),
                    "{name}"
                );
            }
        }
    }
}

fn minimise(id: u32) -> Effect {
    Effect::Window(id, WindowAction::Minimize)
}

fn activate(id: u32) -> Effect {
    Effect::Window(id, WindowAction::Activate)
}

/// The board's two windows, one of another workspace (3) and one on all of them (4).
fn windows(h: &mut Harness) -> Vec<ShellWindow> {
    let mut far = window(3, "org.ultar.editor", "far", false);
    far.workspace = 1;
    let mut pinned = window(4, "org.ultar.files", "everywhere", false);
    pinned.workspace = ALL_WORKSPACES;
    let mut windows = h.shell.d.windows.clone();
    windows.extend([far, pinned]);
    report(h, &[], &windows);
    windows
}

/// The compositor reports `all`, those of `hidden` minimised.
fn report(h: &mut Harness, hidden: &[u32], all: &[ShellWindow]) {
    let mut list = all.to_vec();
    for w in &mut list {
        if hidden.contains(&w.id) {
            w.state = WindowState::Minimized;
            w.focused = false;
        }
    }
    let out = h.shell.on_windows(list);
    h.apply(out);
    h.take();
}

#[test]
fn super_d_shows_the_desktop_and_brings_the_windows_back() {
    let mut h = harness(Lang::En);
    let windows = windows(&mut h);
    press(&mut h, SUPER_D, false);
    assert_eq!(h.take(), vec![minimise(1), minimise(2), minimise(4)]);
    // Reported minimised: Super+D again brings exactly those back, bottom first (the one
    // in front ends in front).
    report(&mut h, &[1, 2, 4], &windows);
    press(&mut h, SUPER_D, false);
    assert_eq!(h.take(), vec![activate(1), activate(2), activate(4)]);
    // A window that was minimised before stays minimised after the round trip.
    report(&mut h, &[1], &windows);
    press(&mut h, SUPER_D, false);
    assert_eq!(h.take(), vec![minimise(2), minimise(4)]);
    report(&mut h, &[1, 2, 4], &windows);
    press(&mut h, SUPER_D, false);
    assert_eq!(h.take(), vec![activate(2), activate(4)]);
    // Nothing left to bring back: a further Super+D does nothing.
    press(&mut h, SUPER_D, false);
    assert!(h.take().is_empty());
    // Show desktop closes an open sheet.
    report(&mut h, &[], &windows);
    h.click_bar(Target::Status);
    press(&mut h, SUPER_D, false);
    assert_eq!(h.shell.d.open, Open::None);
}

#[test]
fn super_m_minimises_all_and_super_shift_m_brings_them_back() {
    let mut h = harness(Lang::En);
    let windows = windows(&mut h);
    press(&mut h, SUPER_M, false);
    assert_eq!(h.take(), vec![minimise(1), minimise(2), minimise(4)]);
    report(&mut h, &[1, 2, 4], &windows);
    press(&mut h, SUPER_M, false);
    assert!(h.take().is_empty(), "Super+M never restores");
    // Super+Shift+M is its counterpart: exactly those come back, once.
    press(&mut h, SUPER_M, true);
    assert_eq!(h.take(), vec![activate(1), activate(2), activate(4)]);
    press(&mut h, SUPER_M, true);
    assert!(h.take().is_empty(), "nothing left to bring back");
    // And Super+D undoes Super+M as well.
    report(&mut h, &[], &windows);
    press(&mut h, SUPER_M, false);
    report(&mut h, &[1, 2, 4], &windows);
    press(&mut h, SUPER_D, false);
    assert_eq!(h.take(), vec![activate(1), activate(2), activate(4)]);
}

#[test]
fn the_other_windows_keys() {
    let mut h = harness(Lang::En);
    // Super alone: the start surface (a second one closes); Super+Tab: the overview.
    press(&mut h, 125, false);
    assert_eq!(h.shell.d.open, Open::Start(StartView::Home));
    press(&mut h, 125, false);
    assert_eq!(h.shell.d.open, Open::None);
    press(&mut h, 15, false);
    assert_eq!(h.shell.d.open, Open::Overview);
    press(&mut h, 15, false);
    assert_eq!(h.shell.d.open, Open::None);
    // Super+S and Super+R: the search (the start surface with the caret in its field); it
    // stays.
    for code in [31, 19] {
        press(&mut h, code, false);
        assert_eq!(h.shell.d.open, Open::Start(StartView::Home));
        assert!(h.popup_target(&Target::SearchField));
        press(&mut h, code, false);
        assert_eq!(
            h.shell.d.open,
            Open::Start(StartView::Home),
            "the search never closes by its key"
        );
        h.key_popup(Key::Escape);
    }
    // Super+N: calendar and notifications; again closes.
    press(&mut h, 49, false);
    assert_eq!(h.shell.d.open, Open::Calendar);
    press(&mut h, 49, false);
    assert_eq!(h.shell.d.open, Open::None);
    h.take();
    // Print and Super+Shift+S: the screenshot service – only while the shell is on the bus.
    let shot = vec![Effect::Service(Call::Screenshot)];
    press(&mut h, 99, false);
    press(&mut h, 31, true);
    assert!(h.take().is_empty(), "no bus, no call");
    assert_eq!(h.shell.d.open, Open::None, "and no search instead");
    h.shell.d.presence.bus = true;
    press(&mut h, 99, false);
    assert_eq!(h.take(), shot);
    press(&mut h, 31, true);
    assert_eq!(h.take(), shot);
    // What was there stays: Super+I Settings, Super+E Files.
    press(&mut h, 23, false);
    assert_eq!(h.take(), app("org.ultar.settings", Opening::start()));
    press(&mut h, 18, false);
    assert_eq!(h.take(), app("org.ultar.files", Opening::start()));
<<<<<<< HEAD
    // Super+Space is the input language's (the compositor keeps it): nothing here.
    // An unknown key does nothing.
=======
    // Super+Space is the input language's (the compositor keeps it): nothing here; an unknown
    // key does nothing. Super+V opens the clipboard's history (`tests/clips.rs`).
>>>>>>> offen/w4-verbund
    for code in [57, 20] {
        press(&mut h, code, false);
        assert!(h.take().is_empty());
        assert_eq!(h.shell.d.open, Open::None);
    }
    // Super+V: what was copied before.
    press(&mut h, 47, false);
    assert_eq!(h.shell.d.open, Open::Clips);
}

#[test]
fn super_a_shows_every_app_and_the_quick_settings_stay_on_their_button() {
    let mut h = harness(Lang::En);
    h.shell.d.presence.bus = true;
    // Super+A: every app on the start surface (UI plan §3.4); again closes. The quick
    // settings stay on the status button and in the search ("quick settings").
    press(&mut h, 30, false);
    assert_eq!(h.shell.d.open, Open::Start(StartView::All));
    press(&mut h, 30, false);
    assert_eq!(h.shell.d.open, Open::None);
    h.click_bar(Target::Status);
    assert_eq!(h.shell.d.open, Open::Quick(QuickPage::Tiles));
    h.key_popup(Key::Escape);
    // (the start surface asked the account service for the person's name once)
    assert_eq!(h.take(), vec![Effect::Service(Call::Account)]);
}
