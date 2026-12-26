//! What the helper proposes by itself (board HelperSuggestion, OFFEN-PLAN 5.3b): one card with
//! "Do it" and "Not now" as a banner over the desktop, and in the calendar sheet; its buttons
//! and its cross tell the helper. `ULTAR_UPDATE_SNAPSHOTS=1` writes the reference pictures.

mod common;

use common::shots::*;
use common::*;
use ultar_bus::messages::agent_suggest::Suggestion;
use ultar_bus::{Text, TextArg};
use ultar_desktop::model::services::Call;
use ultar_desktop::model::suggest::{show, NOTE};
use ultar_desktop::model::Open;
use ultar_desktop::shell::{Effect, Outcome};
use ultar_desktop::view::{banners, wallpaper, Target};
use ultar_i18n::Lang;
use ultar_ui::geom::Size;
use ultar_ui::icon::IconId;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::{ButtonVariant, Label, Widget};

fn proposed(h: &mut Harness, id: u64) {
    let name = match h.look.lang {
        Lang::Ar => "العمل",
        Lang::De => "Arbeit",
        _ => "Work",
    };
    let text = Text::key("agent.suggest.start_usual");
    let text = text.with(TextArg::Verbatim(name.into()));
    show(&mut h.shell.d, Suggestion { id, text }, BOARD_MS);
}

#[test]
fn the_buttons_and_the_cross_tell_the_helper_and_the_card_goes() {
    for (id, target, yes) in [
        (1, Target::NoteAction(NOTE, 0), true),
        (2, Target::NoteAction(NOTE, 1), false),
        (3, Target::Dismiss(NOTE), false),
    ] {
        let mut h = Harness::new(Lang::De, ThemeKind::Light);
        proposed(&mut h, id);
        h.shell.d.open = Open::Calendar;
        h.apply(Outcome::surfaces());
        h.take();
        h.click_popup(target);
        let told = Effect::Service(Call::AnswerSuggestion(id, yes));
        assert_eq!(h.take(), [told]);
        assert!(!h.shell.d.notes.has(NOTE), "{id}: it is gone");
    }
}

/// Board HelperSuggestion: it comes from the assistant, with its sign; "Not now" is a quiet button.
#[test]
fn the_assistant_proposes_and_not_now_is_quiet() {
    let mut h = Harness::new(Lang::De, ThemeKind::Light);
    proposed(&mut h, 1);
    h.shell.d.open = Open::Calendar;
    h.apply(Outcome::surfaces());
    let ui = &h.popup.as_ref().unwrap().view.ui;
    let (mut signs, mut texts, mut buttons) = (Vec::new(), Vec::new(), Vec::new());
    let mut open = vec![ui.root()];
    while let Some(node) = open.pop() {
        match ui.widget(node) {
            Some(Widget::Icon(i)) => signs.push(i.icon),
            Some(Widget::Text(t)) => texts.push(t.label.clone()),
            Some(Widget::Button(b)) => buttons.push((b.label.clone(), b.variant)),
            _ => {}
        }
        open.extend(ui.children(node).iter().rev());
    }
    assert!(signs.contains(&IconId::Spark) && !signs.contains(&IconId::Mark));
    assert!(texts.contains(&Label::key("desk.note.app.helper")));
    for (key, variant) in [
        ("desk.helper.suggestion.yes", ButtonVariant::Primary),
        ("desk.helper.suggestion.no", ButtonVariant::Quiet),
    ] {
        assert!(buttons.contains(&(Label::key(key), variant)), "{key}");
    }
}

#[test]
fn the_card_over_the_desktop_looks_as_its_references() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        let mut h = Harness::new(lang, theme);
        proposed(&mut h, 1);
        let mut screen = blank_of(theme, SCREEN);
        let shape = ultar_desktop::model::Shape::default();
        let tr = &h.shell.tr;
        let mut ground = wallpaper::build(&h.shell.d, h.look, SCREEN, shape, tr).unwrap();
        over(&mut screen, &mut ground, SCREEN, (0, 0));
        let top = (SCREEN.h - 56.0) as i32;
        let now = (BOARD_MS, 0);
        let card = banners::build(&h.shell.d, now, h.look, SCREEN, tr).unwrap();
        let (mut card, place) = card.expect("the banner");
        let at = (place.offset.0, top + place.offset.1);
        let bar = Size::new(SCREEN.w, 56.0);
        over(&mut screen, &mut card, place.surface, at);
        over(&mut screen, &mut h.bar, bar, (0, top));
        check("helper-suggestion", lang, theme, &screen, &mut problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
