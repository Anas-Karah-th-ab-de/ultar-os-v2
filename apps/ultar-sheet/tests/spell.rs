//! The spelling check (F7) in a workbook, through the window's own path: the cells with text once
//! round from the active cell on, sheet by sheet; the cell is shown, a suggestion replaces the
//! word in it in one undo step; formulas and numbers are left alone.

mod common;

use common::*;
use spellbook::Dictionary;
use ultar_i18n::Lang;
use ultar_office::sheet::{Sheet, Workbook};
use ultar_office::spell::Speller;
use ultar_sheet::app::SheetApp;
use ultar_sheet::ask::Ask;
use ultar_sheet::book::Book;
use ultar_sheet::cmd::Cmd;
use ultar_sheet::file::Format;
use ultar_spelling::Answer;
use ultar_ui::event::Key;
use ultar_ui::tokens::{InputMode, ThemeKind};

const AFF: &str = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwzESIANRTOLCDUGMPHBYFVKWZ\n";
const DIC: &str = "5\nhello\nworld\nthe\ncat\nsits\n";

fn book() -> Book {
    let mut one = Sheet::new("One");
    one.set(0, 0, "hello the wrold sits");
    one.set(0, 1, "12.5");
    one.set(1, 0, "=CONCAT(A1,\"xformx\")");
    one.set(2, 1, "xqz");
    let mut two = Sheet::new("Two");
    two.set(4, 2, "teh cat");
    let sheets = vec![one, two];
    let mut book = Book::of(Workbook { sheets }, None, Format::Xlsx);
    book.mark_saved();
    book
}

fn window(name: &str, size: (f32, f32)) -> SheetApp {
    let d = dirs(name);
    let (theme, mode) = (ThemeKind::Light, InputMode::Pointer);
    let mut app = app_with(&d, book(), Lang::De, theme, mode, size);
    let english = Dictionary::new(AFF, DIC).unwrap();
    app.set_speller(Speller::with(None, vec![english]));
    app
}

/// The word asked about and its cell (sheet, row, column).
fn asked(app: &SheetApp) -> Option<(&str, (usize, u32, u32))> {
    assert_eq!(
        app.question() == Some(&Ask::Spell),
        app.spelling().asked().is_some()
    );
    let word = &app.spelling().asked()?.word;
    let (r, c) = app.core.sel.active;
    Some((word, (app.core.book.active, r, c)))
}

fn answer(app: &mut SheetApp, answer: &Answer) {
    let node = app.spelling().node(answer).unwrap();
    click(app, node);
}

fn shown(app: &mut SheetApp) -> String {
    let nodes = app.ui.a11y_tree();
    let names = nodes.iter().filter_map(|n| n.name.as_ref());
    let names: Vec<_> = names.map(|l| l.resolve(app.ui.translator())).collect();
    // (without the marks that keep a name's own direction)
    names.join("|").replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn f7_goes_through_the_cells_with_text_and_a_suggestion_changes_one_word() {
    let mut app = window("spell", WIDE);
    plain(&mut app, Key::F(7));
    assert_eq!(asked(&app), Some(("wrold", (0, 0, 0))));
    let said = shown(&mut app);
    assert!(said.contains("One, Zelle A1"), "{said}");
    shot(&mut app, "spell-wide-de");
    answer(&mut app, &Answer::Take("world".into()));
    let raw = |app: &SheetApp, s: usize, r, c| app.core.book.wb.sheets[s].get(r, c).to_owned();
    assert_eq!(raw(&app, 0, 0, 0), "hello the world sits");
    // the formula is no text; the next cell, then the next sheet
    assert_eq!(asked(&app), Some(("xqz", (0, 2, 1))));
    answer(&mut app, &Answer::Skip);
    assert_eq!(asked(&app), Some(("teh", (1, 4, 2))));
    answer(&mut app, &Answer::Take("the".into()));
    assert_eq!(raw(&app, 1, 4, 2), "the cat");
    assert_eq!(app.question(), None);
    let said = shown(&mut app);
    assert!(said.contains("Rechtschreibprüfung beendet"), "{said}");
    assert_eq!(raw(&app, 0, 1, 0), "=CONCAT(A1,\"xformx\")");
    assert!(app.core.book.dirty());
    ctrl(&mut app, 'z');
    assert_eq!(raw(&app, 1, 4, 2), "teh cat", "one step");
    assert_eq!(raw(&app, 0, 0, 0), "hello the world sits");
}

#[test]
fn it_starts_at_the_active_cell_and_a_cell_being_typed_is_kept() {
    let mut app = window("spell-from", WIDE);
    app.core.sel.select(2, 0);
    type_text(&mut app, "hello xtwo");
    plain(&mut app, Key::F(7));
    assert_eq!(
        asked(&app),
        Some(("xtwo", (0, 2, 0))),
        "what was typed is in"
    );
    answer(&mut app, &Answer::Ignore);
    assert_eq!(asked(&app), Some(("xqz", (0, 2, 1))));
    answer(&mut app, &Answer::Skip);
    assert_eq!(asked(&app), Some(("teh", (1, 4, 2))));
    answer(&mut app, &Answer::Skip);
    assert_eq!(asked(&app), Some(("wrold", (0, 0, 0))), "round the end");
    answer(&mut app, &Answer::Close);
    assert_eq!(app.question(), None);
    type_text(&mut app, "x");
    plain(&mut app, Key::Enter);
    let typed = app.core.book.wb.sheets[0].get(0, 0);
    assert_eq!(typed, "x", "the grid has the keyboard again");
}

#[test]
fn a_phone_has_it_among_its_tools() {
    let mut app = window("spell-phone", COMPACT);
    button(&mut app, Cmd::Tools);
    let node = app.node_of(Cmd::Spell).unwrap();
    app.ui.scroll_into_view(node).unwrap();
    click(&mut app, node);
    assert_eq!(asked(&app), Some(("wrold", (0, 0, 0))));
    shot(&mut app, "spell-phone-de");
    for button in [Answer::Close, Answer::Ignore, Answer::Skip] {
        let node = app.spelling().node(&button).unwrap();
        let r = app.ui.rect(node).unwrap();
        assert!(
            r.x >= 0.0 && r.x + r.w <= COMPACT.0,
            "{button:?} is outside"
        );
    }
}
