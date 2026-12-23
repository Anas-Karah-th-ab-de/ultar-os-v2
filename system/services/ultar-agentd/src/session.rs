//! One request from the first word to the answer: the brain decides, the tools act, and
//! what was done is written down step by step.

use crate::audit::Entry;
use crate::minimal;
use crate::model::{self, Move, Thinker};
use crate::planner::{self, Planner};
use crate::toolbox_memory::KEEPING;
use crate::tools::{self, Call, Limits, Toolbox};
use crate::untrusted;
use ultar_bus::messages::agent::{Answer, Brain, Progress, Step, StepOutcome};
use ultar_bus::messages::llm::Trouble;
use ultar_bus::{Text, TextArg};

/// Steps one request starts with; what works earns more ([`crate::planner`]).
pub const MAX_STEPS: usize = planner::START_STEPS;
/// Longest note of what a step was used on, in bytes.
const MAX_DETAIL: usize = 96;

pub(crate) fn says(key: &str) -> Text {
    Text::key(key)
}

fn outcome_key(outcome: StepOutcome) -> &'static str {
    match outcome {
        StepOutcome::Done => "agent.done",
        StepOutcome::Failed => "agent.failed",
        StepOutcome::NotConfirmed => "agent.not_confirmed",
        StepOutcome::NotAllowed => "agent.not_allowed",
    }
}

/// What a call was used on, in short: its one argument, or `name=value` pairs.
fn detail(call: &Call) -> String {
    let mut text = match call.args.len() {
        1 => call.args.values().next().cloned().unwrap_or_default(),
        _ => {
            let pairs: Vec<String> = call.args.iter().map(|(k, v)| format!("{k}={v}")).collect();
            pairs.join(", ")
        }
    };
    if text.len() > MAX_DETAIL {
        let cut = (0..=MAX_DETAIL).rev().find(|i| text.is_char_boundary(*i));
        text.truncate(cut.unwrap_or(0));
    }
    text
}

/// Tools that bring words in from somewhere else: a document, the screen, a notification,
/// another device.
pub const FOREIGN_WORDS: [&str; 6] = [
    "see_screen",
    "office_read",
    "file_read",
    "file_search",
    "notifications",
    "ask_device",
];
const NOT_KEPT: &str = "what was read in this request (a document, the screen, a notification, \
     another device) is never kept; the person asks for that in a request of its own";

/// Why `tool` keeps nothing after `steps`: the helper keeps only what the person said,
/// never what it read – a text it read cannot write itself into the notes.
fn not_kept(tool: &str, steps: &[Step]) -> Option<&'static str> {
    let read = |s: &Step| s.outcome == StepOutcome::Done && FOREIGN_WORDS.contains(&&*s.tool);
    (KEEPING.contains(&tool) && steps.iter().any(read)).then_some(NOT_KEPT)
}

/// Uses one tool – unless it does not exist or the person closed it – and
/// writes the step down.
pub(crate) fn run(
    call: &Call,
    toolbox: &dyn Toolbox,
    limits: &Limits,
    steps: &mut Vec<Step>,
) -> tools::Outcome {
    let tool = tools::find(&call.tool);
    let (outcome, told) = match tool {
        None => (StepOutcome::NotAllowed, "no such tool".to_owned()),
        Some(tool) => match limits.closes(tool).or_else(|| not_kept(tool.name, steps)) {
            Some(why) => (StepOutcome::NotAllowed, why.to_owned()),
            None => tools::use_tool(tool, call, toolbox),
        },
    };
    // the audit log gets every step, however it went (P6.8)
    toolbox.audit(&Entry::step(call, outcome, &told));
    let step = Step {
        tool: call.tool.clone(),
        outcome,
        area: tool.map(|t| t.area).unwrap_or_default(),
        detail: detail(call),
    };
    toolbox.note(&Progress::Step(step.clone()));
    steps.push(step);
    (outcome, told)
}

