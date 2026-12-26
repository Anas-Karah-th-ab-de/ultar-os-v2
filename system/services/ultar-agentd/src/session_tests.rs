//! One request with a scripted model and a toolbox that notes what it was asked.

use super::*;
use std::cell::RefCell;
use ultar_bus::messages::agent::{Area, Why};
use ultar_bus::messages::doc_actions::NO_FILE;
use ultar_bus::messages::llm::Trouble;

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

/// The sheet can say that a file is not there, instead of that something went wrong (G1,
/// 26.12.2026).
#[test]
fn a_step_whose_file_is_not_there_says_so() {
    struct Folder;
    impl Toolbox for Folder {
        fn run(&self, call: &Call) -> tools::Outcome {
            let told = match call.arg("name") {
                "gone.docx" => format!("{NO_FILE}; looked in documents"),
                _ => "the files could not be looked through".to_owned(),
            };
            (StepOutcome::Failed, told)
        }
        fn audit(&self, _: &crate::audit::Entry) -> bool {
            true
        }
    }
    let why = |name: &'static str| {
        let looks = format!(r#"{{"tool":"find_files","args":{{"name":"{name}"}}}}"#);
        let says = r#"{"say":"Es gibt keine solche Datei."}"#;
        let model = script(&[looks.leak(), says, says]);
        let a = answer("Lies den Brief", Brain::Local, &model, &Folder, &open());
        a.steps[0].why
    };
    assert_eq!(why("gone.docx"), Why::NoFile);
    assert_eq!(why("there.docx"), Why::Unsaid);
}

