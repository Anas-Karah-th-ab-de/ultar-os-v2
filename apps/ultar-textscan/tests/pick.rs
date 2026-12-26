//! Picking text on the picture: a tap, a drag across lines, a long press, the ends of the marks, the
//! keyboard, what a screen reader gets – level and on a turned sheet, in Arabic from the right.
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};
use ultar_textscan::pick::{Look, Pick, Picked, Place};
use ultar_textscan::TextLine;
use ultar_ui::event::{Key, Modifiers};
use ultar_ui::finger::HOLD;
use ultar_ui::{Point, Rect};

const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::NONE
};
const CTRL: Modifiers = Modifiers {
    ctrl: true,
    ..Modifiers::NONE
};

/// A line of characters 10 pixels wide and 20 high.
fn line(text: &str, x: u32, y: u32) -> TextLine {
    TextLine {
        text: text.to_owned(),
        x,
        y,
        w: 10 * text.chars().count() as u32,
        h: 20,
        high: 20,
        sure: 95,
        ..TextLine::default()
    }
}

/// Two lines and a cell beside the first; given as they come from the service, not in order.
fn receipt() -> Vec<TextLine> {
    vec![
        line("3,50 EUR", 300, 98),
        line("Tee mit Milch", 100, 100),
        line("Kuchen vom Blech", 100, 150),
    ]
}

/// The place `p` after the sheet was turned by `degrees` around (300, 300).
fn turned(p: (f32, f32), degrees: f32) -> (f32, f32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (x, y) = (p.0 - 300.0, p.1 - 300.0);
    (300.0 + x * cos - y * sin, 300.0 + x * sin + y * cos)
}

fn turned_line(line: &TextLine, degrees: u16) -> TextLine {
    let (sin, cos) = f32::from(degrees).to_radians().sin_cos();
    let (x, y) = turned(line.middle(), f32::from(degrees));
    let (long, high) = (line.w as f32, line.h as f32);
    let w = long * cos.abs() + high * sin.abs();
    let h = long * sin.abs() + high * cos.abs();
    TextLine {
        x: (x - w / 2.0).round() as u32,
        y: (y - h / 2.0).round() as u32,
        w: w.round() as u32,
        h: h.round() as u32,
        turn: degrees * 10,
        ..line.clone()
    }
}

/// A point of the window over the picture, which is shown half as large.
fn at(on: (f32, f32)) -> Place {
    Place {
        pos: Point::new(on.0 / 2.0, on.1 / 2.0),
        on,
        per: 2.0,
    }
}

fn pick(lines: &[TextLine]) -> Pick {
    let mut pick = Pick::default();
    pick.set(lines);
    pick
}

/// Presses at the first place, goes over the others and lets go at the last.
fn drag(pick: &mut Pick, way: &[(f32, f32)], finger: bool) -> Option<Picked> {
    pick.down(at(way[0]), finger, Instant::now());
    for on in &way[1..] {
        pick.moved(at(*on));
    }
    pick.up(at(way[way.len() - 1]))
}

/// Whether the words at `on` are tinted.
fn tint(pick: &Pick, on: (f32, f32)) -> bool {
    let look = Look {
        accent: [200, 0, 0],
        scale: 1.0,
        per: 1.0,
    };
    let mut data = [255u8].repeat(700 * 700 * 4);
    pick.paint(&mut data, (700, 700), look, |p| p);
    data[(on.1 as usize * 700 + on.0 as usize) * 4] < 200
}

fn copied(text: &str) -> Option<Picked> {
    Some(Picked::Copy(text.to_owned()))
}

