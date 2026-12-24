//! The other icons of the desktop background (CLICKS `desk.icon`): the home folder, the
//! drives and the desktop folder's items – their order, double click and menus (Files does
//! the changes) – an app dragged out of the app grid onto the desktop, and the pictures of
//! the background with all icons, its menus and the rename dialog in both themes and both
//! languages.

mod common;

use common::shots::*;
use common::*;
use ultar_bus::messages::mesh::{Capability, DeviceKind, MeshState, Peer};
use ultar_bus::messages::volumes::{DriveKind, Mounted};
use ultar_desktop::model::desk_files::DeskFile;
use ultar_desktop::model::places::DeskItem;
use ultar_desktop::model::services::Call;
use ultar_desktop::model::Open;
use ultar_desktop::shell::{
    icon_item, open_menu, shortcut_item, Effect, Opening, Outcome, HOME_URI,
};
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_ui::audit;
use ultar_ui::event::{Event, PointerButton};
use ultar_ui::geom::{Point, Rect, Size};
use ultar_ui::snapshot::Image;
use ultar_ui::tokens::ThemeKind;

const FILES: &str = "org.ultar.files";
const BROWSER: &str = "org.ultar.browser";
const TERMINAL: &str = "org.ultar.terminal";

fn h() -> Harness {
    Harness::new(Lang::En, ThemeKind::Dark)
}

/// The board's desktop with shortcuts of Files, the browser, the terminal and Firefox.
fn with_shortcuts(lang: Lang, theme: ThemeKind) -> Harness {
    let mut h = Harness::new(lang, theme);
    for app in [FILES, BROWSER, TERMINAL, "org.mozilla.firefox"] {
        h.shell.d.places.add(app);
    }
    h.shell.d.places.selected = None;
    h
}

/// An item of the open menu chosen.
fn choose(h: &mut Harness, id: u32) {
    let out = h.shell.on_menu(id);
    h.apply(out);
}

fn shortcuts(h: &Harness) -> Vec<String> {
    h.shell
        .d
        .places
        .shortcuts
        .iter()
        .map(|s| s.app.clone())
        .collect()
}

/// G1, 24.12.2026: „ersönlicher Ordne“ – a name wider than its cell lost both ends.
#[test]
fn the_names_of_the_icons_wrap_and_end_with_an_ellipsis_but_never_lose_their_beginning() {
    let names = [
        "Persönlicher Ordner",
        "USB-Speicher 15,9 MB",
        "Projekte und Unterlagen aus dem letzten Jahr.txt",
        "مجلد المستندات الشخصية والصور القديمة",
        "Donaudampfschifffahrtsgesellschaftskapitän",
        "a.txt",
    ];
    for lang in [Lang::En, Lang::Ar] {
        let mut h = with_shortcuts(lang, ThemeKind::Dark);
        let file = |name: &&str| DeskFile {
            name: (*name).into(),
            folder: false,
        };
        h.shell.d.places.files = names.iter().map(file).collect();
        let mut view = h.background();
        let (_, drawn) = audit::record(|| render(&mut view, SCREEN));
        let problems = audit::problems(&drawn);
        assert!(problems.is_empty(), "{lang:?}: {problems:?}");
        // without the direction marks around data and the ellipsis
        let plain = |text: &str| {
            let mark = |c: &char| "…\u{200E}\u{200F}\u{2066}\u{2067}\u{2068}\u{2069}".contains(*c);
            text.chars().filter(|c| !mark(c)).collect::<String>()
        };
        for name in names {
            let shown = |t: &&audit::DrawnText| {
                let text = plain(&t.text);
                !text.trim().is_empty() && name.starts_with(text.trim_end())
            };
            let text = drawn.texts.iter().find(shown);
            let text = text.unwrap_or_else(|| panic!("{lang:?}: {name} is not there"));
            assert!((1..=2).contains(&text.lines.len()), "{name}: {text:?}");
            let (from, to) = (text.area.x - 1.0, text.area.right() + 1.0);
            let inside = |l: &Rect| l.x >= from && l.right() <= to;
            assert!(text.lines.iter().all(inside), "{name}: {text:?}");
            // shorter than the name only with the ellipsis that says so
            let whole = plain(&text.text).trim_end() == name;
            assert_eq!(text.truncated, !whole, "{name}: {}", text.text);
            assert_eq!(text.text.contains('…'), !whole, "{name}: {}", text.text);
            let short = ["Persönlicher Ordner", "USB-Speicher 15,9 MB", "a.txt"];
            if lang == Lang::En && short.contains(&name) {
                assert!(whole, "{name}: {}", text.text);
            }
        }
    }
}

fn with_files() -> Harness {
    with_files_in(Lang::En, ThemeKind::Dark)
}

