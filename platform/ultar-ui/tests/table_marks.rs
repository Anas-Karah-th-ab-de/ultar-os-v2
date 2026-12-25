//! Marking rows of a table by checkbox and dragging what is marked (OFFEN-PLAN 9.4): what a click
//! on a box does, what the header's box says, what goes along with a dragged row or tile, and when
//! a drag has left the window.

mod common;

use common::{press, release};
use ultar_ui::event::{ActionKind, Event, Response};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{NodeId, Role, Ui};
use ultar_ui::widgets::{Label, List, ListItem, Table};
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
