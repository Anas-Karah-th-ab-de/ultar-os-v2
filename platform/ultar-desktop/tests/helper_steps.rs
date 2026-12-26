//! The helper's sheet step by step (UI plan §3.4, scenario S31): the request on top, a task
//! of five steps where every step shows its state, Stop that is always there and ends the
//! request at once, where the helper thinks (a paired device by name), the earlier requests
//! and the note while acting is off.

mod common;

use common::*;
use ultar_bus::messages::agent::{Area, AskMode, Brain, Progress, Step, StepOutcome, Why};
use ultar_desktop::model::services::Call;
use ultar_desktop::model::Open;
use ultar_desktop::shell::{Effect, Outcome};
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

const SUPER_H: u16 = 35;

fn shown(h: &Harness) -> String {
    let view = &h.popup.as_ref().expect("the sheet is open").view;
    let mut out = String::new();
    let mut stack = vec![view.ui.root()];
    while let Some(n) = stack.pop() {
        if let Some(w) = view.ui.widget(n) {
            out.push_str(&format!("{w:?}\n"));
        }
        stack.extend(view.ui.children(n).iter().rev());
    }
    out
}

fn disabled(h: &Harness, target: Target) -> bool {
    let view = &h.popup.as_ref().expect("the sheet is open").view;
    view.ui
        .is_disabled(view.node(&target).expect("on the sheet"))
}

fn open(lang: Lang, brain: Brain) -> Harness {
    let mut h = Harness::new(lang, ThemeKind::Dark);
    h.shell.d.overview.sources.helper = true;
    h.shell.d.overview.helper.brain = Some(brain);
    let out = h.shell.on_shell_key(SUPER_H);
    h.apply(out);
    assert_eq!(h.shell.d.open, Open::Helper);
    h
}

fn helper_calls(effects: &[Effect]) -> Vec<Call> {
    let service = |e: &Effect| match e {
        Effect::Service(call) => Some(call.clone()),
        _ => None,
    };
    effects.iter().filter_map(service).collect()
}

fn step(h: &mut Harness, tool: &str, outcome: StepOutcome) {
    let step = Step::new(tool, outcome, Area::Apps);
    assert!(h.shell.d.overview.helper.progress(Progress::Step(step)));
    h.apply(Outcome::surfaces());
}

/// Position of the first widget whose description contains `what`.
fn at(text: &str, what: &str) -> usize {
    text.find(what)
        .unwrap_or_else(|| panic!("{what} not shown"))
}

/// Five steps of every outcome arrive, then a step waits for the person: each is shown
/// with its state and, where it did not happen, why.
fn five_steps_and_a_wait(h: &mut Harness) {
    step(h, "list_apps", StepOutcome::Done);
    step(h, "open_app", StepOutcome::Done);
    step(h, "close_app", StepOutcome::NotConfirmed);
    step(h, "eject", StepOutcome::Failed);
    step(h, "power_off", StepOutcome::NotAllowed);
    h.shell
        .d
        .overview
        .helper
        .progress(Progress::Waiting("send_text".into()));
    h.apply(Outcome::surfaces());
    let live = shown(h);
    assert_eq!(live.matches("desk.helper.step.done").count(), 2);
    for wanted in [
        "desk.helper.step.unconfirmed",
        "desk.helper.why.unconfirmed",
        "desk.helper.step.failed",
        "desk.helper.why.failed",
        "desk.helper.step.refused",
        "desk.helper.why.refused",
        "desk.helper.step.waiting",
        "desk.helper.waiting",
        // the words of the message are the system dialog's; the sheet never shows a
        // placeholder of them
        "desk.helper.waiting.dialog",
    ] {
        assert!(live.contains(wanted), "{wanted}: {live}");
    }
    assert!(
        !live.contains("desk.helper.step.running"),
        "it waits, it does not run"
    );
}

/// G1, 26.12.2026: a letter that was not there, and the sheet said that the system had refused the
/// step or it went wrong.
#[test]
fn a_file_that_is_not_there_is_said_to_be_missing() {
    let mut h = open(Lang::Ar, Brain::Local);
    h.type_popup("read letter.docx");
    h.key_popup(Key::Enter);
    let look = Step::new("find_files", StepOutcome::Failed, Area::Documents);
    let gone = Step {
        why: Why::NoFile,
        ..look.clone()
    };
    for (step, says) in [(gone, "no_file"), (look, "failed")] {
        let helper = &mut h.shell.d.overview.helper;
        assert!(helper.progress(Progress::Step(step)));
        h.apply(Outcome::surfaces());
        assert!(shown(&h).contains(&format!("desk.helper.why.{says}")));
    }
}

