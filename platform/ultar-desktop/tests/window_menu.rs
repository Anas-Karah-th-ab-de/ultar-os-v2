//! The window menu (Alt+Space, board *WindowMenu*, DESKTOP-SPEC §5.2, OFFEN-PLAN 11.14): what it
//! offers for a window, what its items do, and where it stands with two displays.

mod common;

use common::shots::*;
use common::*;
use ultar_desktop::model::Open;
use ultar_desktop::shell::{open_menu, Effect};
use ultar_i18n::Lang;
use ultar_surface::proto::{OutputId, WindowAction, WindowState, ALL_WORKSPACES};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::{Menu, MenuItem};

/// Two windows, two workspaces.
fn world(lang: Lang, theme: ThemeKind) -> Harness {
    let mut h = Harness::new(lang, theme);
    h.shell.d.windows = vec![
        window(3, "org.ultar.files", "Documents", false),
        window(4, "org.ultar.editor", "note.txt", true),
    ];
    h.shell.d.overview.workspaces = Some((0, 2));
    h
}

fn opened(h: &mut Harness, window: u32) -> Menu {
    let out = h.shell.on_window_menu(window, (200, 120));
    h.apply(out);
    open_menu(&h.shell).expect("a menu").1
}

fn labels(h: &Harness, menu: &Menu) -> Vec<String> {
    let text = |item: &MenuItem| {
        let text = item.label.resolve(&h.shell.tr).into_owned();
        text.replace(['\u{2068}', '\u{2069}'], "")
    };
    menu.items.iter().map(text).collect()
}

/// Chooses the item with this text, also one of a submenu; what the shell does then.
fn choose(h: &mut Harness, window: u32, text: &str) -> Vec<Effect> {
    let menu = opened(h, window);
    let subs = menu.items.iter().filter_map(|item| item.submenu.as_ref());
    let menus: Vec<&Menu> = [&menu].into_iter().chain(subs).collect();
    let id = menus.iter().find_map(|m| {
        let at = labels(h, m).iter().position(|l| l == text)?;
        let item = &m.items[at];
        assert!(!item.disabled, "{text} is not to be chosen");
        Some(item.id)
    });
    h.take();
    let out = h
        .shell
        .on_menu(id.unwrap_or_else(|| panic!("no item {text}")));
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::None);
    h.take()
}

#[test]
fn the_items_act_on_the_window_it_was_opened_for() {
    let mut h = world(Lang::De, ThemeKind::Dark);
    let act = |action| [Effect::Window(3, action)];
    for (text, action) in [
        ("Verschieben", WindowAction::Move),
        ("Größe ändern", WindowAction::Resize),
        ("Minimieren", WindowAction::Minimize),
        ("Maximieren", WindowAction::ToggleMaximize),
        ("Immer im Vordergrund", WindowAction::ToggleOnTop),
        ("Schließen", WindowAction::Close),
    ] {
        assert_eq!(choose(&mut h, 3, text), act(action), "{text}");
    }
    let to = |index| [Effect::ToWorkspace(3, index)];
    assert_eq!(choose(&mut h, 3, "Arbeitsfläche 2"), to(1));
    assert_eq!(choose(&mut h, 3, "Neue Arbeitsfläche"), to(2));
    let everywhere = "Auf allen Arbeitsflächen";
    assert_eq!(choose(&mut h, 3, everywhere), to(ALL_WORKSPACES));
    h.shell.d.windows[0].workspace = ALL_WORKSPACES;
    assert_eq!(
        choose(&mut h, 3, everywhere),
        to(0),
        "back to the shown one"
    );
    // a window that went meanwhile has no menu
    let out = h.shell.on_window_menu(99, (0, 0));
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::None);
}

#[test]
fn it_says_how_the_window_is_and_what_cannot_be_done() {
    let mut h = world(Lang::De, ThemeKind::Dark);
    h.shell.d.outputs.truncate(1);
    h.shell.d.windows[0].state = WindowState::Maximized;
    h.shell.d.windows[0].on_top = true;
    let menu = opened(&mut h, 3);
    let texts = labels(&h, &menu);
    let item = |text: &str| &menu.items[texts.iter().position(|t| t == text).unwrap()];
    assert!(item("Verschieben").disabled && item("Größe ändern").disabled);
    assert!(texts.contains(&"Wiederherstellen".to_owned()));
    assert_eq!(item("Immer im Vordergrund").checked, Some(true));
    // one display: nowhere to go; its own workspace is listed and not to be chosen
    assert!(!texts.contains(&"Auf anderen Bildschirm verschieben".to_owned()));
    let sub = item("Auf Arbeitsfläche verschieben")
        .submenu
        .as_ref()
        .unwrap();
    let texts = labels(&h, sub);
    assert_eq!(
        texts,
        [
            "Arbeitsfläche 1 (aktuell)",
            "Arbeitsfläche 2",
            "Neue Arbeitsfläche"
        ]
    );
    assert!(sub.items[0].disabled && !sub.items[1].disabled);
    // a fixed number of workspaces: no new one
    h.shell.d.prefs.workspaces_fixed = true;
    let menu = opened(&mut h, 3);
    let sub = menu.items.iter().find_map(|i| i.submenu.as_ref()).unwrap();
    assert_eq!(sub.items.len(), 2);
}

#[test]
fn with_two_displays_it_stands_beside_the_window_and_moves_it_over() {
    let mut h = world(Lang::En, ThemeKind::Dark);
    let (mut one, mut two) = (output(1, "eDP-1", true), output(2, "HDMI-A-1", false));
    (one.x, one.y, one.width, one.height) = (0, 0, 1440, 900);
    (two.x, two.y, two.width, two.height) = (1440, 0, 1920, 1080);
    h.shell.d.outputs = vec![one, two];
    h.shell.d.windows[0].output = OutputId(2);
    let moved = choose(&mut h, 3, "Display 1 (main)");
    assert_eq!(moved, [Effect::ToDisplay(3, OutputId(1))]);
    // on the second display: right of the first one, as far below its top as the pointer
    let out = h.shell.on_window_menu(3, (1440 + 300, 200));
    h.apply(out);
    let on_second = h.popup.as_ref().unwrap().offset;
    h.shell.d.open = Open::None;
    let out = h.shell.on_window_menu(3, (300, 200));
    h.apply(out);
    let on_first = h.popup.as_ref().unwrap().offset;
    assert_eq!(on_second, (on_first.0 + 1440, on_first.1));
}

#[test]
fn it_looks_as_on_the_board() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        let mut h = world(lang, theme);
        opened(&mut h, 3);
        let popup = h.popup.as_mut().unwrap();
        let mut picture = blank_of(theme, popup.size);
        over(&mut picture, &mut popup.view, popup.size, (0, 0));
        check("window-menu", lang, theme, &picture, &mut problems);
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
