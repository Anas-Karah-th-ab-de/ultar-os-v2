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
fn asking_shows_the_steps_the_waiting_and_the_answer_newest_first() {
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
    let shown = said(&mut a);
    assert!(
        shown.contains("Files") && !shown.contains("org.ultar"),
        "{shown}"
    );
    assert!(
        shown.contains("asking you now in its own window"),
        "{shown}"
    );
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
    let shown = said(&mut a);
    assert!(
        shown.contains("It is 87 % full.") && !shown.contains("**"),
        "{shown}"
    );
    // typed with the keyboard, sent with Enter; the newest request stands first
    typed(&mut a, "mute");
    assert_eq!(a.model.status.helper.query, "mute");
    let sent = press(&mut a, Key::Enter);
    assert_eq!(sent, vec![Effect::AskHelper("mute".into())]);
    let shown = said(&mut a);
    assert!(shown.find("mute") < shown.find("How full is"), "{shown}");
    // stopping ends the waiting here and the work of the helper there
    assert_eq!(tap(&mut a, &Click::HelperStop), vec![Effect::StopHelper]);
    let shown = said(&mut a);
    assert!(
        shown.contains("What was already done stays done"),
        "{shown}"
    );
    assert!(
        !a.model
            .status
            .helper
            .answered("mute", Some(Answer::default())),
        "too late"
    );
    dump(&mut a, "helper-talk-en-dark");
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
    let yes = tap(&mut a, &Click::HelperProposal(true));
    assert_eq!(yes, vec![Effect::AnswerProposal(7, true)]);
    assert!(
        a.built().node(&Click::HelperProposal(true)).is_none(),
        "gone"
    );
    // on its page it stands under the field, and in the quiet only there
    m.quick.set(Toggle::Dnd, true);
    let a = app(Lang::En, ThemeKind::Light, m.clone());
    assert!(a.built().node(&Click::HelperProposal(false)).is_none());
    m.go(Screen::Helper);
    let mut a = app(Lang::En, ThemeKind::Light, m);
    let no = tap(&mut a, &Click::HelperProposal(false));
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
