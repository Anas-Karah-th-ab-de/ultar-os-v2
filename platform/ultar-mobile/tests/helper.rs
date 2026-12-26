//! The helper on the phone (boards CompactHelper, HelperSuggestion, OFFEN-PLAN 5.4 and 5.3b): the
//! way to its page from the home screen, asking with one's own words, each step and the answer,
//! "Stop", what it proposes by itself, and the page of a helper that does not run. The pictures
//! of the built page go to `$ULTAR_MOBILE_OUT`.

mod common;

use common::*;
use ultar_bus::messages::agent::{AgentState, Answer, Area, Brain, Progress, Step, StepOutcome};
use ultar_bus::messages::agent_suggest::Suggestion;
use ultar_bus::{Text, TextArg};
use ultar_mobile::click::Click;
use ultar_mobile::model::apps::ASSISTANT;
use ultar_mobile::model::helper::propose;
use ultar_mobile::model::quick::Toggle;
use ultar_mobile::model::{Mobile, Screen};
use ultar_mobile::{Effect, MobileApp};
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

/// A phone whose helper runs with a model of its own and may act; no app "assistant".
fn phone() -> Mobile {
    let mut m = sample(false);
    m.launcher.apps.retain(|a| a.id != ASSISTANT);
    m.status.helper.state = Some(AgentState {
        brain: Brain::Local,
        ..AgentState::default()
    });
    m.status.helper.acts = Some(true);
    m
}

fn says(words: &str) -> Text {
    Text::key("agent.says").with(TextArg::Verbatim(words.into()))
}

/// Everything the screen says, as a screen reader hears it.
fn said(a: &mut MobileApp) -> String {
    let tree = a.ui().a11y_tree();
    let tr = a.ui().translator().clone();
    let all: Vec<String> = tree.iter().map(|n| n.describe(&tr)).collect();
    all.join("\n").replace(['\u{2068}', '\u{2069}'], "")
}

/// The page says each of `parts` and never `not`.
fn shows(a: &mut MobileApp, parts: &[&str], not: &str) {
    let shown = said(a);
    assert!(parts.iter().all(|p| shown.contains(p)), "{shown}");
    assert!(!shown.contains(not), "{shown}");
}

fn typed(a: &mut MobileApp, words: &str) {
    let field = a.built().ask.expect("the field");
    a.ui().focus(field).unwrap();
    for c in words.chars() {
        press(a, Key::Char(c));
    }
}

fn press(a: &mut MobileApp, key: Key) -> Vec<Effect> {
    let modifiers = Modifiers::NONE;
    a.handle(Event::Key { key, modifiers }).unwrap()
}

#[test]
fn the_button_beside_the_search_opens_the_page_only_where_there_is_a_helper() {
    let mut none = phone();
    none.status.helper.state = None;
    let a = app(Lang::En, ThemeKind::Dark, none);
    assert!(
        a.built().node(&Click::Helper).is_none(),
        "nothing answers here"
    );
    let mut a = app(Lang::En, ThemeKind::Dark, phone());
    assert_eq!(tap(&mut a, &Click::Helper), vec![]);
    assert_eq!(a.model.screen, Screen::Helper);
    // the page has the bars around it, and back leads home
    assert!(a.built().node(&Click::Home).is_some());
    tap(&mut a, &Click::Back);
    assert_eq!(a.model.screen, Screen::Home);
}

