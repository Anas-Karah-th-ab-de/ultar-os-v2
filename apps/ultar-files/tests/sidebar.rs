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
use ultar_files::view::{SIDEBAR, SIDEBAR_MAX};
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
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
