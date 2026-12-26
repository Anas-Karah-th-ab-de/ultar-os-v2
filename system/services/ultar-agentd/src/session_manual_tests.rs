//! The handbook in answers: without a model its short answer, with a model the section that
//! `help` returns (OFFEN-PLAN 5.13, `rootfs/usr/share/ultar/handbuch/`).

use super::*;
use std::cell::RefCell;
use ultar_bus::messages::agent::Area;
use ultar_bus::messages::llm::Trouble;

/// A model that answers from a script.
struct Script(RefCell<Vec<&'static str>>);
impl Thinker for Script {
    fn think(&self, _: &str, _: &str) -> Option<String> {
        let mut lines = self.0.borrow_mut();
        (!lines.is_empty()).then(|| lines.remove(0).to_owned())
    }
}

fn script(lines: &[&'static str]) -> Script {
    Script(RefCell::new(lines.to_vec()))
}

/// A toolbox that notes what it was asked.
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

/// Without a model, a question about the system or a problem is answered from the
/// handbook: the section's title and short answer, in the question's language; nothing
/// is done. A request that asks nothing keeps the old answer.
#[test]
fn without_a_model_a_question_is_answered_from_the_handbook() {
    let notes = Notes::default();
    for (question, title) in [
        ("Warum habe ich keinen Ton?", "Kein Ton"),
        ("Why is there no sound?", "No sound"),
        ("لماذا لا يوجد صوت؟", "لا يوجد صوت"),
        (
            "Mein WLAN verbindet nicht",
            "Kein Internet oder WLAN verbindet nicht",
        ),
        ("the update failed", "An update fails"),
        ("نسيت كلمة المرور", "نسيت كلمة المرور أو عبارة المرور"),
    ] {
        let a = answer(question, Brain::Minimal, &script(&[]), &notes, &open());
        assert_eq!(a.text.key, "agent.manual", "{question}");
        assert!(
            matches!(&a.text.args[0], TextArg::Verbatim(t) if t == title),
            "{question}: {:?}",
            a.text.args
        );
        assert!(matches!(&a.text.args[1], TextArg::Verbatim(t) if !t.is_empty()));
        assert!(a.steps.is_empty());
    }
    assert!(notes.0.borrow().is_empty(), "nothing was done");
    let b = answer(
        "write me a letter",
        Brain::Minimal,
        &script(&[]),
        &notes,
        &open(),
    );
    assert_eq!(b.text.key, "agent.minimal.help");
    // the short help topics still come first
    let c = answer(
        "How do I pair my phone?",
        Brain::Minimal,
        &script(&[]),
        &notes,
        &open(),
    );
    assert_eq!(c.text.key, "agent.help.pairing");
    for (lang, catalogue) in ultar_bus::messages::agent::LOCALES {
        assert!(
            catalogue.lines().any(|l| l.starts_with("agent.manual = ")),
            "{lang}"
        );
    }
}

/// With a model, the helper reads the handbook through `help` – also while it may only
/// look – and the model answers from the section it was given.
#[test]
fn a_model_answers_from_the_handbook_section() {
    struct Seen(RefCell<Vec<String>>, Script);
    impl Thinker for Seen {
        fn think(&self, system: &str, prompt: &str) -> Option<String> {
            self.0.borrow_mut().push(format!("{system}\n{prompt}"));
            self.1.think(system, prompt)
        }
    }
    struct Handbook;
    impl Toolbox for Handbook {
        fn run(&self, call: &Call) -> tools::Outcome {
            assert_eq!(call.tool, "help");
            crate::toolbox::BusTools::help(call.arg("topic"))
        }
        fn audit(&self, _: &crate::audit::Entry) -> bool {
            true
        }
    }
    let model = Seen(
        RefCell::new(Vec::new()),
        script(&[
            "{\"tool\":\"help\",\"args\":{\"topic\":\"Warum habe ich keinen Ton?\"}}",
            "{\"say\":\"Laut Handbuch (Kein Ton): Einstellungen › Ton › Problem lösen.\"}",
        ]),
    );
    let look_only = Limits {
        read_only: true,
        ..open()
    };
    let a = answer(
        "Warum habe ich keinen Ton?",
        Brain::Local,
        &model,
        &Handbook,
        &look_only,
    );
    assert_eq!(a.text.key, "agent.says");
    assert_eq!(a.steps.len(), 1);
    assert_eq!(
        (a.steps[0].area, a.steps[0].outcome),
        (Area::Help, StepOutcome::Done)
    );
    let seen = model.0.borrow();
    assert!(
        seen[0].contains("use help with the"),
        "the rules name the handbook"
    );
    assert!(seen[1].contains("[fix-sound]"), "{}", seen[1]);
    assert!(seen[1].contains("Problem lösen"), "{}", seen[1]);
}

/// A model that takes too long.
struct TooSlow;
impl Thinker for TooSlow {
    fn think(&self, _: &str, _: &str) -> Option<String> {
        None
    }
    fn trouble(&self) -> Trouble {
        Trouble::Slow
    }
}

/// The handbook's words never pass for the model's own: they say why it is silent. And what
/// stands in a file of the person is no matter of the handbook: "rechnung-mai.pdf" got its
/// lines about the PDF reader (test device, 25.12.2026).
#[test]
fn the_handbook_says_why_the_model_is_silent_and_leaves_files_alone() {
    let notes = Notes::default();
    let ask = |words: &str, brain| answer(words, brain, &TooSlow, &notes, &open()).text;
    let sound = ask("Warum habe ich keinen Ton?", Brain::Local);
    assert_eq!(sound.key, "agent.manual_instead");
    assert_eq!(sound.args.len(), 3);
    assert_eq!(sound.args[2], TextArg::Key("agent.model.slow".to_owned()));
    for (lang, catalogue) in ultar_bus::messages::agent::LOCALES {
        let line = |l: &str| l.starts_with("agent.manual_instead = {") || l.contains("{arg2}");
        assert!(catalogue.lines().any(line), "{lang}");
    }
    for question in [
        "Wie hoch ist der Betrag in rechnung-mai.pdf, und auf welcher Seite steht er?",
        "What is the amount in \"invoice.pdf\"?",
        "كم المبلغ في rechnung-mai.pdf؟",
    ] {
        assert_eq!(ask(question, Brain::Local).key, "agent.model.slow");
        assert_eq!(ask(question, Brain::Minimal).key, "agent.minimal.help");
    }
    // a question about the reader itself is one for the handbook
    let sign = ask("Wie unterschreibe ich ein PDF?", Brain::Minimal);
    assert_eq!(sign.key, "agent.manual");
}
