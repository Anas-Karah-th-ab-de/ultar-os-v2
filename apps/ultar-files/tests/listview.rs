//! Regression (owner, VMware): "show as list" hung the Files window. Cause: in list view the
//! tree never showed the selection of the state (the table was built without its marked
//! rows, and the app read the selection only from grid tiles), so every turn of the
//! window's loop found a difference and built the whole tree again – which also dropped
//! the press of every click between its down and its up. The tests drive the window with
//! pointer and key events through the toolkit (REAL-INPUT: pointer down, an idle turn of
//! the loop, pointer up), with an empty folder and with 1 500 entries.
mod common;

use common::*;
use ultar_files::action::Target;
use ultar_files::fs::AreaId;
use ultar_files::model::ViewMode;
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::{Action, Event, Key, Modifiers, PointerButton};
use ultar_ui::tokens::InputMode;
use ultar_ui::Point;

const MANY: usize = 1500;

/// One idle turn of the binary's loop: no actions, no keys, the background work.
fn idle(app: &mut App) {
    app.actions(Vec::new(), false).unwrap();
    app.keys(Vec::new()).unwrap();
    app.poll().unwrap();
    app.ui.layout();
}

/// The centre of row `row` of the list (below the header), on the screen.
fn row_at(app: &App, row: usize) -> Point {
    let table = app.built().items.expect("the table");
    let r = app.ui.rect(table).unwrap();
    let h = InputMode::Pointer.min_target();
    Point::new(r.x + r.w / 4.0, r.y + h * (row as f32 + 1.5))
}

fn feed(app: &mut App, events: &[Event]) {
    let mut actions: Vec<Action> = Vec::new();
    for e in events {
        actions.extend(app.ui.handle(*e).actions);
    }
    actions.extend(app.ui.take_actions());
    app.actions(actions, false).unwrap();
    app.ui.layout();
}

fn to_list(app: &mut App) {
    let view = node(app, &Target::ViewMode);
    click(app, view);
    assert_eq!(app.state.look.view, ViewMode::List, "the view switch");
    idle(app);
}

fn many() -> Root {
    let r = Root::new();
    for i in 0..MANY {
        r.write(&format!("documents/file-{i:04}.txt"), b"x");
    }
    r
}

#[test]
fn list_view_does_not_rebuild_while_idle_and_keeps_clicks() {
    let r = many();
    let (mut app, _) = app(&r, Mode::Window, Lang::En, Some("files://documents/"));
    assert_eq!(app.state.items.len(), MANY);
    // a selection made in the grid goes along into the list
    let tile = node(&app, &Target::Item("file-0003.txt".into()));
    click(&mut app, tile);
    assert_eq!(app.state.selected, ["file-0003.txt"]);
    to_list(&mut app);
    let table = app.built().items.unwrap();
    assert_eq!(
        app.ui.selected_rows(table).unwrap(),
        [3],
        "the list shows it"
    );
    let builds = app.builds();
    for _ in 0..5 {
        idle(&mut app);
    }
    assert_eq!(app.builds(), builds, "an idle loop builds nothing");
    // REAL-INPUT: down, a turn of the loop, up – the click selects its row
    let pos = row_at(&app, 7);
    feed(&mut app, &[Event::PointerMove { pos }]);
    feed(
        &mut app,
        &[Event::PointerDown {
            pos,
            button: PointerButton::Primary,
        }],
    );
    idle(&mut app);
    feed(
        &mut app,
        &[Event::PointerUp {
            pos,
            button: PointerButton::Primary,
        }],
    );
    idle(&mut app);
    assert_eq!(app.state.selected, ["file-0007.txt"], "the click arrived");
    let table = app.built().items.unwrap();
    assert_eq!(app.ui.selected_rows(table).unwrap(), [7]);
    assert_eq!(app.builds(), builds, "a selection needs no new tree");
    // Ctrl+A: every row marked, shown, and still no endless rebuilding
    key(&mut app, Key::Char('a'), ctrl());
    assert_eq!(app.state.selected.len(), MANY);
    let table = app.built().items.unwrap();
    assert_eq!(app.ui.selected_rows(table).unwrap().len(), MANY);
    let builds = app.builds();
    for _ in 0..5 {
        idle(&mut app);
    }
    assert_eq!(app.builds(), builds, "idle after select all");
    // Escape clears it in the list too
    key(&mut app, Key::Escape, Modifiers::default());
    assert!(app.state.selected.is_empty());
    let table = app.built().items.unwrap();
    assert!(app.ui.selected_rows(table).unwrap().is_empty());
}