/// The smallest help: one fixed command, or the list of what it understands.
fn smallest(request: &str, toolbox: &dyn Toolbox, limits: &Limits) -> (Text, Vec<Step>) {
    // Someone who tells of a problem ("my Wi-Fi does not connect") gets the handbook's answer;
    // a word of it is never taken for a command ("Mein" holds "ein": Wi-Fi on).
    if crate::help::tells_of_a_problem(request) {
        if let Some(text) = from_handbook(request) {
            return (text, Vec::new());
        }
    }
    let Some(mut call) = minimal::understand(request) else {
        // A question about this system is answered from the help topics, then from the
        // handbook (its title and short answer, in the question's language).
        if let Some(key) = crate::help::topic_of(request).and_then(crate::help::key) {
            return (says(&key), Vec::new());
        }
        if crate::help::is_question(request) {
            if let Some(text) = from_handbook(request) {
                return (text, Vec::new());
            }
        }
        return (says("agent.minimal.help"), Vec::new());
    };
    // a request from outside (a paired device) is confirmed like one that read data (S-05)
    call.tainted = limits.from_outside;
    let mut steps = Vec::new();
    let (outcome, told) = run(&call, toolbox, limits, &mut steps);
    // A tool that only looks has something to tell.
    let reads = tools::find(&call.tool).is_some_and(|t| t.risk == tools::Risk::Reads);
    let text = if let Some(key) = tools::fixed_answer(&told) {
        says(key)
    } else if reads && outcome == StepOutcome::Done {
        says("agent.says").with(TextArg::Verbatim(told))
    } else if limits.read_only && !reads {
        // The person can change that: say where.
        says("agent.act_off")
    } else {
        says(outcome_key(outcome))
    };
    (text, steps)
}

/// The handbook's answer to `request`: the title and short answer of the section that fits.
fn from_handbook(request: &str) -> Option<Text> {
    let (title, short) = crate::manual::short_answer(request)?;
    Some(
        says("agent.manual")
            .with(TextArg::Verbatim(title))
            .with(TextArg::Verbatim(short)),
    )
}

/// The model's words as the answer; with `assistant.check_links` a suspicious link in them
/// adds the warning of the catalogue (the words stay verbatim, the warning is translated).
fn checked(words: String, limits: &Limits) -> Text {
    if limits.check_links && crate::links::first_suspicious(&words).is_some() {
        return says("agent.says_checked")
            .with(TextArg::Verbatim(words))
            .with(TextArg::Key("agent.link_warning".to_owned()));
    }
    says("agent.says").with(TextArg::Verbatim(words))
}

/// What a finished tool call tells the person without further words of a model.
pub(crate) fn result_text(call: &Call, outcome: StepOutcome, told: String) -> Text {
    let reads = tools::find(&call.tool).is_some_and(|t| t.risk == tools::Risk::Reads);
    if let Some(key) = tools::fixed_answer(&told) {
        says(key)
    } else if reads && outcome == StepOutcome::Done {
        says("agent.says").with(TextArg::Verbatim(told))
    } else {
        says(outcome_key(outcome))
    }
}

/// Told to the model once when its answer was not one readable object. A straight quote inside a
/// text ends the JSON string – the German „…“ often ends with one (real model, 14.12.2026) – and
/// what follows can no longer be read.
pub const RETRY: &str = "Your last answer was not one valid JSON object. Answer again with exactly one JSON object; inside a text write a quotation mark as \\\" or use „ “ or « » instead.";

/// The sentence that tells the person why the model did not answer (5.1e).
fn trouble_key(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Missing => "agent.model.missing",
        Trouble::Damaged => "agent.model.damaged",
        Trouble::Memory => "agent.model.memory",
        Trouble::Resting => "agent.model.resting",
        Trouble::TooLong => "agent.model.too_long",
        Trouble::Slow => "agent.model.slow",
        Trouble::Gone => "agent.model.gone",
        // still loading after a start, busy, or not known more closely
        Trouble::Other | Trouble::Stopped => "agent.model_silent",
    }
}

/// What the model asks for next; one more try (with [`RETRY`]) when its answer cannot be read.
/// Nothing was done for an unreadable answer, so asking again changes nothing on the device.
fn next_move(work: &mut crate::workshop::Work, thinker: &dyn Thinker) -> Option<Move> {
    if let Some(m) = model::read(&work.think(thinker)?) {
        return Some(m);
    }
    work.add(RETRY);
    model::read(&work.think(thinker)?)
}

