//! The spelling check (F7) through the window's own path: the unknown word is selected and
//! asked about, a suggestion replaces it in one undo step, "Ignore" lets it stand in this
//! document, and the end is said.

mod common;

use common::*;
use spellbook::Dictionary;
use ultar_editor::app::Editor;
use ultar_office::spell::Speller;
use ultar_ui::event::Key;

const AFF: &str = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwzESIANRTOLCDUGMPHBYFVKWZ\n";
const DIC: &str = "4\nhello\nworld\nthe\ncat\n";

fn with_text(tag: &str, text: &str) -> Editor {
    let a = areas(tag);
    std::fs::write(a.join("documents/t.txt"), text).unwrap();
    let mut e = editor(Some("files://documents/t.txt"), &a);
    let english = Dictionary::new(AFF, DIC).unwrap();
    e.set_speller(Speller::with(None, vec![english]));
    e
}

#[test]
fn f7_asks_about_the_unknown_word_and_a_suggestion_replaces_it() {
    let mut e = with_text("spell", "hello wrold the cta");
    key(&mut e, Key::F(7), false);
    assert!(asking(&e));
    assert_eq!(e.doc.buffer.selected_text(), "wrold");
    assert!(shown(&mut e).contains("world"), "{}", shown(&mut e));
    let id =
        e.ui.a11y_tree()
            .into_iter()
            .find(|n| {
                n.name.as_ref().is_some_and(|l| {
                    l.resolve(e.ui.translator()).contains("world")
                        && !l.resolve(e.ui.translator()).contains(':')
                })
            })
            .map(|n| n.id)
            .unwrap();
    click_node(&mut e, id);
    assert_eq!(e.doc.buffer.text, "hello world the cta");
    // the next unknown word is asked about at once
    assert_eq!(e.doc.buffer.selected_text(), "cta");
    click(&mut e, "editor.spell.ignore");
    assert!(!asking(&e), "nothing unknown is left");
    let done = said(&e, "editor.spell.done");
    assert!(shown(&mut e).contains(&done), "{}", shown(&mut e));
    key(&mut e, Key::Char('z'), true);
    assert_eq!(e.doc.buffer.text, "hello wrold the cta", "one undo step");
}

#[test]
fn the_tool_bar_button_opens_it_skip_goes_on_and_close_ends_the_question() {
    let mut e = with_text("spell-skip", "xqz hello zzq");
    click(&mut e, "editor.spell");
    assert_eq!(e.doc.buffer.selected_text(), "xqz");
    click(&mut e, "editor.spell.skip");
    assert_eq!(e.doc.buffer.selected_text(), "zzq");
    click(&mut e, "editor.close");
    assert!(!asking(&e));
    assert_eq!(e.doc.buffer.text, "xqz hello zzq", "nothing changed");
}
