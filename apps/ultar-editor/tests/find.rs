//! Find and replace (Ctrl+F, Ctrl+H, the "Find" button) and the "Open" button of the tool bar
//! (11.2), through the window's own path: keys into the question's fields, clicks on its
//! buttons. Arabic is found without vowel marks and letter forms.

mod common;

use common::*;
use ultar_editor::app::Out;
use ultar_ui::event::{Key, Modifiers};

fn with_text(tag: &str, text: &str) -> ultar_editor::app::Editor {
    let a = areas(tag);
    std::fs::write(a.join("documents/t.txt"), text).unwrap();
    editor(Some("files://documents/t.txt"), &a)
}

fn selected(e: &ultar_editor::app::Editor) -> String {
    e.doc.buffer.selected_text()
}

#[test]
fn ctrl_f_finds_arabic_and_next_previous_replace_and_replace_all_work() {
    let mut e = with_text("find", "قطة وقطه وقِطّة\nend");
    key(&mut e, Key::Char('f'), true);
    assert!(asking(&e));
    assert!(!e.text_focused(), "the find field has the keyboard");
    // typed into the field: the hits are counted while typing
    type_text(&mut e, "قطة");
    let count = said_n(&e, "editor.find.count", 3);
    assert!(shown(&mut e).contains(&count), "{}", shown(&mut e));
    assert_eq!(
        e.doc.buffer.text, "قطة وقطه وقِطّة\nend",
        "typing went into the field"
    );
    click(&mut e, "editor.find.next");
    assert_eq!(selected(&e), "قطة");
    click(&mut e, "editor.find.next");
    assert_eq!(selected(&e), "قطه", "teh marbuta and heh are one letter");
    click(&mut e, "editor.find.next");
    assert_eq!(selected(&e), "قِطّة", "vowel marks are skipped");
    click(&mut e, "editor.find.next");
    assert_eq!(selected(&e), "قطة", "after the last the first");
    click(&mut e, "editor.find.prev");
    assert_eq!(selected(&e), "قِطّة", "before the first the last");
    // the replacement: one, then all
    click(&mut e, "editor.replace.field");
    type_text(&mut e, "هرة");
    click(&mut e, "editor.find.replace");
    assert_eq!(e.doc.buffer.text, "قطة وقطه وهرة\nend");
    assert!(e.doc.dirty());
    click(&mut e, "editor.find.replace_all");
    assert_eq!(e.doc.buffer.text, "هرة وهرة وهرة\nend");
    let done = said_n(&e, "editor.find.replaced", 2);
    assert!(shown(&mut e).contains(&done), "{}", shown(&mut e));
    click(&mut e, "editor.close");
    assert!(!asking(&e));
    assert!(e.text_focused());
    // "replace all" is one undo step
    key(&mut e, Key::Char('z'), true);
    assert_eq!(e.doc.buffer.text, "قطة وقطه وهرة\nend");
}

#[test]
fn ctrl_h_starts_in_the_replacement_and_case_counts_only_when_asked() {
    let mut e = with_text("case", "Apfel apfel APFEL");
    // the selection is what is searched for
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    for _ in 0..5 {
        key_with(&mut e, Key::ArrowRight, shift);
    }
    assert_eq!(selected(&e), "Apfel");
    key(&mut e, Key::Char('h'), true);
    assert!(asking(&e));
    let replace = node(&mut e, "editor.replace.field");
    assert_eq!(
        e.ui.focused(),
        Some(replace),
        "Ctrl+H: the replacement first"
    );
    let find = node(&mut e, "editor.find.field");
    assert_eq!(e.ui.text(find).unwrap(), "Apfel");
    let three = said_n(&e, "editor.find.count", 3);
    assert!(shown(&mut e).contains(&three), "{}", shown(&mut e));
    click(&mut e, "editor.find.case");
    let one = said_n(&e, "editor.find.count", 1);
    assert!(shown(&mut e).contains(&one), "{}", shown(&mut e));
    click(&mut e, "editor.replace.field");
    type_text(&mut e, "Birne");
    click(&mut e, "editor.find.replace_all");
    assert_eq!(e.doc.buffer.text, "Birne apfel APFEL");
    // Escape closes the question
    key(&mut e, Key::Escape, false);
    assert!(!asking(&e));
    assert!(e.text_focused());
}

#[test]
fn the_open_and_find_buttons_work_without_a_keyboard() {
    let a = areas("buttons");
    let mut e = editor(None, &a);
    click(&mut e, "editor.open");
    assert!(e.take_out().contains(&Out::PickOpen), "the picker is asked");
    // with unsaved changes "Open" asks about them first, as Ctrl+O does
    type_text(&mut e, "نص");
    click(&mut e, "editor.open");
    assert!(asking(&e));
    assert!(!e.take_out().contains(&Out::PickOpen));
    click(&mut e, "editor.ask.discard");
    assert!(e.take_out().contains(&Out::PickOpen));
    // "Find" opens find and replace
    click(&mut e, "editor.find");
    assert!(asking(&e));
    type_text(&mut e, "ن");
    key(&mut e, Key::Enter, false);
    assert_eq!(
        e.doc.buffer.selected_text(),
        "ن",
        "Enter in the field finds the next"
    );
}

#[test]
fn a_regular_expression_is_searched_when_ticked_and_a_wrong_one_is_said() {
    let mut e = with_text("regex", "x1 y22 z");
    key(&mut e, Key::Char('h'), true);
    click(&mut e, "editor.find.field");
    type_text(&mut e, r"([a-z])(\d+)");
    let none = said_n(&e, "editor.find.count", 0);
    assert!(shown(&mut e).contains(&none), "taken literally at first");
    click(&mut e, "editor.find.regex");
    let two = said_n(&e, "editor.find.count", 2);
    assert!(shown(&mut e).contains(&two), "{}", shown(&mut e));
    click(&mut e, "editor.replace.field");
    type_text(&mut e, "$2$1");
    click(&mut e, "editor.find.replace_all");
    assert_eq!(e.doc.buffer.text, "1x 22y z");
    click(&mut e, "editor.find.field");
    key(&mut e, Key::End, false);
    type_text(&mut e, "(");
    let wrong = said(&e, "editor.find.invalid");
    assert!(shown(&mut e).contains(&wrong), "{}", shown(&mut e));
}

#[test]
fn the_save_as_button_asks_for_a_place_as_its_key_does() {
    let mut e = with_text("saveas", "text");
    click(&mut e, "editor.save_as");
    assert!(e.take_out().contains(&Out::PickSave("t.txt".into())));
}