#[test]
fn a_long_list_scrolls_and_paints_only_its_window() {
    let r = many();
    let (mut app, _) = app(&r, Mode::Window, Lang::Ar, Some("files://documents/"));
    to_list(&mut app);
    let scroll = app.built().scroll.expect("the list scrolls");
    assert_eq!(app.ui.scroll_offset(scroll).unwrap(), 0.0);
    // the wheel moves it
    let pos = row_at(&app, 2);
    feed(&mut app, &[Event::Scroll { pos, lines: 30.0 }]);
    let moved = app.ui.scroll_offset(scroll).unwrap();
    assert!(moved > 0.0, "the wheel scrolls the list");
    // the last row is reachable with the keyboard
    let table = app.built().items.unwrap();
    app.ui.focus(table).unwrap();
    key(&mut app, Key::End, Modifiers::default());
    let scroll = app.built().scroll.unwrap();
    assert!(
        app.ui.scroll_offset(scroll).unwrap() > moved,
        "End scrolls to the last row"
    );
    // a frame of 1 500 rows paints in well under a second (only the shown rows)
    let start = std::time::Instant::now();
    for _ in 0..3 {
        app.ui.layout();
        ultar_ui::snapshot::render(&mut app.ui).unwrap();
    }
    assert!(
        start.elapsed() < std::time::Duration::from_secs(3),
        "three frames took {:?}",
        start.elapsed()
    );
    // a rebuild (sorting by size) keeps the place in the list
    let before = app.ui.scroll_offset(app.built().scroll.unwrap()).unwrap();
    key(&mut app, Key::Char('a'), ctrl());
    let after = app.ui.scroll_offset(app.built().scroll.unwrap()).unwrap();
    assert_eq!(before, after, "select all does not jump to the top");
}

#[test]
fn empty_folder_in_list_view() {
    let r = Root::new();
    let (mut app, _) = app(&r, Mode::Window, Lang::En, Some("files://documents/"));
    assert!(app.state.items.is_empty());
    to_list(&mut app);
    assert!(app.built().items.is_none(), "the empty state, no table");
    let builds = app.builds();
    for _ in 0..5 {
        idle(&mut app);
    }
    assert_eq!(app.builds(), builds);
    // back to the grid and to the list with the keyboard
    key(&mut app, Key::Char('1'), ctrl());
    assert_eq!(app.state.look.view, ViewMode::Grid);
    key(&mut app, Key::Char('2'), ctrl());
    assert_eq!(app.state.look.view, ViewMode::List);
    // a new file appears as a row
    r.write("documents/neu.txt", b"x");
    app.reload();
    app.rebuild().unwrap();
    idle(&mut app);
    assert_eq!(app.built().rows, ["neu.txt"]);
}

/// At 1024 × 768 a new Files window is about 614 points wide: the folder toolbar did not fit
/// beside the sidebar, the search field was cut off by the window's edge and the buttons after
/// it (new folder, view) lay outside the window. In a narrow window the whole toolbar stays
/// inside it, in every language, and the search field keeps a usable width.
#[test]
fn the_toolbar_stays_inside_a_narrow_window() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let r = Root::new();
        // the name of a folder may be longer than the window is wide
        let long = "Sicherung der Familienfotos von 2009 bis 2026 und älter ".repeat(2);
        r.write(&format!("documents/{long}/readme.txt"), b"x");
        let place = [
            loc(AreaId::Documents, &[]),
            loc(AreaId::Documents, &[&long]),
        ];
        let (mut app, _) = app(&r, Mode::Window, lang, None);
        let widths = [614.0_f32, 660.0, 832.0, 1152.0];
        for (width, folder) in widths
            .iter()
            .flat_map(|w| place.iter().map(move |f| (*w, f)))
        {
            app.state.folder = folder.clone();
            app.reload();
            app.ui.set_size(ultar_ui::Size::new(width, 443.0)).unwrap();
            app.rebuild().unwrap();
            app.ui.layout();
            for target in [Target::Search, Target::NewFolder, Target::ViewMode] {
                let rect = app.ui.rect(node(&app, &target)).unwrap();
                assert!(
                    rect.x >= 0.0 && rect.x + rect.w <= width,
                    "{lang:?} {width}: {target:?} at {}..{} leaves the window",
                    rect.x,
                    rect.x + rect.w
                );
            }
            let search = app.ui.rect(node(&app, &Target::Search)).unwrap();
            assert!(
                search.w >= 95.0,
                "{lang:?} {width}: search {} wide",
                search.w
            );
        }
    }
}

/// Ctrl+F (and Ctrl+L) put the focus into the search field, as in other file managers: the
/// typed text searches at once.
#[test]
fn ctrl_f_focuses_the_search_field() {
    let r = Root::new();
    r.write("documents/report.txt", b"x");
    let (mut app, _) = app(&r, Mode::Window, Lang::En, Some("files://documents/"));
    idle(&mut app);
    let search = app.built().search.expect("the search field");
    assert_ne!(app.ui.focused(), Some(search));
    key(&mut app, Key::Char('f'), ctrl());
    assert_eq!(app.ui.focused(), Some(search), "Ctrl+F");
    key(&mut app, Key::Escape, Modifiers::default());
    key(&mut app, Key::Char('l'), ctrl());
    assert_eq!(app.ui.focused(), Some(search), "Ctrl+L");
}

