//! The spelling check (F7) through the window's own path: paragraphs and table cells once round
//! from the caret on; the word is selected, a suggestion replaces it with its look in one undo
//! step, and the question answers in every layout class.

mod common;

use common::*;
use spellbook::Dictionary;
use ultar_doc::commands::Cmd;
use ultar_doc::dialogs::Ask;
use ultar_doc::state::{Cursor, Doc};
use ultar_doc::App;
use ultar_i18n::Lang;
use ultar_office::doc::{Block, Document, Para, Picture, Run};
use ultar_office::spell::Speller;
use ultar_spelling::Answer;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

const AFF: &str = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwzESIANRTOLCDUGMPHBYFVKWZ\n";
const DIC: &str = "5\nhello\nworld\nthe\ncat\nsits\n";
const WIDE: (f32, f32) = (1280.0, 800.0);

fn run(text: &str, bold: bool) -> Run {
    Run {
        text: text.to_owned(),
        bold,
        ..Run::default()
    }
}

fn para(runs: Vec<Run>) -> Block {
    Block::Para(Para {
        runs,
        ..Para::default()
    })
}

fn picture() -> Picture {
    Picture {
        bytes: Vec::new(),
        name: "p.png".to_owned(),
        width_pt: Some(40.0),
        height_pt: Some(40.0),
    }
}

/// "hello **wrold** the", a table with "wrold" and "xqz" in it, a picture, "zzq cat".
fn document() -> Document {
    let mut d = Document::from_text("");
    let first = para(vec![
        run("hello ", false),
        run("wrold", true),
        run(" the", false),
    ]);
    let table = [["cat", "wrold"], ["sits", "xqz"]];
    let row = |r: &[&str; 2]| r.iter().map(|c| (*c).to_owned()).collect();
    d.blocks = vec![
        first,
        Block::Table(table.iter().map(row).collect()),
        Block::Picture(picture()),
        para(vec![run("zzq cat", false)]),
    ];
    d
}

fn window(tag: &str, doc: Document, size: (f32, f32)) -> App {
    let a = areas(tag);
    let mut app = app_with(
        &a,
        Doc::from_document(doc),
        Lang::En,
        ThemeKind::Light,
        size,
    );
    let english = Dictionary::new(AFF, DIC).unwrap();
    app.set_speller(Speller::with(None, vec![english]));
    app
}

fn asked(app: &App) -> Option<(String, usize)> {
    assert_eq!(
        app.ask == Some(Ask::Spell),
        app.spelling().asked().is_some()
    );
    let selected = app.doc.selected_text();
    let asked = app.spelling().asked()?;
    assert_eq!(selected, asked.word, "the word is selected");
    Some((selected, app.doc.cursor.block))
}

fn answer(app: &mut App, answer: &Answer) {
    let node = app.spelling().node(answer).unwrap();
    click(app, node);
}

fn said(app: &App) -> String {
    let message = app.message.as_ref();
    message.map_or(String::new(), |m| {
        m.resolve(app.ui.translator()).into_owned()
    })
}

#[test]
fn f7_goes_once_round_text_and_table_cells_and_a_suggestion_keeps_the_look() {
    let mut app = window("spell", document(), WIDE);
    press(&mut app, Key::F(7));
    assert_eq!(asked(&app), Some(("wrold".into(), 0)));
    answer(&mut app, &Answer::Take("world".into()));
    assert_eq!(text(&app, 0), "hello world the");
    let Block::Para(p) = &app.doc.document.blocks[0] else {
        panic!("a paragraph");
    };
    let look: Vec<(&str, bool)> = p.runs.iter().map(|r| (r.text.as_str(), r.bold)).collect();
    assert_eq!(look, [("hello ", false), ("world", true), (" the", false)]);
    // on into the table, cell by cell
    assert_eq!(asked(&app), Some(("wrold".into(), 1)));
    answer(&mut app, &Answer::Take("world".into()));
    assert_eq!(first_table(&app)[0], ["cat", "world"]);
    assert_eq!(asked(&app), Some(("xqz".into(), 1)));
    answer(&mut app, &Answer::Skip);
    assert_eq!(asked(&app), Some(("zzq".into(), 3)), "past the picture");
    answer(&mut app, &Answer::Skip);
    assert_eq!(app.ask, None, "nothing unknown is left");
    assert_eq!(said(&app), "Spelling check finished");
    assert!(app.doc.dirty());
    chord(&mut app, 'z');
    assert_eq!(first_table(&app)[0], ["cat", "wrold"], "one step");
    assert_eq!(text(&app, 0), "hello world the");
    chord(&mut app, 'z');
    assert_eq!(text(&app, 0), "hello wrold the");
}

#[test]
fn it_starts_at_the_caret_and_comes_back_to_the_words_before_it() {
    let mut app = window("spell-from", document(), WIDE);
    let at = Cursor {
        block: 3,
        cell: None,
        ch: 5,
    };
    app.doc.set_pos(at, false);
    press_cmd(&mut app, Cmd::Spell);
    assert_eq!(asked(&app), Some(("wrold".into(), 0)), "round the end");
    answer(&mut app, &Answer::Ignore);
    assert_eq!(
        asked(&app),
        Some(("xqz".into(), 1)),
        "ignored in the table too"
    );
    answer(&mut app, &Answer::Skip);
    assert_eq!(asked(&app), Some(("zzq".into(), 3)));
    answer(&mut app, &Answer::Close);
    assert_eq!(app.ask, None);
    assert!(!app.doc.dirty(), "nothing was changed");
    // the picture itself is no text: the check goes on behind it
    let picture = Cursor { block: 2, ..at };
    app.doc.set_pos(picture, false);
    press(&mut app, Key::F(7));
    assert_eq!(asked(&app), Some(("zzq".into(), 3)));
    press(&mut app, Key::Escape);
    assert_eq!(app.ask, None, "Escape closes");
}

#[test]
fn a_phone_finds_it_under_more_and_says_when_there_is_no_dictionary() {
    let mut app = window("spell-phone", document(), (360.0, 640.0));
    assert!(app.command_node(Cmd::Spell).is_none());
    press_cmd(&mut app, Cmd::More);
    let spell = ultar_doc::dialogs::Pick::Command(Cmd::Spell);
    let node = app.nodes.picks.iter().find(|(_, p)| *p == spell).unwrap().0;
    app.ui.scroll_into_view(node).unwrap();
    click(&mut app, node);
    assert_eq!(asked(&app), Some(("wrold".into(), 0)));
    for button in [Answer::Close, Answer::Ignore, Answer::Skip] {
        let node = app.spelling().node(&button).unwrap();
        app.ui.layout();
        let r = app.ui.rect(node).unwrap();
        assert!(r.x >= 0.0 && r.x + r.w <= 360.0, "{button:?} lies outside");
    }
    // (the system's dictionaries lie on a device only)
    let mut app = common::app(&areas("spell-none"));
    press(&mut app, Key::F(7));
    assert_eq!(app.ask, None);
    assert_eq!(said(&app), "No dictionaries installed");
}
