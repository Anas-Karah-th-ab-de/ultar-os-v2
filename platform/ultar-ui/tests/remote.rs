//! Operation by a remote control (`Ui::set_remote`): four arrows, OK and Back reach and
//! operate every widget – no Tab key, no pointer. Up and Down always lead on, Left and Right
//! operate the widget or go to the stop beside it, a text field waits for OK.

mod common;

use common::{display_settings, key};
use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::event::{ActionKind, Key};
use ultar_ui::layout::{Flex, Sizing};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::{Button, Checkbox, Label, RadioGroup, Scroll, Table, Text, Tree, TreeItem};
use ultar_ui::{Lang, Size};

const SURFACE: Size = Size::new(720.0, 760.0);

fn remote(lang: Lang, size: Size) -> Ui {
    let mut ui = common::ui(lang, ThemeKind::Dark, size);
    ui.set_remote(true);
    ui
}

fn d(text: &str) -> Label {
    Label::data(text)
}

/// Presses `with` until `target` has the focus; fails when it is not reached in `most` presses.
fn go(ui: &mut Ui, with: Key, target: NodeId, most: usize) {
    for _ in 0..most {
        if ui.focused() == Some(target) {
            return;
        }
        key(ui, with);
    }
    assert_eq!(ui.focused(), Some(target), "not reached with {with:?}");
}

#[test]
fn down_and_up_pass_every_stop_once_and_no_widget_holds_them() {
    for lang in common::LANGS {
        let mut ui = remote(lang, SURFACE);
        let s = display_settings(&mut ui).unwrap();
        let order = ui.focus_order();
        assert!(order.contains(&s.brightness) && order.contains(&s.name));
        let mut passed = Vec::new();
        for _ in 0..order.len() {
            assert!(key(&mut ui, Key::ArrowDown).consumed);
            passed.push(ui.focused().unwrap());
        }
        assert_eq!(
            passed, order,
            "{lang:?}: one press, one stop – slider and field too"
        );
        assert!(
            !key(&mut ui, Key::ArrowDown).consumed,
            "the end does not wrap"
        );
        assert_eq!(ui.focused(), order.last().copied());
        assert!(
            (ui.value(s.brightness).unwrap() - 70.0).abs() < 0.01,
            "passed, not set"
        );
        let mut back = Vec::new();
        for _ in 1..order.len() {
            assert!(key(&mut ui, Key::ArrowUp).consumed);
            back.push(ui.focused().unwrap());
        }
        back.reverse();
        assert_eq!(back, order[..order.len() - 1]);
    }
}

#[test]
fn a_slider_is_set_with_left_and_right() {
    for lang in common::LANGS {
        let mut ui = remote(lang, SURFACE);
        let s = display_settings(&mut ui).unwrap();
        go(&mut ui, Key::ArrowDown, s.brightness, 20);
        let more = if lang == Lang::Ar {
            Key::ArrowLeft
        } else {
            Key::ArrowRight
        };
        let response = key(&mut ui, more);
        assert!(response
            .actions
            .iter()
            .any(|a| a.node == s.brightness && a.kind == ActionKind::ValueChanged(75.0)));
        assert_eq!(ui.focused(), Some(s.brightness), "{lang:?}");
    }
}

#[test]
fn a_text_field_is_passed_until_ok_and_left_with_back() {
    let mut ui = remote(Lang::En, SURFACE);
    let s = display_settings(&mut ui).unwrap();
    go(&mut ui, Key::ArrowDown, s.name, 20);
    assert!(ui.text_parked(), "reached with an arrow: no keyboard yet");
    key(&mut ui, Key::ArrowUp);
    assert_eq!(
        ui.focused(),
        Some(s.brightness),
        "the field does not hold the arrows"
    );
    assert!(!ui.text_parked());
    key(&mut ui, Key::ArrowDown);
    assert!(key(&mut ui, Key::Enter).consumed);
    assert!(!ui.text_parked(), "OK begins typing");
    key(&mut ui, Key::Char('t'));
    key(&mut ui, Key::Char('v'));
    assert_eq!(ui.text(s.name).unwrap(), "tv");
    assert!(key(&mut ui, Key::Escape).consumed);
    assert!(ui.text_parked(), "Back ends typing");
    assert_eq!(
        (ui.focused(), ui.text(s.name).unwrap()),
        (Some(s.name), "tv")
    );
    // the keyboard's Enter submits and ends typing as well
    key(&mut ui, Key::Enter);
    let response = key(&mut ui, Key::Enter);
    assert!(response.actions.iter().any(|a| a.node == s.name));
    assert!(ui.text_parked());
    key(&mut ui, Key::ArrowDown);
    assert_eq!(ui.focused(), Some(s.detect));
}