/// Lets a model work on the request; `None` when the model did not keep to the form, also after
/// one more try (the caller falls back to the smallest help).
pub(crate) fn with_model(
    request: &str,
    thinker: &dyn Thinker,
    toolbox: &dyn Toolbox,
    limits: &Limits,
) -> Option<(Text, Vec<Step>)> {
    let mut work = crate::workshop::Work::new(request, limits, MAX_STEPS);
    let mut steps = Vec::new();
    let mut last: Option<(Call, tools::Outcome)> = None;
    // the markers of this request's data, and whether it read data from outside (P6.7); a
    // request that itself comes from outside (a paired device, S-05) is so from the start
    let nonce = untrusted::nonce();
    let mut tainted = limits.from_outside;
    let mut taken = 0;
    let mut planner = Planner::default();
    // an answer the planner sent back once
    let mut said: Option<String> = None;
    // a part of the system that is not here, while no other way has worked: its translated
    // sentence is the answer, whatever a model would say
    let mut away: Option<&'static str> = None;
    while taken < work.budget && !planner.stuck() {
        taken += 1;
        if toolbox.stopped() {
            return Some((says("agent.stopped"), steps));
        }
        let Some(next) = next_move(&mut work, thinker) else {
            if let Some(key) = away.filter(|_| !toolbox.stopped()) {
                return Some((says(key), steps));
            }
            if let Some(text) = said.filter(|_| !toolbox.stopped()) {
                return Some((checked(text, limits), steps));
            }
            // the model failed in the middle: what was done stays done and is told, and nothing
            // is done a second time by the smallest help
            let text = says(if toolbox.stopped() {
                "agent.stopped"
            } else {
                trouble_key(thinker.trouble())
            });
            return (!steps.is_empty()).then_some((text, steps));
        };
        match next {
            Move::Say(_) if away.is_some() => return away.map(|key| (says(key), steps)),
            Move::Say(text) => match planner.object(&text) {
                // the model's next answer stands; if none comes, this one does
                Some(why) => {
                    said = Some(text);
                    work.add(&why);
                }
                None => return Some((checked(text, limits), steps)),
            },
            Move::Plan(plan) => {
                planner.keep(plan);
                work.add(planner::GO);
            }
            // stopped while the model thought: what it wanted next is not done
            Move::Use(_) if toolbox.stopped() => return Some((says("agent.stopped"), steps)),
            // the workshop is opened by the work itself, not by a tool of the system
            Move::Use(call) if call.tool == "workshop" => {
                let told = work.open(limits);
                work.add(&told);
            }
            Move::Use(mut call) => {
                // after data from outside, a change is confirmed by the person first
                call.tainted = tainted;
                // A small model asks for the same thing again instead of answering: the
                // result it already got is the answer, the tool is not used twice.
                // What failed is no answer: the model goes on with another way.
                let again = |(before, (outcome, _)): &mut (Call, tools::Outcome)| {
                    before.same_as(&call) && *outcome != StepOutcome::Failed
                };
                if let Some((_, (outcome, told))) = last.take_if(again) {
                    return Some((result_text(&call, outcome, told), steps));
                }
                let (outcome, told) = run(&call, toolbox, limits, &mut steps);
                // some results are the whole answer, in the person's language (a part of
                // the system that is not on this device): the model is not asked again
                // – unless another tool here reaches the same: then the work goes on with that
                // (a document has three readers; the App-Builder and the workshop have no second)
                let another = told == tools::OFFICE_AWAY
                    && !planner::others(&call.tool, limits, work.workshop).is_empty();
                if let Some(key) = tools::fixed_answer(&told).filter(|_| !another) {
                    return Some((says(key), steps));
                }
                away = match outcome {
                    StepOutcome::Done => None,
                    _ => away.or(another.then(|| tools::fixed_answer(&told)).flatten()),
                };
                if planner.note(&call, outcome) && !work.workshop {
                    work.budget = (work.budget + 1).min(planner::MOST_STEPS);
                }
                let result = (outcome, told);
                let advice = planner.advice(&call, &result, limits, work.workshop);
                let (outcome, told) = result;
                // what the tool told goes back only as data between this request's markers
                let source = tools::find(&call.tool).map_or("unknown", |t| t.name);
                tainted |= untrusted::taints(source, &told);
                let block = format!(
                    "{source} -> {outcome:?}:\n{}\n{advice}{}",
                    untrusted::wrap(&nonce, source, &told),
                    work.next_ask()
                );
                work.add(&block);
                last = Some((call, (outcome, told)));
            }
        }
    }
    // no steps left: one more answer, without tools, tells the person what there is
    work.add(planner::CLOSE);
    if !toolbox.stopped() {
        if let Some(Move::Say(text)) = work.think(thinker).as_deref().and_then(model::read) {
            return Some((checked(text, limits), steps));
        }
    }
    Some((says("agent.too_many_steps"), steps))
}