#[test]
fn s31_five_steps_each_show_their_state_and_stop_ends_the_request_at_once() {
    let mut h = open(Lang::Ar, Brain::Local);
    let idle = shown(&h);
    assert!(
        at(&idle, "desk.helper.empty") < at(&idle, "desk.helper.field"),
        "the conversation reads down to the field"
    );
    assert!(
        disabled(&h, Target::HelperStop),
        "Stop is there, nothing to stop"
    );
    h.type_popup("tidy my desktop");
    h.key_popup(Key::Enter);
    let asked = Call::AskHelper("tidy my desktop".into(), AskMode::Auto);
    assert_eq!(helper_calls(&h.take()), [asked]);
    assert!(!disabled(&h, Target::HelperStop) && disabled(&h, Target::HelperSend));
    assert!(shown(&h).contains("desk.helper.step.running"));

    five_steps_and_a_wait(&mut h);

    // Stop: the helper itself is told at once, and nothing that arrives later runs on here
    h.click_popup(Target::HelperStop);
    assert_eq!(helper_calls(&h.take()), [Call::StopHelper]);
    let late = Step::new("restart", StepOutcome::Done, Area::Power);
    assert!(!h.shell.d.overview.helper.progress(Progress::Step(late)));
    h.apply(Outcome::surfaces());
    let stopped = shown(&h);
    assert!(stopped.contains("desk.helper.stopped"));
    assert!(!stopped.contains("desk.helper.step.running") && !stopped.contains("step.waiting"));
    assert_eq!(
        h.shell.d.overview.helper.turns[0].steps.len(),
        5,
        "what was done stays"
    );
    assert!(disabled(&h, Target::HelperStop) && !disabled(&h, Target::HelperSend));
}

/// `appearance.theme · light` stood under a step (G1, 26.12.2026): a setting and a switch are told
/// in the words the system asks for them, an app by its name.
#[test]
fn a_step_is_told_in_the_words_of_its_question_never_by_a_key() {
    let mut h = open(Lang::En, Brain::Local);
    h.shell.d.overview.helper.ask("make it light");
    for (tool, area, detail) in [
        ("setting_set", Area::Settings, "appearance.theme · light"),
        ("mute", Area::Sound, "true"),
        ("open_app", Area::Apps, "files"),
        ("list_apps", Area::Apps, "a word of the person"),
    ] {
        let mut step = Step::new(tool, StepOutcome::Done, area);
        step.detail = detail.to_owned();
        assert!(h.shell.d.overview.helper.progress(Progress::Step(step)));
    }
    h.apply(Outcome::surfaces());
    let text = shown(&h).replace("\\u{2068}", "").replace("\\u{2069}", "");
    for wanted in [
        "Set Theme to “Light”",
        "Switch the sound off",
        "Data(\"Files\")",
        "a word of the person",
    ] {
        assert!(text.contains(wanted), "{wanted}: {text}");
    }
    assert!(!text.contains("appearance.theme"), "{text}");
}

#[test]
fn the_badge_names_the_paired_device_the_helper_thinks_on() {
    let mut h = open(Lang::En, Brain::Mesh("dev-1".into()));
    h.shell.d.overview.helper.lender = "Office PC".into();
    h.apply(Outcome::surfaces());
    let text = shown(&h);
    assert!(text.contains("desk.helper.brain.mesh") && text.contains("Office PC"));
    let mut cloud = open(Lang::En, Brain::Cloud);
    cloud.apply(Outcome::surfaces());
    assert!(shown(&cloud).contains("desk.helper.brain.cloud"));
}

#[test]
fn earlier_requests_are_listed_and_lead_to_the_whole_log() {
    let mut h = open(Lang::De, Brain::Local);
    for i in 0..4 {
        let asked = format!("request {i}");
        h.shell.d.overview.helper.ask(&asked);
        let step = Step::new("open_app", StepOutcome::Done, Area::Apps);
        h.shell.d.overview.helper.progress(Progress::Step(step));
        h.shell.d.overview.helper.failed(&asked);
    }
    h.apply(Outcome::surfaces());
    let text = shown(&h);
    assert!(text.contains("desk.helper.earlier") && text.contains("request 0"));
    h.click_popup(Target::HelperLog);
    let effects = format!("{:?}", h.take());
    assert!(effects.contains("assistant"), "{effects}");
}

#[test]
fn while_acting_is_off_the_sheet_says_the_helper_only_explains() {
    let mut h = open(Lang::Ar, Brain::Local);
    assert!(
        shown(&h).contains("desk.helper.acts.off"),
        "unknown counts as off"
    );
    h.shell.d.overview.helper.acts = Some(true);
    h.apply(Outcome::surfaces());
    assert!(!shown(&h).contains("desk.helper.acts.off"));
}

/// OFFEN-PLAN 5.1b: while the model writes, its words stand where the answer will stand.
#[test]
fn the_answer_grows_while_the_model_writes() {
    let mut h = open(Lang::En, Brain::Local);
    h.shell.d.overview.helper.ask("a story");
    h.apply(Outcome::surfaces());
    assert!(shown(&h).contains("desk.helper.step.running"));
    let say = |words: &str| Progress::Saying(words.to_owned());
    assert!(h.shell.d.overview.helper.progress(say("Once upon")));
    h.apply(Outcome::surfaces());
    let text = shown(&h);
    assert!(text.contains("Once upon") && !text.contains("desk.helper.step.running"));
    // it can still be stopped, and what waits for the person comes before the words
    assert!(!disabled(&h, Target::HelperStop));
    let waits = Progress::Waiting("restart".into());
    assert!(h.shell.d.overview.helper.progress(waits));
    h.apply(Outcome::surfaces());
    assert!(!shown(&h).contains("Once upon"));
}
