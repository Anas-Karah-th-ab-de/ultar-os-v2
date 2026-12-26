//! Marking rows of a table by checkbox and dragging what is marked (OFFEN-PLAN 9.4): what a click
//! on a box does, what the header's box says, what goes along with a dragged row or tile, and when
//! a drag has left the window. And what the menu of a row or tile is about, and how a tile shows a
//! long name.

mod common;

use common::{press, release};
use ultar_ui::audit;
use ultar_ui::event::{ActionKind, Event, Key, Modifiers, PointerButton, Response};
use ultar_ui::layout::Flex;
use ultar_ui::snapshot::render;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{NodeId, Role, Ui};
use ultar_ui::widgets::{Label, List, ListItem, Menu, MenuItem, Table};
use ultar_ui::{Lang, Point, Size};

const SURFACE: Size = Size::new(640.0, 480.0);

fn of(response: &Response) -> Vec<ActionKind> {
    response.actions.iter().map(|a| a.kind).collect()
}

fn move_to(ui: &mut Ui, pos: Point) -> Response {
    ui.handle(Event::PointerMove { pos })
}

/// The middle of the part of `table` with this role and name.
fn place(ui: &mut Ui, table: NodeId, role: Role, name: &Label) -> Point {
    let parts = ui.a11y_tree();
    let mut parts = parts.iter().filter(|n| n.id == table && n.role == role);
    let found = parts.find(|n| n.name.as_ref() == Some(name));
    let found = found.unwrap_or_else(|| panic!("no {role:?} {name:?}"));
    found.rect.center()
}

fn tap(ui: &mut Ui, pos: Point) -> Vec<ActionKind> {
    move_to(ui, pos);
    press(ui, pos);
    of(&release(ui, pos))
}

/// Clicks the checkbox of row `name`; the empty name: the one in the header.
fn check(ui: &mut Ui, table: NodeId, name: &str) -> Vec<ActionKind> {
    let label = match name {
        "" => Label::key("ui.edit.all"),
        name => Label::data(name),
    };
    let pos = place(ui, table, Role::Checkbox, &label);
    tap(ui, pos)
}

/// A table of the files `a` … `e` with a checkbox in each row.
fn files(lang: Lang) -> (Ui, NodeId) {
    let mut ui = common::ui(lang, ThemeKind::Dark, SURFACE);
    let rows = ["a", "b", "c", "d", "e"].map(|n| vec![Label::data(n), Label::data("1 KB")]);
    let columns = vec![Label::data("Name"), Label::data("Size")];
    let table = Table::new(Label::key("demo.files"), columns).checks();
    let root = ui.root();
    let table = ui.add(root, table.rows(rows.to_vec())).unwrap();
    ui.layout();
    (ui, table)
}

/// What the header's checkbox says: checked, and mixed.
fn header(ui: &mut Ui) -> (Option<bool>, bool) {
    let parts = ui.a11y_tree();
    let mut boxes = parts.into_iter().filter(|n| n.role == Role::Checkbox);
    let state = boxes.next().unwrap().state;
    (state.checked, state.mixed)
}

