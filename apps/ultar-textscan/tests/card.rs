//! The card: what it says, what it offers and what copying gives, in Arabic, German and English.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use ultar_i18n::{Lang, Translator};
use ultar_textscan::card::Press;
use ultar_textscan::{Asked, Card, Reader, Scan, Shot, TextError, TextLine};
use ultar_ui::event::{Event, PointerButton};
use ultar_ui::geom::Point;
use ultar_ui::layout::{Flex, Padding};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, Space, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::Size;

fn line(text: &str, x: u32, y: u32) -> TextLine {
    TextLine {
        text: text.to_owned(),
        x,
        y,
        w: 80,
        h: 20,
        sure: 95,
        ..TextLine::default()
    }
}

fn ui(lang: Lang) -> Ui {
    let mut tr = Translator::new(lang);
    ultar_textscan::i18n::add_to(&mut tr);
    let env = PaintEnv::new(lang, ThemeKind::Light);
    let mut ui = Ui::new(env, InputMode::Pointer, Size::new(520.0, 460.0), tr).unwrap();
    let flex = Flex::column().gap(Space::S8);
    ui.set_root_flex(flex.padding(Padding::all(Space::S16)));
    ui
}

fn card(answer: Result<Vec<TextLine>, TextError>) -> Card {
    let reader: Arc<Reader> = Arc::new(move |_| answer.clone());
    let mut card = Card::new(Scan::default().at_once());
    card.set_reader(Some(reader));
    card.start(|| Some(Shot::from_rgba(4, 4, &[255; 64])));
    card
}

/// Clicks `node` and gives what the card makes of it.
fn click(ui: &mut Ui, card: &Card, node: NodeId) -> Option<Asked> {
    ui.layout();
    let r = ui.rect(node).unwrap();
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let button = PointerButton::Primary;
    let mut actions = ui.handle(Event::PointerDown { pos, button }).actions;
    actions.extend(ui.handle(Event::PointerUp { pos, button }).actions);
    actions.iter().find_map(|a| card.pressed(ui, a).unwrap())
}

#[test]
fn lines_are_copied_one_by_one_whole_and_as_a_table() {
    let lines = vec![
        line("Name", 10, 10),
        line("Preis", 200, 12),
        line("Tee", 10, 40),
        line("3,50", 200, 41),
    ];
    let mut card = card(Ok(lines));
    let mut ui = ui(Lang::De);
    let root = ui.root();
    let first = card.build(&mut ui, root, 240.0).unwrap();
    assert_eq!(
        Some(first),
        card.node(Press::All),
        "Enter copies everything"
    );
    let press = |ui: &mut Ui, card: &Card, press| {
        let node = card.node(press).unwrap();
        click(ui, card, node)
    };
    let copy = |text: &str| Some(Asked::Copy(text.to_owned()));
    assert_eq!(press(&mut ui, &card, Press::Line(2)), copy("Tee"));
    let all = press(&mut ui, &card, Press::All);
    assert_eq!(all, copy("Name\nPreis\nTee\n3,50"));
    let table = press(&mut ui, &card, Press::Table);
    assert_eq!(table, copy("Name\tPreis\nTee\t3,50"));
    assert_eq!(press(&mut ui, &card, Press::Close), Some(Asked::Close));
    assert!(card.node(Press::Again).is_none());
}

#[test]
fn nothing_found_and_failures_are_said() {
    let texts = |ui: &mut Ui| -> Vec<String> {
        let tree = ui.a11y_tree();
        let names = tree.into_iter().filter_map(|n| n.name);
        names
            .map(|n| n.resolve(ui.translator()).into_owned())
            .collect()
    };
    for (answer, want, again) in [
        (
            Ok(Vec::new()),
            "In diesem Bild wurde kein Text gefunden.",
            false,
        ),
        (
            Err(TextError::Busy),
            "Die Texterkennung ist beschäftigt. Gleich noch einmal versuchen.",
            true,
        ),
        (
            Err(TextError::NoModels),
            "Die Erkennungsmodelle sind nicht installiert.",
            false,
        ),
        // after a crash loop: what is going on and when it goes on (never "not available")
        (
            Err(TextError::Resting),
            "Die Texterkennung ist mehrmals abgestürzt und macht eine Pause. Versuche es in fünf \
             Minuten noch einmal.",
            true,
        ),
    ] {
        let mut card = card(answer);
        let mut ui = ui(Lang::De);
        let root = ui.root();
        card.build(&mut ui, root, 240.0).unwrap();
        assert!(texts(&mut ui).iter().any(|t| t == want), "{want}");
        assert!(card.node(Press::All).is_none() && card.node(Press::Table).is_none());
        assert_eq!(card.node(Press::Again).is_some(), again, "{want}");
    }
    // while the service reads there is a bar, and the card can be put away
    let mut card = Card::default();
    let reader: Arc<Reader> = Arc::new(|_| {
        std::thread::sleep(std::time::Duration::from_millis(300));
        Err(TextError::Failed)
    });
    card.set_reader(Some(reader));
    card.start(|| Some(Shot::from_rgba(4, 4, &[255; 64])));
    let mut ui = ui(Lang::De);
    let root = ui.root();
    card.build(&mut ui, root, 240.0).unwrap();
    assert!(texts(&mut ui).iter().any(|t| t == "Text wird gelesen …"));
    assert!(card.node(Press::Close).is_some());
}

/// The pictures go to `ULTAR_SHOTS=<dir>`.
#[test]
fn the_card_is_drawn_in_arabic_german_and_english() {
    let arabic = ["الاسم", "السعر", "شاي أخضر", "٣٫٥٠"];
    let latin = ["Invoice 4711", "Total 19,90 €", "02.12.2026", "Thank you"];
    for (lang, name) in [(Lang::Ar, "ar"), (Lang::De, "de"), (Lang::En, "en")] {
        let texts = if lang == Lang::Ar { arabic } else { latin };
        let lines = texts.iter().enumerate();
        let lines = lines
            .map(|(i, t)| line(t, 10, 10 + 30 * i as u32))
            .collect();
        let mut card = card(Ok(lines));
        let mut ui = ui(lang);
        let root = ui.root();
        card.build(&mut ui, root, 240.0).unwrap();
        let canvas = ultar_ui::snapshot::render(&mut ui).unwrap();
        if let Some(dir) = std::env::var_os("ULTAR_SHOTS") {
            let image = ultar_ui::snapshot::Image::from_canvas(&canvas);
            let path = std::path::Path::new(&dir).join(format!("textscan-card-{name}.png"));
            std::fs::write(&path, image.encode_png().unwrap()).unwrap();
        }
    }
}