#[test]
fn asking_shows_the_steps_the_waiting_and_the_answer_from_the_top_down() {
    let mut m = phone();
    m.go(Screen::Helper);
    let mut a = app(Lang::En, ThemeKind::Dark, m);
    // an example only fills the field: the person sends it
    assert_eq!(tap(&mut a, &Click::HelperExample(1)), vec![]);
    assert_eq!(a.model.status.helper.query, "How full is the battery?");
    let ask = Effect::AskHelper("How full is the battery?".into());
    assert_eq!(tap(&mut a, &Click::HelperSend), vec![ask]);
    assert!(said(&mut a).contains("is thinking"), "{}", said(&mut a));
    // one request at a time: "Stop" stands in the place of "Send"
    assert!(a.built().node(&Click::HelperSend).is_none());
    let step = Step {
        detail: "files".into(),
        ..Step::new("open_app", StepOutcome::Done, Area::Apps)
    };
    let talk = &mut a.model.status.helper.talk;
    talk.progress(Progress::Step(step.clone()));
    talk.progress(Progress::Waiting("send_text".into()));
    a.rebuild().unwrap();
    let parts = ["Files", "asking you now in its own window"];
    shows(&mut a, &parts, "org.ultar");
    dump(&mut a, "helper-waiting-en-dark");
    let answer = Answer {
        text: says("## Battery\nIt is **87 %** full."),
        steps: vec![step],
        ..Answer::default()
    };
    assert!(a
        .model
        .status
        .helper
        .answered("How full is the battery?", Some(answer)));
    a.rebuild().unwrap();
    shows(&mut a, &["It is 87 % full."], "**");
    // typed with the keyboard, sent with Enter; the newest request stands last
    typed(&mut a, "mute");
    assert_eq!(a.model.status.helper.query, "mute");
    let sent = press(&mut a, Key::Enter);
    assert_eq!(sent, vec![Effect::AskHelper("mute".into())]);
    let shown = said(&mut a);
    assert!(shown.find("How full is") < shown.find("mute"), "{shown}");
    // stopping ends the waiting here and the work of the helper there
    assert_eq!(tap(&mut a, &Click::HelperStop), vec![Effect::StopHelper]);
    shows(&mut a, &["What was already done stays done"], "**");
    assert!(
        !a.model
            .status
            .helper
            .answered("mute", Some(Answer::default())),
        "too late"
    );
    dump(&mut a, "helper-talk-en-dark");
}

/// Board CompactHelper: the conversation from the top down, the field below it at the lower edge.
/// A long one shows its end, and with the keyboard on the screen – the page is lower then – both
/// the last answer and the field stay in sight. A setting is told in words, not by its key.
#[test]
fn the_field_stands_below_the_conversation_and_both_stay_in_sight() {
    let mut m = phone();
    for n in 1..=9 {
        let asked = format!("request {n}");
        m.status.helper.typed(&asked);
        m.status.helper.send();
        let light = Step {
            detail: "appearance.theme · light".into(),
            ..Step::new("setting_set", StepOutcome::Done, Area::Settings)
        };
        let answer = Answer {
            text: says(&format!("answer {n}")),
            steps: vec![light],
            ..Answer::default()
        };
        assert!(m.status.helper.answered(&asked, Some(answer)));
    }
    m.go(Screen::Helper);
    let mut a = app(Lang::En, ThemeKind::Dark, m);
    let parts = ["request 9", "Set Theme to “Light”"];
    shows(&mut a, &parts, "appearance.theme");
    dump(&mut a, "helper-long-en-dark");
    let mut whole = a.ui().size();
    for keyboard in [0.0, 300.0] {
        whole.h -= keyboard;
        a.ui().set_size(whole).unwrap();
        a.ui().layout();
        let field = a.built().ask.unwrap();
        let field = a.ui().rect(field).unwrap();
        assert!(field.bottom() <= whole.h, "{keyboard}: {field:?}");
        let tr = a.ui().translator().clone();
        let tree = a.ui().a11y_tree();
        let at = |words: &str| {
            let node = tree.iter().find(|n| n.describe(&tr).contains(words));
            node.map(|n| n.rect).unwrap()
        };
        let last = at("answer 9");
        assert!(
            last.bottom() <= field.y && last.y > 0.0,
            "{keyboard}: {last:?}"
        );
        assert!(at("answer 8").bottom() <= last.y, "from the top down");
        assert!(at("request 1").y < 0.0, "long gone by");
    }
    dump(&mut a, "helper-long-keyboard-en-dark");
}