#[test]
fn checkboxes_mark_rows_without_a_keyboard() {
    for lang in [Lang::En, Lang::Ar] {
        let (mut ui, table) = files(lang);
        assert_eq!(header(&mut ui), (Some(false), false));
        for name in ["b", "d"] {
            let actions = check(&mut ui, table, name);
            assert_eq!(actions, [ActionKind::SelectionChanged]);
        }
        assert_eq!(ui.selected_rows(table).unwrap(), [1, 3]);
        assert_eq!(header(&mut ui), (Some(false), true));
        // two quick clicks check it and take it back; they do not open the row
        let mut twice = check(&mut ui, table, "e");
        twice.extend(check(&mut ui, table, "e"));
        assert_eq!(twice, [ActionKind::SelectionChanged; 2]);
        assert_eq!(ui.selected_rows(table).unwrap(), [1, 3]);
        // the one in the header: all, then none
        check(&mut ui, table, "");
        assert_eq!(ui.selected_rows(table).unwrap(), [0, 1, 2, 3, 4]);
        assert_eq!(header(&mut ui), (Some(true), false));
        check(&mut ui, table, "");
        assert!(ui.selected_rows(table).unwrap().is_empty());
        // two quick clicks on a header sort both ways and open nothing
        let name = place(&mut ui, table, Role::ColumnHeader, &Label::data("Name"));
        let mut twice = tap(&mut ui, name);
        twice.extend(tap(&mut ui, name));
        assert_eq!(
            twice,
            [ActionKind::Sorted(0, true), ActionKind::Sorted(0, false)]
        );
        // a click on the row itself still chooses it alone
        check(&mut ui, table, "a");
        let row = place(&mut ui, table, Role::TableRow, &Label::data("c"));
        tap(&mut ui, row);
        assert_eq!(ui.selected_rows(table).unwrap(), [2]);
    }
}

/// Drags the row `name` out of the window and lets it go inside again: the rows that went along.
fn drag(ui: &mut Ui, table: NodeId, name: &str) -> Vec<usize> {
    let from = place(ui, table, Role::TableRow, &Label::data(name));
    move_to(ui, from);
    press(ui, from);
    let near = Point::new(from.x + 20.0, from.y);
    let begun = of(&move_to(ui, near));
    assert!(begun.contains(&ActionKind::DragStarted), "{begun:?}");
    assert_eq!(ui.dragged_out(), None, "still inside");
    move_to(ui, Point::new(SURFACE.w + 5.0, from.y));
    assert_eq!(ui.dragged_out(), Some(table));
    release(ui, near);
    assert_eq!(ui.dragged_out(), None);
    ui.selected_rows(table).unwrap()
}

#[test]
fn a_dragged_row_takes_the_marked_ones_along_or_goes_alone() {
    let (mut ui, table) = files(Lang::En);
    ui.set_draggable(table, true).unwrap();
    for name in ["a", "b"] {
        check(&mut ui, table, name);
    }
    assert_eq!(drag(&mut ui, table, "b"), [0, 1], "one of the marked: all");
    assert_eq!(drag(&mut ui, table, "d"), [3], "another one: alone");
    // the header is not dragged
    let name = place(&mut ui, table, Role::ColumnHeader, &Label::data("Name"));
    move_to(&mut ui, name);
    press(&mut ui, name);
    let moved = move_to(&mut ui, Point::new(name.x + 40.0, name.y));
    assert!(!of(&moved).contains(&ActionKind::DragStarted));
}

#[test]
fn a_dragged_tile_goes_along_with_the_marked_ones_or_alone() {
    let mut ui = common::ui(Lang::En, ThemeKind::Dark, SURFACE);
    let root = ui.root();
    let list = List::new().multi().name(Label::key("demo.files"));
    let list = ui.add(root, list).unwrap();
    let tile = |ui: &mut Ui, name: &str| {
        let id = ui.add(list, ListItem::new(Label::data(name))).unwrap();
        ui.set_draggable(id, true).unwrap();
        id
    };
    let [a, b, c] = ["a", "b", "c"].map(|name| tile(&mut ui, name));
    ui.layout();
    let drag = |ui: &mut Ui, id: NodeId| {
        let from = ui.rect(id).unwrap().center();
        move_to(ui, from);
        press(ui, from);
        let begun = of(&move_to(ui, Point::new(from.x + 20.0, from.y)));
        release(ui, from);
        // (it is chosen, not opened)
        assert!(!begun.contains(&ActionKind::Activated), "{begun:?}");
        ui.selected_rows(list).unwrap()
    };
    ui.set_item_selected(a, true).unwrap();
    assert_eq!(drag(&mut ui, c), [2], "never the ones marked before");
    let pos = ui.rect(b).unwrap().center();
    let modifiers = ultar_ui::event::Modifiers {
        ctrl: true,
        ..Default::default()
    };
    ui.handle(Event::Modifiers { modifiers });
    tap(&mut ui, pos);
    ui.handle(Event::Modifiers {
        modifiers: Default::default(),
    });
    assert_eq!(drag(&mut ui, b), [1, 2]);
}