#[test]
fn a_click_or_a_typed_letter_begins_typing_at_once() {
    let mut ui = remote(Lang::En, SURFACE);
    let s = display_settings(&mut ui).unwrap();
    go(&mut ui, Key::ArrowDown, s.name, 20);
    key(&mut ui, Key::Char('a'));
    assert!(!ui.text_parked());
    assert_eq!(ui.text(s.name).unwrap(), "a");
    key(&mut ui, Key::Escape);
    assert!(ui.text_parked());
    common::click(&mut ui, s.name);
    assert!(!ui.text_parked(), "a pointer that is there after all");
    ui.focus(s.apply).unwrap();
    ui.focus(s.name).unwrap();
    assert!(!ui.text_parked(), "the app put the focus there: typing");
}

#[test]
fn left_and_right_go_along_a_row_of_buttons() {
    let mut ui = remote(Lang::En, SURFACE);
    let s = display_settings(&mut ui).unwrap();
    go(&mut ui, Key::ArrowDown, s.revert, 20);
    assert!(key(&mut ui, Key::ArrowRight).consumed);
    assert_eq!(ui.focused(), Some(s.apply));
    assert!(
        !key(&mut ui, Key::ArrowRight).consumed,
        "nothing lies beyond"
    );
    key(&mut ui, Key::ArrowLeft);
    key(&mut ui, Key::ArrowLeft);
    assert_eq!(ui.focused(), Some(s.detect));
}

#[test]
fn ok_ticks_a_checkbox_and_a_radio_group_is_chosen_sideways() {
    let mut ui = remote(Lang::En, SURFACE);
    let root = ui.root();
    let check = ui.add(root, Checkbox::new(d("Media"), false)).unwrap();
    let options = vec![d("Dark"), d("Light"), d("Auto")];
    let radio = ui
        .add(root, RadioGroup::new(d("Theme"), options).selected(0))
        .unwrap();
    let after = ui.add(root, Button::new(d("Apply"))).unwrap();
    key(&mut ui, Key::ArrowDown);
    assert_eq!(ui.focused(), Some(check));
    assert!(key(&mut ui, Key::Enter).consumed);
    assert!(
        ui.is_checked(check).unwrap(),
        "there is no Space on a remote control"
    );
    key(&mut ui, Key::ArrowDown);
    assert_eq!(ui.focused(), Some(radio));
    key(&mut ui, Key::ArrowRight);
    assert_eq!(ui.radio_selected(radio).unwrap(), Some(1));
    key(&mut ui, Key::ArrowDown);
    assert_eq!(ui.focused(), Some(after), "Down leaves the group");
    assert_eq!(
        ui.radio_selected(radio).unwrap(),
        Some(1),
        "and changes nothing"
    );
}

#[test]
fn a_table_and_a_tree_give_up_and_down_at_their_edge() {
    let mut ui = remote(Lang::En, SURFACE);
    let root = ui.root();
    let before = ui.add(root, Button::new(d("Before"))).unwrap();
    let rows = ["a", "b"].iter().map(|n| vec![d(n)]).collect();
    let table = ui
        .add(root, Table::new(d("Files"), vec![d("Name")]).rows(rows))
        .unwrap();
    let items = vec![TreeItem::new(d("x"), 0), TreeItem::new(d("y"), 0)];
    let tree = ui.add(root, Tree::new(d("Folders"), items)).unwrap();
    let after = ui.add(root, Button::new(d("After"))).unwrap();
    go(&mut ui, Key::ArrowDown, table, 3);
    // the rows first, then on: a, b, tree
    go(&mut ui, Key::ArrowDown, tree, 4);
    go(&mut ui, Key::ArrowDown, after, 4);
    go(&mut ui, Key::ArrowUp, tree, 2);
    go(&mut ui, Key::ArrowUp, table, 4);
    // up through the rows and the header, then on
    go(&mut ui, Key::ArrowUp, before, 5);
}

#[test]
fn a_scroll_container_with_stops_is_no_stop_and_a_text_to_read_is_scrolled() {
    let mut ui = remote(Lang::En, Size::new(400.0, 300.0));
    let root = ui.root();
    let list = ui.add_sized(root, Scroll::new(), Sizing::grow(1)).unwrap();
    let column = ui.add(list, Flex::column()).unwrap();
    let buttons: Vec<NodeId> = (0..12)
        .map(|i| ui.add(column, Button::new(d(&format!("b{i}")))).unwrap())
        .collect();
    assert_eq!(
        ui.focus_order(),
        buttons,
        "the focus scrolls the list itself"
    );
    go(&mut ui, Key::ArrowDown, buttons[11], 12);
    assert!(ui.scroll_offset(list).unwrap() > 0.0);

    let mut ui = remote(Lang::En, Size::new(400.0, 300.0));
    let root = ui.root();
    let before = ui.add(root, Button::new(d("Before"))).unwrap();
    let text = ui.add_sized(root, Scroll::new(), Sizing::grow(1)).unwrap();
    let column = ui.add(text, Flex::column()).unwrap();
    for i in 0..40 {
        ui.add(column, Text::new(d(&format!("line {i}")))).unwrap();
    }
    let after = ui.add(root, Button::new(d("After"))).unwrap();
    assert_eq!(ui.focus_order(), [before, text, after]);
    go(&mut ui, Key::ArrowDown, text, 2);
    key(&mut ui, Key::ArrowDown);
    assert!(ui.scroll_offset(text).unwrap() > 0.0, "Down reads on");
    assert_eq!(ui.focused(), Some(text));
    go(&mut ui, Key::ArrowDown, after, 200);
}