/// The board's desktop with a drive and two items in the desktop folder.
fn with_files_in(lang: Lang, theme: ThemeKind) -> Harness {
    let mut h = with_shortcuts(lang, theme);
    h.shell.d.svc.set_drives(vec![Mounted {
        id: "sdb1".into(),
        name: "USB".into(),
        uri: "file:///run/ultar/media/u/USB".into(),
        internal: false,
        kind: DriveKind::Usb,
        label: "USB".into(),
        ..Mounted::default()
    }]);
    h.shell.d.places.files = vec![
        DeskFile {
            name: "Projekte".into(),
            folder: true,
        },
        DeskFile {
            name: "Bericht 2026.pdf".into(),
            folder: false,
        },
    ];
    h.apply(Outcome::surfaces());
    h
}

fn files_open(uri: &str) -> Vec<Effect> {
    vec![Effect::Launch {
        app: FILES.into(),
        open: Opening::uri(uri),
    }]
}

#[test]
fn home_drives_shortcuts_and_the_desktop_folder_stand_in_this_order() {
    let h = with_files();
    let v = h.background();
    let order: Vec<DeskItem> = v
        .targets
        .iter()
        .filter_map(|(_, t)| match t {
            Target::Desk(item) => Some(*item),
            _ => None,
        })
        .collect();
    assert_eq!(
        order,
        vec![
            DeskItem::Home,
            DeskItem::Drive(0),
            DeskItem::Shortcut(0),
            DeskItem::Shortcut(1),
            DeskItem::Shortcut(2),
            DeskItem::Shortcut(3),
            DeskItem::File(0),
            DeskItem::File(1),
        ]
    );
    let y = |item| v.ui.rect(v.node(&Target::Desk(item)).unwrap()).unwrap().y;
    assert!(
        y(DeskItem::Home) < y(DeskItem::Drive(0)),
        "down the first column"
    );
}

#[test]
fn a_double_click_opens_home_drive_folder_and_file() {
    let mut h = with_files();
    let open = |h: &mut Harness, item| {
        let mut bg = h.background();
        h.click_background(&mut bg, Target::Desk(item), 2);
        h.take()
    };
    assert_eq!(open(&mut h, DeskItem::Home), files_open(HOME_URI));
    assert_eq!(
        open(&mut h, DeskItem::Drive(0)),
        files_open("file:///run/ultar/media/u/USB")
    );
    assert_eq!(
        open(&mut h, DeskItem::File(0)),
        files_open("files://desktop/Projekte")
    );
    assert_eq!(
        open(&mut h, DeskItem::File(1)),
        vec![
            Effect::OpenFile {
                uri: "files://desktop/Bericht%202026.pdf".into(),
                name: "Bericht 2026.pdf".into(),
            },
            // and it is remembered for the start surface's "Recent" (search.history on)
            Effect::History
        ],
        "a file opens with its default app"
    );
}

#[test]
fn the_menus_of_items_drives_and_home_hand_the_change_to_files() {
    let mut h = with_files();
    let menu = |h: &mut Harness, item, id| {
        h.right_background(Some(Target::Desk(item)), (200, 200));
        assert_eq!(h.shell.d.open, Open::ItemMenu(item, 200, 200));
        choose(h, id);
        h.take()
    };
    let file = DeskItem::File(1);
    for (id, action) in [
        (icon_item::RENAME, "rename"),
        (icon_item::TRASH, "trash"),
        (icon_item::PROPERTIES, "properties"),
        (icon_item::SEND, "send"),
    ] {
        let uri = format!("files://desktop/Bericht%202026.pdf?action={action}");
        assert_eq!(menu(&mut h, file, id), files_open(&uri));
    }
    assert_eq!(
        menu(&mut h, file, icon_item::SHOW),
        files_open("files://desktop/")
    );
    assert_eq!(
        menu(&mut h, DeskItem::Drive(0), icon_item::EJECT),
        vec![Effect::Service(Call::Eject("sdb1".into()))]
    );
    assert_eq!(
        menu(&mut h, DeskItem::Home, icon_item::PROPERTIES),
        files_open("files://home/?action=properties")
    );
    assert_eq!(
        menu(&mut h, DeskItem::Home, icon_item::OPEN),
        files_open(HOME_URI)
    );
}

/// OFFEN-PLAN 6.1d: "Send to…" stands in the menu of a desktop item while there is a drive or
/// a paired device that takes files – nowhere to send to: no entry.
#[test]
fn an_item_offers_send_to_while_there_is_somewhere_to_send() {
    let mut h = with_files();
    let offered = |h: &mut Harness| {
        let file = Target::Desk(DeskItem::File(1));
        h.right_background(Some(file), (200, 200));
        let (_, menu) = open_menu(&h.shell).expect("the item's menu");
        menu.items.iter().any(|i| i.id == icon_item::SEND)
    };
    assert!(offered(&mut h), "the USB drive");
    h.shell.d.svc.set_drives(Vec::new());
    assert!(!offered(&mut h), "no drive, no device");
    let phone = |capabilities, paired| MeshState {
        enabled: true,
        id: "me".into(),
        name: "pc".into(),
        peers: vec![Peer {
            id: "phone".into(),
            name: "KM One".into(),
            kind: DeviceKind::Phone,
            capabilities,
            paired,
            reachable: true,
            rights: Vec::new(),
        }],
    };
    for (state, wanted) in [
        (phone(vec![Capability::Files], true), true),
        (phone(vec![Capability::Files], false), false),
        (phone(Vec::new(), true), false),
    ] {
        h.shell.d.svc.mesh.state = Some(state);
        assert_eq!(offered(&mut h), wanted);
    }
}

