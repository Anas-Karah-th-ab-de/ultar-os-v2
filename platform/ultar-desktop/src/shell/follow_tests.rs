use super::*;
use crate::model::desk_files::DeskFile;
use crate::model::services::Call;
use crate::model::time::Clock;
use crate::model::Desktop;
use crate::shell::desk_items::item;
use crate::shell::Effect;
use std::sync::Arc;
use ultar_bus::messages::volumes::{DriveKind, Mounted};
use ultar_i18n::Lang;
use ultar_surface::proto::{OutputId, ShellWindow, WindowAction, WindowState};

struct FixedClock;
impl Clock for FixedClock {
    fn now_ms(&self) -> u64 {
        1_000
    }
    fn offset_s(&self) -> i32 {
        0
    }
}

fn shell() -> Shell {
    Shell::new(Desktop::new(Lang::En), Arc::new(FixedClock), "amal")
}

fn window(id: u32, app: &str) -> ShellWindow {
    ShellWindow {
        id,
        app_id: app.into(),
        title: app.into(),
        state: WindowState::Normal,
        focused: false,
        unresponsive: false,
        output: OutputId(0),
        workspace: 0,
        waiting: false,
        on_top: false,
        closing: false,
    }
}

fn sticks(ids: &[&str]) -> Vec<Mounted> {
    let stick = |id: &&str| Mounted {
        id: (*id).into(),
        name: (*id).into(),
        uri: format!("file:///media/{id}"),
        kind: DriveKind::Usb,
        plugged: true,
        ..Mounted::default()
    };
    ids.iter().map(stick).collect()
}

fn files(names: &[&str]) -> Vec<DeskFile> {
    let file = |name: &&str| DeskFile {
        name: (*name).into(),
        folder: false,
    };
    names.iter().map(file).collect()
}

/// The menu of an app is open, and the app before it in the bar ends: "Quit" quits the one the
/// menu was opened for, and the menu stays where it opened.
#[test]
fn quit_means_the_app_the_menu_was_opened_for() {
    let mut s = shell();
    s.on_windows(vec![
        window(1, "org.a"),
        window(2, "org.b"),
        window(3, "org.c"),
    ]);
    let tiles = s.d.bar_apps();
    let b = tiles.iter().position(|t| t.app.id == "org.b").unwrap();
    s.d.open = Open::TileMenu(b);
    s.anchor = Some((s.d.open, 300.0));
    s.on_windows(vec![window(2, "org.b"), window(3, "org.c")]);
    assert_eq!(s.d.open, Open::TileMenu(b - 1));
    assert_eq!(s.anchor, Some((s.d.open, 300.0)));
    let (_, menu) = crate::shell::menus::open_menu(&s).unwrap();
    let quit = menu.items.last().unwrap().id;
    let closed = s.on_menu(quit).effects;
    assert_eq!(closed, [Effect::Window(2, WindowAction::Close)]);
    // it ends itself: its menu goes, and is not the menu of the next app
    s.d.open = Open::TileMenu(b - 1);
    s.on_windows(vec![window(3, "org.c")]);
    assert_eq!(s.d.open, Open::None);
}

#[test]
fn eject_and_the_trash_mean_the_icon_the_menu_was_opened_for() {
    let mut s = shell();
    let set = |s: &mut Shell, ids: &[&str]| s.d.svc.set_drives(sticks(ids));
    set(&mut s, &["a", "b"]);
    for open in [
        Open::DriveMenu(1),
        Open::ItemMenu(DeskItem::Drive(1), 10, 10),
    ] {
        set(&mut s, &["a", "b"]);
        s.d.open = open;
        s.following(|s| set(s, &["b"]));
        let (_, menu) = crate::shell::menus::open_menu(&s).unwrap();
        let eject = menu.items.last().unwrap().id;
        let told = Effect::Service(Call::Eject("b".into()));
        assert_eq!(s.on_menu(eject).effects, [told], "{open:?}");
        set(&mut s, &["a", "b"]);
        s.d.open = open;
        s.following(|s| set(s, &["a"]));
        assert_eq!(s.d.open, Open::None, "pulled out: {open:?}");
    }
    s.d.places.files = files(&["b.txt"]);
    s.d.places.selected = Some(DeskItem::File(0));
    s.d.open = Open::ItemMenu(DeskItem::File(0), 10, 10);
    s.following(|s| s.d.places.files = files(&["a.txt", "b.txt"]));
    assert_eq!(s.d.places.selected, Some(DeskItem::File(1)));
    let trash = s.on_menu(item::TRASH).effects;
    let named = format!("{trash:?}");
    assert!(
        named.contains("b.txt") && !named.contains("a.txt"),
        "{named}"
    );
    s.following(|s| s.d.places.files = files(&["a.txt"]));
    assert_eq!(s.d.places.selected, None);
}