#[test]
fn a_proposal_is_a_notice_at_home_and_is_answered_once() {
    let card = Suggestion {
        id: 7,
        text: Text::key("agent.suggest.open_app").with(TextArg::Verbatim("files".into())),
    };
    let mut m = phone();
    propose(&mut m, card.clone());
    let mut a = app(Lang::En, ThemeKind::Light, m.clone());
    dump(&mut a, "helper-proposal-en-light");
    let shown = said(&mut a);
    assert!(
        shown.contains("Files") && shown.contains("Not now"),
        "{shown}"
    );
    let yes = tap(&mut a, &Click::HelperProposal(7, true));
    assert_eq!(yes, vec![Effect::AnswerProposal(7, true)]);
    assert!(
        a.built().node(&Click::HelperProposal(7, true)).is_none(),
        "gone"
    );
    // on its page it stands above the field, and in the quiet only there
    m.quick.set(Toggle::Dnd, true);
    let a = app(Lang::En, ThemeKind::Light, m.clone());
    assert!(a.built().node(&Click::HelperProposal(7, false)).is_none());
    m.go(Screen::Helper);
    let mut a = app(Lang::En, ThemeKind::Light, m);
    let no = tap(&mut a, &Click::HelperProposal(7, false));
    assert_eq!(no, vec![Effect::AnswerProposal(7, false)]);
}

#[test]
fn a_helper_that_does_not_run_or_only_explains_says_so() {
    let mut m = phone();
    m.status.helper.state = None;
    m.go(Screen::Helper);
    let mut a = app(Lang::De, ThemeKind::Dark, m);
    assert!(a.built().ask.is_none(), "no field nobody would answer");
    assert!(said(&mut a).contains("Der Assistent ist aus"));
    let open = tap(&mut a, &Click::HelperSettings);
    assert_eq!(open, vec![Effect::Settings(Some("assistant"))]);
    let mut m = phone();
    m.status.helper.acts = None;
    m.status.helper.incognito = true;
    m.go(Screen::Helper);
    let mut a = app(Lang::De, ThemeKind::Dark, m);
    let shown = said(&mut a);
    assert!(
        shown.contains("erklärt nur") && shown.contains("Inkognito"),
        "{shown}"
    );
}

/// The page in every language and both themes: nothing untranslated, nothing beside the screen.
#[test]
fn the_page_fits_the_phone_in_every_language() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        for theme in [ThemeKind::Dark, ThemeKind::Light] {
            let mut m = phone();
            m.status.helper.typed("Wo ist meine Rechnung?");
            m.status.helper.send();
            let mut steps = Vec::new();
            for (area, outcome) in [
                (Area::Documents, StepOutcome::Failed),
                (Area::Notifications, StepOutcome::NotConfirmed),
                (Area::Devices, StepOutcome::NotAllowed),
            ] {
                steps.push(Step {
                    detail: "files://documents/a rather long name of a file.pdf".into(),
                    ..Step::new("x", outcome, area)
                });
            }
            let text = says("Sie liegt unter Dokumente.\n- eins\n- zwei");
            let answer = Answer {
                text,
                steps,
                ..Answer::default()
            };
            m.status
                .helper
                .answered("Wo ist meine Rechnung?", Some(answer));
            m.go(Screen::Helper);
            let mut a = app(lang, theme, m);
            let name = format!("helper-{lang:?}-{theme:?}").to_lowercase();
            dump(&mut a, &name);
            assert!(
                !said(&mut a).contains("mobile."),
                "{name}: {}",
                said(&mut a)
            );
            let (width, tree) = (a.ui().size().w, a.ui().a11y_tree());
            for node in tree {
                let r = node.rect;
                assert!(r.x >= -0.5 && r.right() <= width + 0.5, "{name}: {r:?}");
            }
            let back = a.built().node(&Click::Back).unwrap();
            let x = a.ui().rect(back).unwrap().center().x;
            assert_eq!(
                x > width / 2.0,
                lang == Lang::Ar,
                "{name}: the side of Back"
            );
        }
    }
}

/// The field gives its text on every letter, without the page being built again under it.
#[test]
fn typing_keeps_the_page_and_the_field() {
    let mut m = phone();
    m.go(Screen::Helper);
    let mut a = app(Lang::En, ThemeKind::Dark, m);
    let before = a.built().ask;
    typed(&mut a, "hey");
    assert_eq!((a.built().ask, a.ui().focused()), (before, before));
    let node = before.unwrap();
    assert_eq!(a.ui().text(node).unwrap(), "hey");
}