#[test]
fn a_tap_copies_a_line_and_beside_the_text_it_takes_the_marks_away() {
    let mut pick = pick(&receipt());
    assert!(pick.down(at((150.0, 110.0)), false, Instant::now()));
    assert_eq!(pick.up(at((151.0, 110.0))), copied("Tee mit Milch"));
    // it is seen which line it was, but nothing is marked: "copy all" stays what it is
    assert!(tint(&pick, (150.0, 110.0)) && !tint(&pick, (150.0, 160.0)));
    assert_eq!(pick.marked(), 0);
    assert!(pick.text().starts_with("Tee mit Milch\n3,50"));
    assert_eq!(pick.key(Key::Char('c'), CTRL), copied("Tee mit Milch"));
    // a finger may miss it a little, the pointer may not
    let near = (150.0, 185.0);
    assert!(pick.down(at(near), true, Instant::now()));
    assert_eq!(pick.up(at(near)), copied("Kuchen vom Blech"));
    assert!(!pick.down(at(near), false, Instant::now()));
    assert_eq!(pick.up(at(near)), Some(Picked::Marks));
    assert!(!tint(&pick, (150.0, 160.0)));
    assert_eq!(drag(&mut pick, &[(500.0, 400.0)], false), None);
    // with nothing marked it is all of the text, in the order it is read
    assert_eq!(pick.text(), "Tee mit Milch\n3,50 EUR\nKuchen vom Blech");
    assert_eq!(pick.table(), "Tee mit Milch\t3,50 EUR\nKuchen vom Blech");
}

#[test]
fn a_drag_marks_words_across_lines() {
    let mut pick = pick(&receipt());
    // from the middle of "mit" down to "vom"
    let way = [(155.0, 110.0), (200.0, 130.0), (195.0, 160.0)];
    assert_eq!(drag(&mut pick, &way, false), Some(Picked::Marks));
    assert_eq!(pick.text(), "mit Milch\n3,50 EUR\nKuchen vom");
    assert_eq!(pick.table(), "mit Milch\t3,50 EUR\nKuchen vom");
    assert_eq!(pick.marked(), 6);
    assert_eq!(pick.key(Key::Char('c'), CTRL), copied(&pick.text()));
    // upwards it is the same, and within a line it is a part of it
    let back = [(195.0, 160.0), (155.0, 110.0)];
    drag(&mut pick, &back, true);
    assert_eq!(pick.text(), "mit Milch\n3,50 EUR\nKuchen vom");
    drag(&mut pick, &[(110.0, 112.0), (160.0, 112.0)], true);
    assert_eq!(pick.text(), "Tee mit");
    // beside a short line it stays on its height
    drag(&mut pick, &[(110.0, 160.0), (900.0, 165.0)], false);
    assert_eq!(pick.text(), "Kuchen vom Blech");
}

#[test]
fn arabic_is_marked_from_the_right() {
    let lines = [line("شاي بالنعناع ساخن", 100, 100), line("كعك طازج", 190, 150)];
    let mut pick = pick(&lines);
    // the first word stands on the right: from there to the middle
    drag(&mut pick, &[(262.0, 110.0), (200.0, 110.0)], false);
    assert_eq!(pick.text(), "شاي بالنعناع");
    // and on to the first word of the next line
    drag(&mut pick, &[(200.0, 110.0), (262.0, 160.0)], false);
    assert_eq!(pick.text(), "بالنعناع ساخن\nكعك");
    // with the keyboard the arrow to the left goes on, as the text does
    pick.key(Key::Home, Modifiers::NONE);
    pick.key(Key::ArrowLeft, SHIFT);
    pick.key(Key::ArrowLeft, SHIFT);
    assert_eq!(pick.text(), "شاي بالنعناع");
    pick.key(Key::ArrowRight, SHIFT);
    assert_eq!(pick.text(), "شاي");
}

#[test]
fn on_a_turned_sheet_the_marks_lie_as_the_lines_do() {
    for degrees in [12, 45, 90, 180, 345] {
        let lines: Vec<TextLine> = receipt()
            .iter()
            .map(|l| turned_line(l, degrees))
            .collect();
        let mut pick = pick(&lines);
        let on = |p| turned(p, f32::from(degrees));
        drag(&mut pick, &[on((155.0, 110.0)), on((195.0, 160.0))], false);
        assert_eq!(
            pick.text(),
            "mit Milch\n3,50 EUR\nKuchen vom",
            "{degrees}°"
        );
        assert_eq!(pick.table(), "mit Milch\t3,50 EUR\nKuchen vom");
        // the marked words are tinted where they lie, the others are not, the frames go around
        let area = (700, 700);
        let mut data = [255u8, 255, 255, 255].repeat(700 * 700);
        let look = Look {
            accent: [200, 0, 0],
            scale: 1.0,
            per: 1.0,
        };
        pick.paint(&mut data, area, look, |p| p);
        let blue = |p: (f32, f32)| {
            let (x, y) = on(p);
            data[(y.round() as usize * 700 + x.round() as usize) * 4]
        };
        assert!(blue((155.0, 110.0)) < 200, "{degrees}°: mit");
        assert!(blue((195.0, 160.0)) < 200, "{degrees}°: vom");
        assert_eq!(blue((115.0, 110.0)), 255, "{degrees}°: Tee");
        assert_eq!(blue((235.0, 160.0)), 255, "{degrees}°: Blech");
        assert!(blue((115.0, 100.0)) < 120, "{degrees}°: the frame");
    }
}