/// The column "Modified" writes its dates in the person's order (`region.format.date`, handed
/// over by the app launcher): the standard is day/month/year as before, a new order builds the
/// tree once, the same order again builds nothing.
#[test]
fn the_modified_column_follows_the_date_order() {
    use ultar_i18n::datefmt::{format_date_ordered, DateOrder};
    use ultar_ui::widgets::Label;
    let r = Root::new();
    r.write("documents/report.txt", b"x");
    let (mut app, _) = app(&r, Mode::Window, Lang::En, Some("files://documents/"));
    to_list(&mut app);
    let modified = app.state.items[0].entry.modified;
    let day = ultar_i18n::calendar::Date::from_unix_seconds(modified, 0).unwrap();
    let tr = ultar_files::i18n::translator(Lang::En);
    let shows = |app: &mut App, order: DateOrder| {
        let cell = Label::data(&format_date_ordered(day, order, &tr));
        let tree = app.ui.a11y_tree();
        tree.iter().any(|n| n.name.as_ref() == Some(&cell))
    };
    assert_eq!(app.state.outside.date_order, DateOrder::Dmy);
    assert!(shows(&mut app, DateOrder::Dmy), "day/month/year as before");
    assert!(!shows(&mut app, DateOrder::Ymd));
    let builds = app.builds();
    app.set_date_order(DateOrder::Ymd).unwrap();
    app.ui.layout();
    assert_eq!(app.builds(), builds + 1);
    assert!(shows(&mut app, DateOrder::Ymd), "year-month-day");
    assert!(!shows(&mut app, DateOrder::Dmy));
    app.set_date_order(DateOrder::Ymd).unwrap();
    assert_eq!(app.builds(), builds + 1, "the same order builds nothing");
}

/// The centre of the header of column `column` (LTR: name, size, modified, kind – equal widths).
fn header_at(app: &App, column: usize) -> Point {
    let table = app.built().items.expect("the table");
    let r = app.ui.rect(table).unwrap();
    let h = InputMode::Pointer.min_target();
    Point::new(r.x + r.w / 4.0 * (column as f32 + 0.5), r.y + h * 0.5)
}

fn press_at(app: &mut App, pos: Point) {
    let down = Event::PointerDown {
        pos,
        button: PointerButton::Primary,
    };
    let up = Event::PointerUp {
        pos,
        button: PointerButton::Primary,
    };
    feed(app, &[Event::PointerMove { pos }, down, up]);
    idle(app);
}

/// A click on a column header sorts the rows by that column (again: the other way round), and a
/// row opened afterwards is the file the row shows. Before, the header only turned its arrow:
/// the table's `Sorted` came from the node of the items, which the app never read as a sort.
#[test]
fn a_click_on_a_column_header_sorts_the_list() {
    let r = Root::new();
    r.write("documents/a-gross.txt", &[b'x'; 300]);
    r.write("documents/b-klein.txt", &[b'x'; 10]);
    r.write("documents/c-mittel.txt", &[b'x'; 100]);
    let (mut app, fake) = app(&r, Mode::Window, Lang::En, Some("files://documents/"));
    to_list(&mut app);
    assert_eq!(
        app.built().rows,
        ["a-gross.txt", "b-klein.txt", "c-mittel.txt"],
        "by name first"
    );
    let by_size = header_at(&app, 1);
    press_at(&mut app, by_size);
    assert_eq!(
        app.state.look.sort,
        (ultar_files::model::SortKey::Size, true)
    );
    assert_eq!(
        app.built().rows,
        ["b-klein.txt", "c-mittel.txt", "a-gross.txt"],
        "smallest first"
    );
    let by_size = header_at(&app, 1);
    press_at(&mut app, by_size);
    assert_eq!(
        app.built().rows,
        ["a-gross.txt", "c-mittel.txt", "b-klein.txt"],
        "the second click: largest first"
    );
    // the first row is the largest file, and Enter on it opens that file
    let table = app.built().items.unwrap();
    act(
        &mut app,
        table,
        ultar_ui::event::ActionKind::RowActivated(0),
    );
    assert_eq!(
        fake.borrow().opened.last().map(|(_, uri)| uri.as_str()),
        Some("files://documents/a-gross.txt")
    );
    // back to the names, descending
    let by_name = header_at(&app, 0);
    press_at(&mut app, by_name);
    press_at(&mut app, by_name);
    assert_eq!(
        app.built().rows,
        ["c-mittel.txt", "b-klein.txt", "a-gross.txt"]
    );
}