fn menu(entries: &[&str]) -> Option<Menu> {
    let items = entries.iter().zip(1..);
    let items = items.map(|(name, id)| MenuItem::new(id, Label::data(name)));
    Some(Menu::new(items.collect()))
}

/// The secondary button at `pos`, without a menu open before.
fn right_click(ui: &mut Ui, pos: Point) -> Vec<ActionKind> {
    ui.close_menu();
    move_to(ui, pos);
    let button = PointerButton::Secondary;
    let actions = of(&ui.handle(Event::PointerDown { pos, button }));
    ui.handle(Event::PointerUp { pos, button });
    actions
}

fn menu_key(ui: &mut Ui) -> Vec<ActionKind> {
    ui.close_menu();
    let modifiers = Modifiers::default();
    let key = Key::Menu;
    of(&ui.handle(Event::Key { key, modifiers }))
}

/// The menu of a table is about the row it opens at: with the marked ones when that one is
/// marked, else it alone; beside the rows about none.
#[test]
fn a_menu_chooses_the_row_it_opens_at() {
    use ActionKind::{Opened, Selected, SelectionChanged};
    let (mut ui, table) = files(Lang::En);
    ui.set_context_menu(table, menu(&["Open"])).unwrap();
    let row = |ui: &mut Ui, name| place(ui, table, Role::TableRow, &Label::data(name));
    let [b, d] = ["b", "d"].map(|name| row(&mut ui, name));
    ui.set_selected_rows(table, &[0, 1]).unwrap();
    assert_eq!(right_click(&mut ui, b), [Opened]);
    assert_eq!(ui.selected_rows(table).unwrap(), [0, 1]);
    assert_eq!(right_click(&mut ui, d), [Selected(3), Opened]);
    assert_eq!(ui.selected_rows(table).unwrap(), [3]);
    // its checkbox is a part of the row
    let a = place(&mut ui, table, Role::Checkbox, &Label::data("a"));
    assert_eq!(right_click(&mut ui, a), [Selected(0), Opened]);
    let name = place(&mut ui, table, Role::ColumnHeader, &Label::data("Name"));
    assert_eq!(right_click(&mut ui, name), [SelectionChanged, Opened]);
    assert!(ui.selected_rows(table).unwrap().is_empty());
    // from the keyboard the row the keys are at, though it is not marked any more
    ui.close_menu();
    ui.focus(table).unwrap();
    ui.set_selected_rows(table, &[4]).unwrap();
    assert_eq!(menu_key(&mut ui), [SelectionChanged, Opened]);
    assert_eq!(ui.selected_rows(table).unwrap(), [0]);
}

