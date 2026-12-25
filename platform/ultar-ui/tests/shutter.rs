//! The camera's round button (`BrickKind::Shutter`, boards CameraMic and CompactCameraMic): a ring
//! with a disc or a square in it, told apart by their size and not only by colour, and operated
//! like every button.

mod common;

use ultar_ui::canvas::Canvas;
use ultar_ui::event::{ActionKind, Event, Key, Modifiers, PointerButton};
use ultar_ui::layout::{CrossAlign, Flex, MainAlign};
use ultar_ui::tokens::{ColorRole, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::{Brick, BrickKind, Label, ShutterLook};
use ultar_ui::{Color, Lang, Point, Size};

const SIZE: Size = Size { w: 120.0, h: 100.0 };

fn button(look: ShutterLook, theme: ThemeKind) -> (Ui, NodeId) {
    let mut ui = common::ui(Lang::En, theme, SIZE);
    let row = Flex::row().main(MainAlign::Center);
    ui.set_root_flex(row.cross(CrossAlign::Center));
    let brick = Brick::new(BrickKind::Shutter(look), Label::data("Take photo"));
    let node = ui.add(ui.root(), brick).unwrap();
    (ui, node)
}

fn painted(ui: &mut Ui) -> Canvas {
    ultar_ui::snapshot::render(ui).unwrap()
}

/// The points along the middle line, from the left edge, that have this colour.
fn across(canvas: &Canvas, colour: Color) -> Vec<i32> {
    let near = |a: u8, b: u8| a.abs_diff(b) < 12;
    let same = |x: &i32| {
        let p = canvas.pixel(*x, 50).unwrap();
        near(p.r, colour.r) && near(p.g, colour.g) && near(p.b, colour.b)
    };
    (0..SIZE.w as i32).filter(same).collect()
}

#[test]
fn the_three_looks_differ_in_size_and_not_only_in_colour() {
    for theme in [ThemeKind::Dark, ThemeKind::Light] {
        let (mut ui, node) = button(ShutterLook::Photo, theme);
        ui.layout();
        let rect = ui.rect(node).unwrap();
        assert_eq!((rect.w, rect.h), (64.0, 64.0), "the board's 64 points");
        let palette = ui.env().palette();
        let (text, red) = (palette.get(ColorRole::Text), palette.get(ColorRole::Danger));
        let photo = across(&painted(&mut ui), text);
        // the ring at both ends (28 and 92) and a disc of 48 between them
        assert!(photo.contains(&29) && photo.contains(&90), "{photo:?}");
        assert!((48..=52).contains(&(photo.len() as i32 - 4)), "{photo:?}");
        let width = |look| {
            let (mut ui, _) = button(look, theme);
            let canvas = painted(&mut ui);
            assert!(across(&canvas, text).len() <= 6, "only the ring");
            across(&canvas, red).len() as i32
        };
        let (record, stop) = (width(ShutterLook::Record), width(ShutterLook::Stop));
        assert!((38..=40).contains(&record), "{record}");
        assert!((22..=24).contains(&stop), "{stop}");
    }
}

#[test]
fn it_is_pressed_by_pointer_and_keyboard() {
    let (mut ui, node) = button(ShutterLook::Record, ThemeKind::Dark);
    let quiet = painted(&mut ui);
    let pos = Point::new(60.0, 50.0);
    let button = PointerButton::Primary;
    ui.handle(Event::PointerMove { pos });
    ui.handle(Event::PointerDown { pos, button });
    let beside = Point::new(60.0, 24.0);
    let at = |c: &Canvas| c.pixel(beside.x as i32, beside.y as i32).unwrap();
    assert_ne!(at(&quiet), at(&painted(&mut ui)), "it shows the press");
    let up = ui.handle(Event::PointerUp { pos, button }).actions;
    assert_eq!(up.len(), 1);
    assert_eq!((up[0].node, up[0].kind), (node, ActionKind::Activated));
    ui.focus(node).unwrap();
    let (key, modifiers) = (Key::Space, Modifiers::NONE);
    let pressed = ui.handle(Event::Key { key, modifiers }).actions;
    assert_eq!(pressed[0].kind, ActionKind::Activated);
    let tree = ui.a11y_tree();
    let said = tree.iter().find(|n| n.id == node).unwrap();
    assert_eq!(said.name, Some(Label::data("Take photo")));
}
