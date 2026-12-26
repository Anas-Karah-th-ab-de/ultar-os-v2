//! The question in the window: the word, the text around it, the suggestions, and what each
//! button, Enter and Escape answer – in Arabic, German and English.
#![allow(clippy::unwrap_used)]

use spellbook::Dictionary;
use ultar_i18n::{Lang, Translator};
use ultar_office::spell::Speller;
use ultar_spelling::{Answer, Place, Spelling, Step};
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::geom::Point;
use ultar_ui::paint::{PaintEnv, TextSpec};
use ultar_ui::text::{isolate, Overflow};
use ultar_ui::tokens::{InputMode, ThemeKind, TypeSize};
use ultar_ui::ui::Ui;
use ultar_ui::widgets::{Label, Text};
use ultar_ui::Size;

const AFF: &str = "SET UTF-8\nTRY esianrtolcdugmphbyfvkwzESIANRTOLCDUGMPHBYFVKWZ\n";
const DIC: &str = "3\nhello\nworld\nthe\n";

fn asked(text: &str) -> Spelling {
    let mut check = Spelling::default();
    let english = Dictionary::new(AFF, DIC).unwrap();
    check.set_speller(Speller::with(None, vec![english]));
    let step = check.start(text, Place::default());
    assert!(matches!(step, Step::Ask(_)), "{step:?}");
    check
}

fn window(lang: Lang) -> Ui {
    let mut tr = Translator::new(lang);
    ultar_spelling::i18n::add_to(&mut tr);
    let env = PaintEnv::new(lang, ThemeKind::Light);
    Ui::new(env, InputMode::Pointer, Size::new(520.0, 460.0), tr).unwrap()
}

fn shown(ui: &mut Ui) -> String {
    let nodes = ui.a11y_tree();
    let names = nodes.iter().filter_map(|n| n.name.as_ref());
    let names: Vec<_> = names.map(|l| l.resolve(ui.translator())).collect();
    names.join("|")
}

fn answer(ui: &mut Ui, check: &Spelling, events: &[Event]) -> Option<Answer> {
    ui.layout();
    let actions = events.iter().flat_map(|e| ui.handle(e.clone()).actions);
    let actions: Vec<_> = actions.collect();
    actions.iter().find_map(|a| check.answer(a))
}

fn click(ui: &mut Ui, check: &Spelling, wanted: Answer) {
    ui.layout();
    let r = ui.rect(check.node(&wanted).unwrap()).unwrap();
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let button = PointerButton::Primary;
    let events = [
        Event::PointerDown { pos, button },
        Event::PointerUp { pos, button },
    ];
    assert_eq!(answer(ui, check, &events), Some(wanted));
}

fn press(ui: &mut Ui, check: &Spelling, key: Key) -> Option<Answer> {
    let modifiers = Modifiers::NONE;
    answer(ui, check, &[Event::Key { key, modifiers }])
}

#[test]
fn it_says_the_word_and_every_button_answers() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let mut check = asked("the wrold hello");
        let mut ui = window(lang);
        let cell = Label::data("B5");
        check.ask(&mut ui, Some(cell)).unwrap();
        let said = shown(&mut ui);
        for part in ["wrold", "the wrold hello", "world", "B5"] {
            assert!(said.contains(part), "{part} in {said}");
        }
        assert!(!said.contains("spell."), "a key without a text: {said}");
        let world = Answer::Take("world".into());
        for wanted in [world, Answer::Ignore, Answer::Skip, Answer::Close] {
            click(&mut ui, &check, wanted);
        }
    }
}

#[test]
fn enter_skips_and_escape_closes() {
    let mut check = asked("wrold");
    let mut ui = window(Lang::De);
    check.ask(&mut ui, None).unwrap();
    assert_eq!(press(&mut ui, &check, Key::Enter), Some(Answer::Skip));
    let mut ui = window(Lang::De);
    check.ask(&mut ui, None).unwrap();
    assert_eq!(press(&mut ui, &check, Key::Escape), Some(Answer::Close));
}

#[test]
fn without_a_suggestion_it_says_so() {
    let mut check = asked("qqqqqqqqqqqq");
    let mut ui = window(Lang::De);
    check.ask(&mut ui, None).unwrap();
    let said = shown(&mut ui);
    assert!(said.contains("Kein Vorschlag"), "{said}");
}

/// How wide the line `text` is as the window draws it.
fn drawn(ui: &mut Ui, text: &str) -> f32 {
    let (_, seen) = ultar_ui::audit::record(|| ultar_ui::snapshot::render(ui).unwrap());
    let line = seen.texts.iter().find(|t| t.text == isolate(text));
    line.unwrap_or_else(|| panic!("{text}: {seen:?}")).lines[0].w
}

/// Board SheetSpell: in the text around it the word stands out in semibold.
#[test]
fn the_word_stands_out_in_the_text_around_it() {
    let text = "the wrold hello";
    let mut check = asked(text);
    let mut ui = window(Lang::En);
    check.ask(&mut ui, None).unwrap();
    let mut plain = window(Lang::En);
    let spec = TextSpec::new(TypeSize::S15).overflow(Overflow::Wrap);
    let root = plain.root();
    let same = Text::new(Label::data(text)).spec(spec);
    plain.add(root, same).unwrap();
    let mut heavy = window(Lang::En);
    let root = heavy.root();
    // (behind the mark that keeps the direction of the text: three bytes)
    let same = Text::new(Label::data(text)).spec(spec.strong(7, 12));
    heavy.add(root, same).unwrap();
    let shown = drawn(&mut ui, text);
    assert!(shown > drawn(&mut plain, text));
    assert_eq!(shown, drawn(&mut heavy, text));
}