/// The same for the tiles of a list; and the menu that opened shows what the application says
/// about the tile just chosen.
#[test]
fn a_menu_chooses_the_tile_it_opens_at() {
    use ActionKind::{Opened, SelectionChanged};
    let mut ui = common::ui(Lang::En, ThemeKind::Dark, SURFACE);
    let root = ui.root();
    let mut list = List::new().multi().name(Label::key("demo.files"));
    list.flex = Flex::row();
    let list = ui.add(root, list).unwrap();
    ui.set_context_menu(list, menu(&["New folder"])).unwrap();
    let [a, b, c] = ["a", "b", "c"].map(|name| {
        let id = ui.add(list, ListItem::new(Label::data(name)).tile());
        let id = id.unwrap();
        ui.set_context_menu(id, menu(&["Open"])).unwrap();
        id
    });
    ui.layout();
    let [at_b, at_c] = [b, c].map(|id| ui.rect(id).unwrap().center());
    ui.set_item_selected(a, true).unwrap();
    let modifiers = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    ui.handle(Event::Modifiers { modifiers });
    tap(&mut ui, at_b);
    let modifiers = Modifiers::default();
    ui.handle(Event::Modifiers { modifiers });
    assert_eq!(right_click(&mut ui, at_b), [Opened]);
    assert_eq!(ui.selected_rows(list).unwrap(), [0, 1]);
    assert_eq!(right_click(&mut ui, at_c), [SelectionChanged, Opened]);
    assert_eq!(ui.selected_rows(list).unwrap(), [2]);
    assert_eq!(ui.menu_owner(), Some(c));
    let small = ui.menu_rect(0).unwrap();
    ui.set_context_menu(c, menu(&["Open", "Rename", "Move to trash"]))
        .unwrap();
    ui.refresh_context_menu(c).unwrap();
    let full = ui.menu_rect(0).unwrap();
    assert_eq!((full.x, full.y), (small.x, small.y));
    assert!(full.h > small.h, "{full:?} {small:?}");
    // another node's menu stays as it is
    ui.set_context_menu(b, menu(&["Open", "Rename"])).unwrap();
    ui.refresh_context_menu(b).unwrap();
    assert_eq!(ui.menu_rect(0), Some(full));

    // the key is about the tile with the focus
    ui.close_menu();
    ui.focus(a).unwrap();
    assert_eq!(menu_key(&mut ui), [SelectionChanged, Opened]);
    assert_eq!(ui.selected_rows(list).unwrap(), [0]);
    // beside the tiles the menu is the list's, and nothing stays marked
    let r = ui.rect(list).unwrap();
    let beside = Point::new(r.x + r.w - 4.0, at_c.y);
    assert_eq!(ui.node_at(beside), Some(list));
    assert_eq!(right_click(&mut ui, beside), [SelectionChanged, Opened]);
    assert!(ui.selected_rows(list).unwrap().is_empty());
    assert_eq!(ui.menu_owner(), Some(list));
}

/// A tile shows a long name on two lines, as the desktop does; one that needs more is cut before
/// its end, so that the ending is seen. A short name's tile is as low as on the board.
#[test]
fn a_tile_shows_a_long_name_on_two_lines_with_its_ending() {
    let names = [
        "a.txt",
        "probe-tunnel.conf",
        "Abrechnung_der_Reisekosten_im_Dezember_2026.xlsx",
        "صورة_من_رحلة_الصيف_الطويلة_إلى_البحر.jpeg",
    ];
    for lang in [Lang::En, Lang::Ar] {
        let mut ui = common::ui(lang, ThemeKind::Dark, SURFACE);
        let root = ui.root();
        let mut list = List::new().name(Label::key("demo.files"));
        list.flex = Flex::row();
        let list = ui.add(root, list).unwrap();
        let tiles = names.map(|name| {
            let tile = ListItem::new(Label::name(name)).tile();
            ui.add(list, tile).unwrap()
        });
        let (_, seen) = audit::record(|| render(&mut ui).unwrap());
        let tiles = tiles.map(|id| ui.rect(id).unwrap());
        assert!(tiles[0].h < tiles[1].h && tiles[1].h == tiles[2].h);
        for (i, (name, tile)) in names.iter().zip(&tiles).enumerate() {
            let shown = seen.texts.iter().find(|t| {
                let text = t.text.trim_matches(['\u{2068}', '\u{2069}']);
                text.chars().take(5).eq(name.chars().take(5))
            });
            let shown = shown.unwrap_or_else(|| panic!("{name}: {seen:?}"));
            let (cut, lines) = (shown.truncated, shown.lines.len());
            assert_eq!((cut, lines), (i > 1, if i == 0 { 1 } else { 2 }), "{name}");
            let ending = name.rsplit('.').next().unwrap();
            let text = shown.text.trim_end_matches('\u{2069}');
            assert!(text.ends_with(ending), "{text}");
            for line in &shown.lines {
                assert!(line.x >= tile.x && line.right() <= tile.right() + 0.5);
                assert!(line.bottom() <= tile.bottom() + 0.5, "{line:?} {tile:?}");
            }
        }
    }
}
