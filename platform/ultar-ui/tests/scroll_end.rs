//! A scroll container that stays at its end (`Scroll::from_end`): the helper's conversation on the
//! phone.

mod common;

use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::event::Event;
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::{Button, Label, Scroll};
use ultar_ui::{Lang, Point, Size};

fn offset(ui: &Ui, id: NodeId) -> f32 {
    ui.scroll_offset(id).unwrap()
}

fn wheel(ui: &mut Ui, pos: Point, lines: f32) {
    ui.handle(Event::Scroll { pos, lines });
}

/// A conversation shows its end when it is opened, when it grows and when the keyboard on the
/// screen takes room; who scrolled up to read stays there. What moved is painted.
#[test]
fn a_conversation_shows_its_end_until_somebody_scrolls_away() {
    let size = Size::new(400.0, 600.0);
    let mut ui = common::ui(Lang::Ar, ThemeKind::Dark, size);
    let root = ui.root();
    let talk = Scroll::new().from_end();
    let talk = ui.add_sized(root, talk, Sizing::grow(1)).unwrap();
    let mut say = |ui: &mut Ui, n: usize| {
        let words = Button::new(Label::data(&format!("{n}")));
        ui.add(talk, words).unwrap()
    };
    let shows = |ui: &Ui, id: NodeId| {
        let (words, view) = (ui.rect(id).unwrap(), ui.rect(talk).unwrap());
        words.y >= view.y - 0.5 && words.bottom() <= view.bottom() + 0.5
    };
    let first = say(&mut ui, 0);
    ui.layout();
    assert!(shows(&ui, first) && offset(&ui, talk) == 0.0, "it fits");
    let mut last = first;
    for n in 1..40 {
        last = say(&mut ui, n);
    }
    let paint = |ui: &mut Ui, on: Option<Canvas>| {
        let size = ui.size();
        let format = PixelFormat::Rgba8;
        let new = || Canvas::new(size.w as u32, size.h as u32, format).unwrap();
        let mut canvas = on.unwrap_or_else(new);
        ui.paint(&mut canvas);
        canvas
    };
    let mut canvas = paint(&mut ui, None);
    assert!(shows(&ui, last) && !shows(&ui, first));
    last = say(&mut ui, 40);
    canvas = paint(&mut ui, Some(canvas));
    assert!(shows(&ui, last), "it grew");
    let mut whole = Canvas::new(400, 600, PixelFormat::Rgba8).unwrap();
    ui.paint_all(&mut whole);
    let same = |(x, y)| canvas.pixel(x, y) == whole.pixel(x, y);
    let mut all = (0..600).flat_map(|y| (0..400).map(move |x| (x, y)));
    assert!(all.all(same), "all that moved is painted");
    ui.set_size(Size::new(400.0, 300.0)).unwrap();
    ui.layout();
    assert!(shows(&ui, last), "less room");
    // reading further up: what comes now does not pull it down, back at the end it does
    let pos = ui.rect(talk).unwrap().center();
    wheel(&mut ui, pos, -10.0);
    let at = offset(&ui, talk);
    say(&mut ui, 41);
    ui.set_size(size).unwrap();
    ui.layout();
    assert_eq!(offset(&ui, talk), at);
    wheel(&mut ui, pos, 1.0e9);
    last = say(&mut ui, 42);
    ui.layout();
    assert!(shows(&ui, last), "at the end again");
}
