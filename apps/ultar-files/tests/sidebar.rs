//! The sidebar of a window: as wide as its longest name needs, a name that is cut all the same
//! is said by the row's tooltip, and more places than the window is high scroll.
mod common;

use common::*;
use ultar_bus::messages::volumes::DriveKind;
use ultar_files::action::Target;
use ultar_files::fs::AreaId;
use ultar_files::model::Drive;
use ultar_files::overview::Page;
use ultar_files::service::places::{Area, AreaKind};
use ultar_files::service::Mounted;
use ultar_files::view::{SIDEBAR, SIDEBAR_MAX};
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::{Event, PointerButton};
use ultar_ui::Size;

fn start(r: &Root, places: &Places, lang: Lang, size: Size, drives: &[(&str, bool)]) -> App {
    let (mut app, _) = app_with(r, Mode::Window, lang, Some("files://documents/"), places);
    app.ui.set_size(size).unwrap();
    let drive = |(i, (name, internal)): (usize, &(&str, bool))| Drive {
        id: format!("d{i}"),
        name: (*name).into(),
        area: AreaId::Drive(format!("d{i}")),
        internal: *internal,
        kind: match internal {
            true => DriveKind::Disk,
            false => DriveKind::Usb,
        },
        ..Drive::default()
    };
    app.state.drives = drives.iter().enumerate().map(drive).collect();
    app.rebuild().unwrap();
    app.ui.layout();
    app
}

/// The sidebar's width, and the room of the row `target` for its name.
fn width(app: &App, target: &Target) -> (f32, f32) {
    let row = app.ui.rect(node(app, target)).unwrap();
    let side = app.ui.rect(app.built().side.unwrap()).unwrap();
    (side.w, row.w)
}

#[test]
fn names_of_the_places_and_drives_stand_in_full() {
    let r = Root::new();
    let places = Places::default();
    let drives = [("Festplatte 2,0 GB", true), ("USB-Speicher 32,0 GB", false)];
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        for size in [Size::new(832.0, 456.0), Size::new(1280.0, 800.0)] {
            let mut app = start(&r, &places, lang, size, &drives);
            let (side, row) = width(&app, &Target::Place(0));
            assert!(
                (SIDEBAR - 1.5..=SIDEBAR_MAX).contains(&side),
                "{lang:?}: {side}"
            );
            let list = app.ui.parent(node(&app, &Target::Place(0))).unwrap();
            for (item, needs) in app.ui.item_widths(list).unwrap() {
                let name = app.ui.a11y_node(item).unwrap().name;
                assert!(needs <= row + 0.5, "{lang:?} {name:?}: {needs} of {row}");
                assert!(
                    app.ui.tooltip(item).is_none(),
                    "said in full, nothing to add"
                );
            }
        }
    }
}

#[test]
fn short_names_keep_the_width_of_the_boards_and_a_very_long_one_has_a_tooltip() {
    let r = Root::new();
    let places = Places::default();
    let size = Size::new(1280.0, 800.0);
    let app = start(&r, &places, Lang::Ar, size, &[]);
    assert!((width(&app, &Target::Place(0)).0 - SIDEBAR).abs() < 1.5);
    let long = "Sicherung der Familienfotos von 2009 bis 2026";
    let app = start(
        &r,
        &places,
        Lang::De,
        size,
        &[(long, false), ("KURZ", false)],
    );
    assert!((width(&app, &Target::Drive(0)).0 - SIDEBAR_MAX).abs() < 1.5);
    let said = app.ui.tooltip(node(&app, &Target::Drive(0))).unwrap();
    assert!(said.resolve(app.ui.translator()).contains(long));
    assert!(app.ui.tooltip(node(&app, &Target::Drive(1))).is_none());
    // in a narrow window the items keep their room
    let app = start(
        &r,
        &places,
        Lang::De,
        Size::new(660.0, 456.0),
        &[(long, false)],
    );
    assert!(width(&app, &Target::Drive(0)).0 <= 660.0 * 0.35);
}