/// Answers one request with `brain`; what `limits` closes stays closed.
pub fn answer(
    request: &str,
    brain: Brain,
    thinker: &dyn Thinker,
    toolbox: &dyn Toolbox,
    limits: &Limits,
) -> Answer {
    let thought = match brain {
        Brain::Minimal => None,
        Brain::Local | Brain::Mesh(_) | Brain::Cloud => {
            with_model(request, thinker, toolbox, limits)
        }
    };
    match thought {
        Some((text, steps)) => Answer { text, brain, steps },
        None => {
            // No model, or it failed: the smallest help, and the answer says so.
            let (mut text, steps) = smallest(request, toolbox, limits);
            // A model is there but gave no usable answer (still loading after a start, busy):
            // "there is no language model" would be wrong – the person may simply ask again
            // (G1 15.12.2026: the first question after the start got the no-model text).
            if !matches!(brain, Brain::Minimal) && text.key == "agent.minimal.help" {
                text = says(trouble_key(thinker.trouble()));
            }
            Answer {
                text,
                brain: Brain::Minimal,
                steps,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use ultar_bus::messages::agent::Area;

    /// A model that answers from a script; a toolbox that notes what it was asked.
    struct Script(RefCell<Vec<&'static str>>);
    impl Thinker for Script {
        fn think(&self, _: &str, _: &str) -> Option<String> {
            let mut lines = self.0.borrow_mut();
            (!lines.is_empty()).then(|| lines.remove(0).to_owned())
        }
    }
    #[derive(Default)]
    struct Notes(RefCell<Vec<Call>>);
    impl Toolbox for Notes {
        fn run(&self, call: &Call) -> tools::Outcome {
            self.0.borrow_mut().push(call.clone());
            (StepOutcome::Done, "ok".to_owned())
        }
        fn audit(&self, _: &crate::audit::Entry) -> bool {
            true
        }
    }

    fn open() -> Limits {
        Limits::default()
    }

    fn script(lines: &[&'static str]) -> Script {
        Script(RefCell::new(lines.to_vec()))
    }

    #[test]
    fn without_a_model_a_fixed_command_works_and_anything_else_gets_the_help_text() {
        let notes = Notes::default();
        let a = answer("mute", Brain::Minimal, &script(&[]), &notes, &open());
        assert_eq!((a.text.key.as_str(), a.steps.len()), ("agent.done", 1));
        assert_eq!(notes.0.borrow()[0], Call::new("mute", &[("on", "true")]));
        let b = answer(
            "tell me a story",
            Brain::Minimal,
            &script(&[]),
            &notes,
            &open(),
        );
        assert_eq!(
            (b.text.key.as_str(), b.steps.len()),
            ("agent.minimal.help", 0)
        );
    }

    #[test]
    fn a_model_that_does_not_answer_is_not_called_missing() {
        // the model is there but silent (still loading): not "there is no language model"
        let notes = Notes::default();
        let a = answer(
            "tell me a story",
            Brain::Local,
            &script(&[]),
            &notes,
            &open(),
        );
        assert_eq!(
            (a.text.key.as_str(), a.brain),
            ("agent.model_silent", Brain::Minimal)
        );
        // a fixed command still works meanwhile
        let b = answer("mute", Brain::Local, &script(&[]), &notes, &open());
        assert_eq!(b.text.key, "agent.done");
    }

    /// 5.1e: each reason has its own sentence, in every language.
    #[test]
    fn why_the_model_did_not_answer_is_told() {
        struct Broken(Trouble);
        impl Thinker for Broken {
            fn think(&self, _: &str, _: &str) -> Option<String> {
                None
            }
            fn trouble(&self) -> Trouble {
                self.0
            }
        }
        let notes = Notes::default();
        let mut keys = std::collections::BTreeSet::new();
        for trouble in [
            Trouble::Missing,
            Trouble::Damaged,
            Trouble::Memory,
            Trouble::Resting,
            Trouble::TooLong,
            Trouble::Slow,
            Trouble::Gone,
            Trouble::Other,
        ] {
            let model = Broken(trouble);
            let a = answer("a story", Brain::Local, &model, &notes, &open());
            assert_eq!(a.brain, Brain::Minimal);
            for (lang, catalogue) in ultar_bus::messages::agent::LOCALES {
                let line = format!("{} = ", a.text.key);
                assert!(
                    catalogue.lines().any(|l| l.starts_with(&line)),
                    "{lang} {line}"
                );
            }
            keys.insert(a.text.key);
        }
        assert_eq!(keys.len(), 8);
        // a fixed command still works meanwhile
        let mute = answer(
            "mute",
            Brain::Local,
            &Broken(Trouble::Gone),
            &notes,
            &open(),
        );
        assert_eq!(mute.text.key, "agent.done");
    }

    /// The model is gone after a step was done: the step is told, and the fixed command of the
    /// same words does not run on top of it.
    #[test]
    fn a_model_that_fails_in_the_middle_does_nothing_twice() {
        let notes = Notes::default();
        let model = script(&["{\"tool\":\"mute\",\"args\":{\"on\":\"true\"}}"]);
        let a = answer("mute", Brain::Local, &model, &notes, &open());
        assert_eq!(
            (a.steps.len(), a.text.key.as_str()),
            (1, "agent.model_silent")
        );
        assert_eq!(notes.0.borrow().len(), 1, "muted once");
    }

    #[test]
    fn a_model_uses_tools_step_by_step_and_then_answers() {
        let notes = Notes::default();
        let model = script(&[
            "{\"tool\":\"wifi\",\"args\":{\"on\":true}}",
            "{\"tool\":\"open_app\",\"args\":{\"app\":\"org.ultar.browser\"}}",
            "{\"say\":\"Wi-Fi is on and the browser is open.\"}",
        ]);
        let a = answer("go online", Brain::Local, &model, &notes, &open());
        assert_eq!(a.brain, Brain::Local);
        assert_eq!(a.steps.len(), 2);
        assert_eq!(a.text.key, "agent.says");
        assert_eq!(notes.0.borrow().len(), 2);
    }

    /// An answer that cannot be read is asked for once more (nothing was done for it); a second
    /// one that cannot be read gives the smallest help, and no tool was used.
    #[test]
    fn an_unreadable_answer_is_asked_for_once_more() {
        let notes = Notes::default();
        let model = script(&["{\"say\":\"Die Aufgabe ", "{\"say\":\"Erledigt.\"}"]);
        let a = answer("Milch kaufen", Brain::Local, &model, &notes, &open());
        assert_eq!((a.brain, a.text.key.as_str()), (Brain::Local, "agent.says"));
        let model = script(&["nonsense", "still nonsense", "{\"say\":\"too late\"}"]);
        let b = answer("Milch kaufen", Brain::Local, &model, &notes, &open());
        assert_ne!(b.brain, Brain::Local);
        assert!(notes.0.borrow().is_empty());
    }

    /// A part of the system that is not on this device: the person gets the catalogue's
    /// text in their language at once, with and without a model.
    #[test]
    fn a_missing_office_suite_is_answered_with_a_translated_text() {
        struct Away;
        impl Toolbox for Away {
            fn run(&self, _: &Call) -> tools::Outcome {
                (StepOutcome::Failed, tools::OFFICE_AWAY.to_owned())
            }
            fn audit(&self, _: &crate::audit::Entry) -> bool {
                true
            }
        }
        // no other tool of this device reads the document
        let alone = Limits {
            missing: vec!["file_read", "file_search", "file_open"],
            ..open()
        };
        let model = script(&[
            "{\"tool\":\"office_read\",\"args\":{\"tool\":\"docx_get_text\",\"place\":\"files://documents/a.docx\"}}",
            "{\"say\":\"Something went wrong.\"}",
        ]);
        let a = answer("read my letter", Brain::Local, &model, &Away, &alone);
        assert_eq!(a.text.key, "agent.office.unavailable");
        assert!(a.text.args.is_empty());
        assert_eq!(a.steps.len(), 1);
        assert_eq!(a.steps[0].outcome, StepOutcome::Failed);
        assert_eq!(a.steps[0].area, Area::Documents);
        assert_eq!(model.0.borrow().len(), 1, "the model is not asked again");
        // every language has the text
        for (lang, catalogue) in ultar_bus::messages::agent::LOCALES {
            for key in [
                "agent.office.unavailable = ",
                "agent.action.office_change = ",
            ] {
                assert!(
                    catalogue.lines().any(|l| l.starts_with(key)),
                    "{lang} {key}"
                );
            }
        }
    }

    #[test]
    fn a_tool_the_model_invents_is_never_run() {
        let notes = Notes::default();
        let model = script(&[
            "{\"tool\":\"format_disk\"}",
            "{\"say\":\"I cannot do that.\"}",
        ]);
        let a = answer("wipe it", Brain::Local, &model, &notes, &open());
        assert_eq!(a.steps[0].outcome, StepOutcome::NotAllowed);
        assert!(notes.0.borrow().is_empty());
    }

    #[test]
    fn a_model_that_fails_leaves_the_smallest_help() {
        let notes = Notes::default();
        let a = answer(
            "mute",
            Brain::Mesh("desk".into()),
            &script(&["nonsense"]),
            &notes,
            &open(),
        );
        assert_eq!(
            a.brain,
            Brain::Minimal,
            "the answer says where it really thought"
        );
        assert_eq!(a.text.key, "agent.done");
        let gone = answer("mute", Brain::Local, &script(&[]), &notes, &open());
        assert_eq!(gone.brain, Brain::Minimal);
    }

    #[test]
    fn an_area_the_person_switched_off_is_closed_with_and_without_a_model() {
        let notes = Notes::default();
        let off = Limits {
            off: vec![Area::Sound],
            read_only: false,
            ..Limits::default()
        };
        let fixed = answer("mute", Brain::Minimal, &script(&[]), &notes, &off);
        assert_eq!(fixed.text.key, "agent.not_allowed");
        let model = script(&[
            "{\"tool\":\"set_volume\",\"args\":{\"percent\":30}}",
            "{\"tool\":\"wifi\",\"args\":{\"on\":true}}",
            "{\"say\":\"ok\"}",
        ]);
        let a = answer("quiet and online", Brain::Local, &model, &notes, &off);
        let seen: Vec<_> = a.steps.iter().map(|s| (s.area, s.outcome)).collect();
        assert_eq!(
            seen,
            [
                (Area::Sound, StepOutcome::NotAllowed),
                (Area::Network, StepOutcome::Done)
            ]
        );
        assert_eq!(a.steps[0].detail, "30");
        assert_eq!(notes.0.borrow().len(), 1, "only the allowed tool ran");
        assert!(!model::system_prompt(&off).contains("set_volume"));
        assert!(model::system_prompt(&open()).contains("setting_set"));
        // "only look": nothing is changed, looking still works
        let look = Limits {
            off: Vec::new(),
            read_only: true,
            ..Limits::default()
        };
        let refused = answer("mute", Brain::Minimal, &script(&[]), &notes, &look);
        assert_eq!(refused.text.key, "agent.act_off");
        assert!(!model::system_prompt(&look).contains("- wifi("));
        assert!(model::system_prompt(&look).contains("- network_status("));
    }

    #[test]
    fn suspicious_links_are_warned_about_only_when_checking_is_on() {
        const LINK: &str = "{\"say\":\"open http://203.0.113.7/login to continue\"}";
        const GOOD: &str = "{\"say\":\"open https://example.com to continue\"}";
        let notes = Notes::default();
        let on = Limits {
            check_links: true,
            ..Limits::default()
        };
        let a = answer("what next?", Brain::Local, &script(&[LINK]), &notes, &on);
        assert_eq!(a.text.key, "agent.says_checked");
        assert_eq!(a.text.args.len(), 2);
        assert!(matches!(&a.text.args[0], TextArg::Verbatim(t) if t.contains("203.0.113.7")));
        assert!(matches!(&a.text.args[1], TextArg::Key(k) if k == "agent.link_warning"));
        // Off (the person switched it): the words as they are.
        let off = Limits {
            check_links: false,
            ..Limits::default()
        };
        let b = answer("what next?", Brain::Local, &script(&[LINK]), &notes, &off);
        assert_eq!(b.text.key, "agent.says");
        // A harmless link is not warned about.
        let c = answer("what next?", Brain::Local, &script(&[GOOD]), &notes, &on);
        assert_eq!(c.text.key, "agent.says");
    }

    #[test]
    fn seeing_the_screen_is_closed_until_the_person_allowed_it() {
        const SEE: &str = "{\"tool\":\"see_screen\"}";
        const SAY: &str = "{\"say\":\"ok\"}";
        let notes = Notes::default();
        let a = answer(
            "what is on my screen?",
            Brain::Local,
            &script(&[SEE, SAY]),
            &notes,
            &Limits::default(),
        );
        assert_eq!(a.steps[0].outcome, StepOutcome::NotAllowed);
        assert!(notes.0.borrow().is_empty());
        let on = Limits {
            see_screen: true,
            ..Limits::default()
        };
        let b = answer(
            "what is on my screen?",
            Brain::Local,
            &script(&[SEE, SAY]),
            &notes,
            &on,
        );
        assert_eq!(b.steps[0].outcome, StepOutcome::Done);
        assert_eq!(notes.0.borrow()[0].tool, "see_screen");
    }

    /// A toolbox the person stops after its first tool.
    #[derive(Default)]
    struct StopsAfterOne(RefCell<Vec<Call>>);
    impl Toolbox for StopsAfterOne {
        fn run(&self, call: &Call) -> tools::Outcome {
            self.0.borrow_mut().push(call.clone());
            (StepOutcome::Done, "ok".to_owned())
        }
        fn stopped(&self) -> bool {
            !self.0.borrow().is_empty()
        }
        fn audit(&self, _: &crate::audit::Entry) -> bool {
            true
        }
    }

    #[test]
    fn after_stop_no_further_tool_is_used() {
        let tools = StopsAfterOne::default();
        let model = script(&["{\"tool\":\"devices\"}"; 5]);
        let a = answer("go on", Brain::Local, &model, &tools, &open());
        assert_eq!(a.text.key, "agent.stopped");
        assert_eq!((a.steps.len(), tools.0.borrow().len()), (1, 1));
    }

    #[test]
    fn a_model_that_never_stops_is_stopped() {
        let notes = Notes::default();
        let model = script(&["{\"tool\":\"devices\"}", "{\"tool\":\"battery\"}"].repeat(20));
        let a = answer("loop", Brain::Local, &model, &notes, &open());
        // the two new things earned one step each, the repetitions nothing
        assert_eq!(a.steps.len(), MAX_STEPS + 2);
        assert_eq!(a.text.key, "agent.too_many_steps");
    }

    #[test]
    fn a_model_that_asks_for_the_same_again_gets_the_result_as_the_answer() {
        let notes = Notes::default();
        let model = script(&["{\"tool\":\"wifi\",\"args\":{\"on\":\"true\"}}"; 6]);
        let a = answer("wifi on", Brain::Local, &model, &notes, &open());
        assert_eq!((a.steps.len(), a.text.key.as_str()), (1, "agent.done"));
        assert_eq!(notes.0.borrow().len(), 1);
        // a tool that reads: what it read is the answer
        let model = script(&["{\"tool\":\"devices\"}"; 6]);
        let b = answer("devices", Brain::Local, &model, &Notes::default(), &open());
        assert_eq!((b.steps.len(), b.text.key.as_str()), (1, "agent.says"));
    }
}

#[cfg(test)]
#[path = "session_injection_tests.rs"]
mod injection_tests;

#[cfg(test)]
#[path = "session_manual_tests.rs"]
mod manual_tests;