#[test]
fn a_long_press_marks_a_word_and_its_ends_can_be_moved() {
    let mut pick = pick(&receipt());
    let start = Instant::now();
    pick.down(at((195.0, 160.0)), true, start);
    assert!(pick.rests());
    assert!(!pick.rest(start + HOLD - Duration::from_millis(5)));
    assert!(pick.rest(start + HOLD));
    assert_eq!((pick.text().as_str(), pick.marked()), ("vom", 1));
    // letting go keeps it: nothing is copied yet
    assert_eq!(pick.up(at((195.0, 160.0))), Some(Picked::Marks));
    assert_eq!(pick.text(), "vom");
    // the knob below its end, pulled to the end of the line
    drag(&mut pick, &[(200.0, 184.0), (250.0, 184.0)], true);
    assert_eq!(pick.text(), "vom Blech");
    // held and let go it stays; below its beginning, pulled up to the line above
    drag(&mut pick, &[(260.0, 184.0)], true);
    assert_eq!(pick.text(), "vom Blech");
    drag(&mut pick, &[(170.0, 184.0), (155.0, 134.0)], true);
    assert_eq!(pick.text(), "mit Milch\n3,50 EUR\nKuchen vom Blech");
    // moved before it is long enough, it is a drag; given up, it is nothing
    pick.down(at((110.0, 110.0)), true, start);
    pick.give_up();
    assert!(!pick.rest(start + HOLD));
    assert_eq!(pick.up(at((110.0, 110.0))), None);
}

#[test]
fn the_keyboard_gets_to_every_line() {
    let mut pick = pick(&receipt());
    assert_eq!(pick.key(Key::Enter, Modifiers::NONE), None);
    assert_eq!(pick.key(Key::Escape, Modifiers::NONE), None);
    for _ in 0..2 {
        assert!(pick.key(Key::ArrowDown, Modifiers::NONE).is_some());
    }
    assert_eq!(pick.marked(), 0);
    assert_eq!(pick.key(Key::Enter, Modifiers::NONE), copied("3,50 EUR"));
    pick.key(Key::ArrowUp, Modifiers::NONE);
    pick.key(Key::ArrowDown, SHIFT);
    assert_eq!(pick.text(), "Tee mit Milch\n3,50 EUR");
    pick.key(Key::ArrowRight, SHIFT);
    assert_eq!(pick.text(), "Tee mit Milch\n3,50 EUR\nKuchen");
    assert!(pick.key(Key::Escape, Modifiers::NONE).is_some());
    let again = pick.key(Key::Escape, Modifiers::NONE);
    assert_eq!(again, None, "then it closes");
    pick.key(Key::Char('a'), CTRL);
    assert_eq!(pick.marked(), 8);
    assert_eq!(pick.key(Key::Char('x'), Modifiers::NONE), None);
}

#[test]
fn a_reader_gets_the_lines_and_what_is_marked() {
    let mut pick = pick(&receipt());
    let half = |p: (f32, f32)| (p.0 / 2.0, p.1 / 2.0);
    let said = pick.said(half);
    assert!(said.press && said.caret.is_none());
    let texts: Vec<&str> = said.lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(texts, ["Tee mit Milch", "3,50 EUR", "Kuchen vom Blech"]);
    assert_eq!(said.lines[2].rect, Rect::new(50.0, 75.0, 80.0, 10.0));
    pick.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(pick.said(half).caret, Some((0, 0, 0)));
    drag(&mut pick, &[(155.0, 110.0), (195.0, 160.0)], false);
    assert_eq!(pick.said(half).caret, Some((2, 0, 10)), "Kuchen vom");
    assert_eq!(pick.take_line(1), copied("3,50 EUR"));
    pick.clear();
    assert!(pick.said(half).lines.is_empty());
    assert_eq!(pick.take_line(0), None);
}