#[test]
fn more_places_than_the_window_is_high_scroll() {
    let r = Root::new();
    let places = Places::default();
    let area = |i: u32| Area {
        app: format!("store.app{i}"),
        kind: AreaKind::App,
    };
    places.borrow_mut().areas = (0..30).map(area).collect();
    let mut app = start(&r, &places, Lang::De, Size::new(900.0, 500.0), &[]);
    let last = node(&app, &Target::SharedPage);
    assert!(app.ui.rect(last).unwrap().y > 500.0);
    app.ui.scroll_into_view(last).unwrap();
    app.ui.layout();
    let last = node(&app, &Target::SharedPage);
    click(&mut app, last);
    assert_eq!(app.state.sides.over.page, Page::Shared);
    // the new tree keeps the place in the list
    let row = app.ui.rect(node(&app, &Target::SharedPage)).unwrap();
    assert!(row.y > 0.0 && row.y + row.h <= 500.0, "{row:?}");
}

/// A stick is pulled out between the press on "Eject" of another one and the release: the click
/// means the drive it was pressed for, and then the list is the new one.
#[test]
fn a_held_eject_means_the_drive_it_stands_beside() {
    let r = Root::new();
    r.write("removable/B/x.txt", b"x");
    let (mut app, fake) = app(&r, Mode::Window, Lang::En, Some("files://documents/"));
    let other = Mounted {
        id: "sdc1".into(),
        uri: "file:///run/ultar/media/u/B".into(),
        ..usb()
    };
    let tell = |app: &mut App, drives| {
        fake.borrow_mut().drive_states.push_back(drives);
        app.poll().unwrap();
        app.ui.layout();
    };
    tell(&mut app, vec![usb(), other.clone()]);
    assert_eq!(app.state.drives.len(), 2);
    let eject = app.ui.rect(node(&app, &Target::Eject(1))).unwrap();
    let (pos, button) = (eject.center(), PointerButton::Primary);
    app.ui.handle(Event::PointerMove { pos });
    app.ui.handle(Event::PointerDown { pos, button });
    tell(&mut app, vec![other]);
    let actions = app.ui.handle(Event::PointerUp { pos, button }).actions;
    app.actions(actions, false).unwrap();
    assert_eq!(fake.borrow().ejected, ["sdc1"]);
    app.poll().unwrap();
    assert_eq!(app.state.drives.len(), 1);
}

/// A double click on "Eject": the row leaves the list and the next one moves up under the
/// pointer. The second click does not eject that drive too; a later one does.
#[test]
fn a_second_click_on_eject_spares_the_drive_that_moved_up() {
    let r = Root::new();
    r.write("removable/B/x.txt", b"x");
    let (mut app, fake) = app(&r, Mode::Window, Lang::En, Some("files://documents/"));
    let other = Mounted {
        id: "sdc1".into(),
        uri: "file:///run/ultar/media/u/B".into(),
        ..usb()
    };
    let first = usb().id;
    fake.borrow_mut().drive_states.push_back(vec![usb(), other]);
    app.poll().unwrap();
    app.ui.layout();
    let click_at = |app: &mut App, pos| {
        let button = PointerButton::Primary;
        app.ui.handle(Event::PointerDown { pos, button });
        let actions = app.ui.handle(Event::PointerUp { pos, button }).actions;
        app.actions(actions, false).unwrap();
        app.ui.layout();
    };
    let settle = |app: &mut App, s| {
        let rows = &mut app.state.sides.over.rows;
        rows.set_settle(std::time::Duration::from_secs(s));
    };
    settle(&mut app, 3600);
    let eject = app.ui.rect(node(&app, &Target::Eject(0))).unwrap();
    click_at(&mut app, eject.center());
    assert_eq!(app.state.drives.len(), 1);
    let moved = app.ui.rect(node(&app, &Target::Eject(0))).unwrap();
    assert_eq!(moved.y, eject.y, "the next one stands there");
    click_at(&mut app, eject.center());
    assert_eq!(fake.borrow().ejected, std::slice::from_ref(&first));
    settle(&mut app, 0);
    click_at(&mut app, eject.center());
    assert_eq!(fake.borrow().ejected, [first, "sdc1".into()]);
}