/// Presses an app cell of the open grid and moves it to `to` (popup points), released
/// there when `release`.
fn drag_cell(h: &mut Harness, app: &str, to: Point, release: bool) {
    let p = h.popup.as_mut().expect("the grid is open");
    let node = p.view.node(&Target::AppItem(app.into())).unwrap();
    let r = p.view.ui.rect(node).unwrap();
    let from = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let button = PointerButton::Primary;
    let ui = &mut p.view.ui;
    let mut actions = ui.handle(Event::PointerMove { pos: from }).actions;
    actions.extend(ui.handle(Event::PointerDown { pos: from, button }).actions);
    for k in 1..=4 {
        let f = k as f32 / 4.0;
        let pos = Point::new(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f);
        actions.extend(ui.handle(Event::PointerMove { pos }).actions);
    }
    if release {
        actions.extend(ui.handle(Event::PointerUp { pos: to, button }).actions);
    }
    h.dispatch_popup(actions);
}

#[test]
fn an_app_dragged_out_of_the_grid_lands_on_the_desktop() {
    let mut h = h();
    h.open_grid();
    // While it is dragged the background shows, faint, where it would go.
    drag_cell(&mut h, TERMINAL, Point::new(-60.0, 300.0), false);
    assert_eq!(h.shell.d.places.dragging.as_deref(), Some(TERMINAL));
    let ghost = h.background();
    let icons = ghost
        .targets
        .iter()
        .filter(|(_, t)| matches!(t, Target::Desk(_)))
        .count();
    assert_eq!(icons, 1, "the ghost is not operable (home only)");
    assert!(h.popup.is_some(), "the grid stays open while dragging");
    let p = h.popup.as_mut().unwrap();
    let up = p.view.ui.handle(Event::PointerUp {
        pos: Point::new(-60.0, 300.0),
        button: PointerButton::Primary,
    });
    h.dispatch_popup(up.actions);
    assert_eq!(shortcuts(&h), vec![TERMINAL.to_owned()]);
    assert_eq!(h.shell.d.places.dragging, None);
    assert_eq!(h.shell.d.open, Open::None, "dropped: the grid closes");
    assert!(h.take().contains(&Effect::Shortcuts));
    // Dropped inside the grid's card: nothing changes.
    h.open_grid();
    let p = h.popup.as_ref().unwrap();
    let inside = {
        let node = p.view.node(&Target::SearchField).unwrap();
        let r = p.view.ui.rect(node).unwrap();
        Point::new(r.x + 10.0, r.y + 10.0)
    };
    drag_cell(&mut h, BROWSER, inside, true);
    assert_eq!(shortcuts(&h), vec![TERMINAL.to_owned()]);
    assert_eq!(h.shell.d.places.dragging, None);
    assert!(
        matches!(h.shell.d.open, Open::Apps(_)),
        "the grid stays open"
    );
}

/// The background, the bar and the popup composed like the compositor does.
fn screen(h: &mut Harness) -> Image {
    let mut img = blank_of(h.look.theme, SCREEN);
    let mut bg = h.background();
    over(&mut img, &mut bg, SCREEN, (0, 0));
    let bar_top = (SCREEN.h - 56.0) as i32;
    over(
        &mut img,
        &mut h.bar,
        Size::new(SCREEN.w, 56.0),
        (0, bar_top),
    );
    if let Some(p) = &mut h.popup {
        let size = p.size;
        let off = (p.offset.0, bar_top + p.offset.1);
        over(&mut img, &mut p.view, size, off);
    }
    img
}

#[test]
fn the_background_its_menus_and_the_rename_dialog_match_their_references() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        let mut h = with_files_in(lang, theme);
        h.shell.d.places.selected = Some(DeskItem::Shortcut(1));
        h.apply(Outcome::surfaces());
        let img = screen(&mut h);
        check("desk-shortcuts", lang, theme, &img, &mut problems);
        let at = if lang == Lang::Ar {
            (900, 260)
        } else {
            (540, 260)
        };
        h.right_background(None, at);
        let img = screen(&mut h);
        check("desk-menu", lang, theme, &img, &mut problems);
        h.shell.close();
        h.right_background(Some(Target::Desk(DeskItem::Shortcut(2))), (130, 300));
        let img = screen(&mut h);
        check("desk-shortcut-menu", lang, theme, &img, &mut problems);
        h.shell.close();
        h.right_background(Some(Target::Desk(DeskItem::File(1))), (130, 420));
        let img = screen(&mut h);
        check("desk-file-menu", lang, theme, &img, &mut problems);
        h.shell.close();
        h.right_background(Some(Target::Desk(DeskItem::Shortcut(2))), (130, 300));
        choose(&mut h, shortcut_item::RENAME);
        let img = screen(&mut h);
        check("desk-rename", lang, theme, &img, &mut problems);
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