/// Apps build their tree again all the time (a new state of a service, the minute turning):
/// the remote control stays, and a field that was only passed is not typed in afterwards.
#[test]
fn a_tree_built_again_keeps_the_remote_control_and_the_passed_field() {
    let mut ui = remote(Lang::En, SURFACE);
    let s = display_settings(&mut ui).unwrap();
    go(&mut ui, Key::ArrowDown, s.name, 20);
    assert!(ui.text_parked());
    ui.clear();
    assert!(ui.is_remote(), "the device has not changed");
    let s = display_settings(&mut ui).unwrap();
    ui.focus(s.name).unwrap();
    assert!(
        ui.text_parked(),
        "no keyboard comes up because a page was rebuilt"
    );
    assert!(key(&mut ui, Key::ArrowUp).consumed);
    assert_eq!(ui.focused(), Some(s.brightness), "and Up still leads on");
    key(&mut ui, Key::ArrowDown);
    assert!((ui.value(s.brightness).unwrap() - 70.0).abs() < 0.01);
    // typing goes on after a rebuild as well
    key(&mut ui, Key::Enter);
    assert!(!ui.text_parked());
    ui.clear();
    let s = display_settings(&mut ui).unwrap();
    ui.focus(s.name).unwrap();
    assert!(!ui.text_parked());
    // a field passed before the rebuild does not park the button that gets the focus after it
    key(&mut ui, Key::Escape);
    assert!(ui.text_parked());
    ui.clear();
    let s = display_settings(&mut ui).unwrap();
    ui.focus(s.apply).unwrap();
    assert!(!ui.text_parked());
}

/// Few apps put the focus back after they built their tree again. Under a remote control the
/// tree does it: the stop of the same name, else the one at the same place.
#[test]
fn a_tree_built_again_gets_its_focus_back_by_name_and_else_by_place() {
    let mut ui = remote(Lang::En, SURFACE);
    let build = |ui: &mut Ui, names: &[&str]| -> Vec<NodeId> {
        ui.clear();
        let root = ui.root();
        names
            .iter()
            .map(|n| ui.add(root, Button::new(d(n))).unwrap())
            .collect()
    };
    let first = build(&mut ui, &["Prev", "Next", "Zoom"]);
    go(&mut ui, Key::ArrowDown, first[1], 3);
    // "Prev" is gone (the first picture): the focus stays on "Next", not on the second stop
    let second = build(&mut ui, &["Next", "Zoom"]);
    assert_eq!(ui.focused(), None, "nothing before the tree is used");
    key(&mut ui, Key::Enter);
    assert_eq!(ui.focused(), Some(second[0]), "OK went to Next again");
    // the name changed (play became pause): the stop at the same place
    let third = build(&mut ui, &["Back", "Pause"]);
    ui.layout();
    let mut canvas = Canvas::new(720, 760, PixelFormat::Rgba8).unwrap();
    ui.paint(&mut canvas);
    assert_eq!(
        ui.focused(),
        Some(third[0]),
        "the frame already shows the ring"
    );
    assert!(ui.visual(third[0]).focused);
    // the app chose a stop itself: its choice holds
    let fourth = build(&mut ui, &["Back", "Pause", "Close"]);
    ui.focus(fourth[2]).unwrap();
    key(&mut ui, Key::ArrowUp);
    assert_eq!(ui.focused(), Some(fourth[1]));
    // without a remote control nothing comes back by itself
    let mut plain = common::ui(Lang::En, ThemeKind::Dark, SURFACE);
    let root = plain.root();
    let b = plain.add(root, Button::new(d("Next"))).unwrap();
    plain.focus_with_ring(b).unwrap();
    plain.clear();
    let root = plain.root();
    plain.add(root, Button::new(d("Next"))).unwrap();
    plain.layout();
    key(&mut plain, Key::Char('x'));
    assert_eq!(plain.focused(), None);
}

#[test]
fn without_a_remote_control_the_keys_of_a_keyboard_hold() {
    let mut ui = common::ui(Lang::En, ThemeKind::Dark, SURFACE);
    let s = display_settings(&mut ui).unwrap();
    assert!(!ui.is_remote());
    ui.focus_with_ring(s.brightness).unwrap();
    key(&mut ui, Key::ArrowDown);
    assert_eq!(ui.focused(), Some(s.brightness));
    assert!((ui.value(s.brightness).unwrap() - 65.0).abs() < 0.01);
    ui.focus_with_ring(s.name).unwrap();
    assert!(!ui.text_parked());
}