/// The time is on every clock: with a model or without one, nobody waits for it. Anything else that
/// needs the day gets it with the request.
#[test]
fn the_clock_answers_for_the_time_and_every_ask_names_it() {
    struct Clock;
    impl Toolbox for Clock {
        fn run(&self, _: &Call) -> tools::Outcome {
            (StepOutcome::Done, "ok".to_owned())
        }
        fn now(&self) -> Option<crate::clock::Now> {
            crate::clock::at(1_798_252_019, "Europe/Berlin")
        }
        fn audit(&self, _: &crate::audit::Entry) -> bool {
            true
        }
    }
    #[derive(Default)]
    struct Asked(RefCell<Vec<String>>);
    impl Thinker for Asked {
        fn think(&self, _: &str, prompt: &str) -> Option<String> {
            self.0.borrow_mut().push(prompt.to_owned());
            Some(r#"{"say":"In sechs Tagen."}"#.to_owned())
        }
    }
    let asked = Asked::default();
    for brain in [Brain::Minimal, Brain::Local] {
        let a = answer("Wie spät ist es?", brain, &asked, &Clock, &open());
        assert_eq!((&*a.text.key, a.steps.len()), ("agent.tells.now", 0));
    }
    assert!(asked.0.borrow().is_empty(), "no model was asked");
    let when = "Wann ist Neujahr?";
    let a = answer(when, Brain::Local, &asked, &Clock, &open());
    assert_eq!(a.text.key, "agent.says");
    let now = "(It is now Saturday, 26 December 2026, 03:26, time zone Europe/Berlin (UTC+01:00).)";
    assert!(asked.0.borrow()[0].contains(now));
    // a clock that was never set says nothing: the model is asked as before
    let a = answer(
        "Wie spät ist es?",
        Brain::Local,
        &asked,
        &Notes::default(),
        &open(),
    );
    assert_eq!((&*a.text.key, asked.0.borrow().len()), ("agent.says", 2));
    assert!(!asked.0.borrow()[1].contains("It is now"));
}

/// Nothing is asked of a model, and nothing is opened instead.
#[test]
fn without_a_paired_device_nothing_is_sent_to_one() {
    let notes = Notes::default();
    let open_it = r#"{"tool":"file_open","args":{"place":"files://documents/brief.docx"}}"#;
    let limits = Limits {
        missing: vec!["send_file"],
        ..open()
    };
    let request = "Schick brief.docx an mein Handy.";
    let a = answer(request, Brain::Local, &script(&[open_it]), &notes, &limits);
    assert_eq!(a.text.key, "agent.tells.no_devices");
    assert!(notes.0.borrow().is_empty() && a.steps.is_empty());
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
        Trouble::Limit,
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
    assert_eq!(keys.len(), 9);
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
    // the test of an application begins after the person's yes: "done" would be wrong
    let test = Call::new("test_app", &[("address", "http://127.0.0.1:8080")]);
    let asked = crate::toolbox_apptest::ASKED.to_owned();
    let text = result_text(&test, StepOutcome::Done, asked);
    assert_eq!(text.key, "agent.tells.apptest_asked");
}

/// Test device, 25.12.2026: "how much is it in rechnung-mai.pdf" was answered with what the tool
/// had told the model, its instruction included.
#[test]
fn what_a_tool_tells_the_model_is_put_into_words_for_the_person() {
    struct Reader;
    impl Toolbox for Reader {
        fn run(&self, call: &Call) -> tools::Outcome {
            let told = crate::toolbox_docs::NOTICE.to_owned() + "page 2 of 2:\nTotal: 129,50 EUR";
            assert_eq!(call.tool, "file_read");
            (StepOutcome::Done, told)
        }
        fn audit(&self, _: &crate::audit::Entry) -> bool {
            true
        }
    }
    let read = r#"{"tool":"file_read","args":{"place":"files://documents/rechnung-mai.pdf"}}"#;
    let ask = |lines: &[&'static str]| {
        let question = "How much is it in rechnung-mai.pdf?";
        answer(question, Brain::Local, &script(lines), &Reader, &open())
    };
    let words = |a: &Answer| match &a.text.args[0] {
        TextArg::Verbatim(words) => words.clone(),
        other => panic!("{other:?}"),
    };
    let a = ask(&[read, read, r#"{"say":"129,50 EUR, on page 2 [1]."}"#]);
    assert_eq!(a.text.key, "agent.says_sources");
    assert_eq!(
        (words(&a).as_str(), a.steps.len()),
        ("129,50 EUR, on page 2 [1].", 1)
    );
    // a model without words even then: what was read, without what is for the model
    let b = ask(&[read; 4]);
    assert_eq!(b.text.key, "agent.says_sources");
    assert_eq!(words(&b), "Total: 129,50 EUR");
}

/// The same with a section of the handbook: its title and short answer, not the whole of it
/// with what is said to the model.
#[test]
fn a_model_that_only_looks_into_the_handbook_leaves_its_short_answer() {
    struct Handbook;
    impl Toolbox for Handbook {
        fn run(&self, call: &Call) -> tools::Outcome {
            crate::toolbox::BusTools::help(call.arg("topic"))
        }
        fn audit(&self, _: &crate::audit::Entry) -> bool {
            true
        }
    }
    let help = r#"{"tool":"help","args":{"topic":"Warum habe ich keinen Ton?"}}"#;
    let request = "Warum habe ich keinen Ton?";
    let a = answer(
        request,
        Brain::Local,
        &script(&[help; 4]),
        &Handbook,
        &open(),
    );
    assert_eq!(a.text.key, "agent.manual");
    assert_eq!(a.text.args[0], TextArg::Verbatim("Kein Ton".to_owned()));
}

/// "Merk dir: …" says word for word what to keep: no model is asked. Everything else that
/// begins like it is the model's to understand.
#[test]
fn a_note_said_outright_is_kept_without_a_model() {
    let handbook = r#"{"tool":"help","args":{"topic":"door code"}}"#;
    let ask = |request: &str| {
        let (notes, model) = (Notes::default(), script(&[handbook, r#"{"say":"ok"}"#]));
        let a = answer(request, Brain::Local, &model, &notes, &open());
        let first = notes.0.borrow()[0].clone();
        let asked = 2 - model.0.borrow().len();
        (first, asked, a)
    };
    for (request, note) in [
        (
            "Merk dir: Der Code wechselt im Mai.",
            "Der Code wechselt im Mai.",
        ),
        ("Remember: the rent is due", "the rent is due"),
        ("تذكّر: الموعد يوم الأحد", "الموعد يوم الأحد"),
    ] {
        let (first, asked, a) = ask(request);
        assert_eq!((first.tool.as_str(), first.arg("text")), ("remember", note));
        assert_eq!(
            (asked, a.brain, a.text.key.as_str()),
            (0, Brain::Local, "agent.done")
        );
    }
    for request in [
        "Merk dir die offenen Apps als Arbeit.",
        "Merk dir, dass der Code 4711 ist, und schick ihn an Mona",
        "Merk dir:",
    ] {
        let (first, asked, _) = ask(request);
        assert_eq!((first.tool.as_str(), asked), ("help", 2), "{request}");
    }
}
