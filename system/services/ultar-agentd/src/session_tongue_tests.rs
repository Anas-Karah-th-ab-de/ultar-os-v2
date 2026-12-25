//! Answers in another language than the person's (5.1a): what small models said on 25.12.2026, and
//! what the person reads instead.

use super::*;
use std::cell::RefCell;

/// A model that answers from a script and keeps what it was asked.
struct Script(RefCell<Vec<&'static str>>, RefCell<Vec<String>>);
impl Thinker for Script {
    fn think(&self, _: &str, prompt: &str) -> Option<String> {
        self.1.borrow_mut().push(prompt.to_owned());
        let mut lines = self.0.borrow_mut();
        (!lines.is_empty()).then(|| lines.remove(0).to_owned())
    }
}

/// A device: what its tools tell.
struct Device;
impl Toolbox for Device {
    fn run(&self, call: &Call) -> tools::Outcome {
        let told = match call.tool.as_str() {
            "battery" => "82 percent, charging true",
            "network_status" => "wifi true, network Home, bluetooth false",
            _ => "",
        };
        (StepOutcome::Done, told.to_owned())
    }
    fn audit(&self, _: &Entry) -> bool {
        true
    }
}

/// (the answer, how often the model was asked, the last thing it was asked)
fn asked(request: &str, lines: &[&'static str]) -> (Text, usize, String) {
    let model = Script(RefCell::new(lines.to_vec()), RefCell::default());
    let answer = answer(request, Brain::Local, &model, &Device, &Limits::default());
    let prompts = model.1.into_inner();
    (
        answer.text,
        prompts.len(),
        prompts.last().cloned().unwrap_or_default(),
    )
}

fn words(text: &Text) -> &str {
    match &text.args[..] {
        [TextArg::Verbatim(words), ..] => words,
        _ => "",
    }
}

#[test]
fn a_change_told_in_the_wrong_language_is_told_by_the_system() {
    let (text, times, _) = asked(
        "Mach den Ton aus",
        &[
            r#"{"tool":"mute","args":{"on":"true"}}"#,
            r#"{"say":"The sound has been turned off."}"#,
        ],
    );
    assert_eq!((text.key.as_str(), times), ("agent.done", 2));
    // the person's language stays with the model's words
    let (text, ..) = asked(
        "Mach den Ton aus",
        &[
            r#"{"tool":"mute","args":{"on":"true"}}"#,
            r#"{"say":"Der Ton ist jetzt aus."}"#,
        ],
    );
    assert_eq!(words(&text), "Der Ton ist jetzt aus.");
}

#[test]
fn a_state_told_in_two_scripts_is_told_by_the_system() {
    for said in [
        r#"{"say":"البطارية 82% في process of charging."}"#,
        r#"{"say":"82 percent, charging"}"#,
    ] {
        let read = r#"{"tool":"battery","args":{}}"#;
        let (text, times, _) = asked("كم نسبة البطارية؟", &[read, said]);
        assert_eq!(
            (text.key.as_str(), words(&text), times),
            ("agent.tells.battery_charging", "82", 2)
        );
    }
}

/// Where the system has no sentence of its own, the model says it again – once, and what it says
/// then stands.
#[test]
fn without_a_sentence_of_the_system_the_model_says_it_again_once() {
    let read = r#"{"tool":"network_status","args":{}}"#;
    let broken = r#"{"say":"You are on the network Home."}"#;
    let good = r#"{"say":"أنت على شبكة Home"}"#;
    let request = "ما الشبكة التي أستخدمها؟";
    let (text, times, prompt) = asked(request, &[read, broken, good]);
    assert_eq!((words(&text), times), ("أنت على شبكة Home", 3));
    assert!(prompt.ends_with(&tongue::again("Arabic")), "{prompt}");
    // still wrong, or no answer any more: the words there are, not a third question
    for lines in [&[read, broken, broken][..], &[read, broken]] {
        let (text, times, _) = asked(request, lines);
        assert_eq!((words(&text), times), ("You are on the network Home.", 3));
    }
}

/// Asked only for other words, Ministral 3 3B wanted to turn the sound on (25.12.2026, asked to
/// turn Bluetooth off): that is not done.
#[test]
fn asked_for_other_words_the_model_does_nothing_more() {
    let read = r#"{"tool":"network_status","args":{}}"#;
    let broken = r#"{"say":"You are on the network Home."}"#;
    let mute = r#"{"tool":"mute","args":{"on":"false"}}"#;
    let model = Script(vec![read, broken, mute, broken].into(), RefCell::default());
    let request = "ما الشبكة التي أستخدمها؟";
    let answer = answer(request, Brain::Local, &model, &Device, &Limits::default());
    assert_eq!(words(&answer.text), "You are on the network Home.");
    let used: Vec<&str> = answer.steps.iter().map(|s| s.tool.as_str()).collect();
    assert_eq!((used, model.1.borrow().len()), (vec!["network_status"], 3));
}

/// After two steps the system's sentence for the last one would leave the first out.
#[test]
fn after_several_steps_the_model_tells_it_itself() {
    let (text, times, _) = asked(
        "Mach den Ton aus und sag mir, wie voll der Akku ist",
        &[
            r#"{"tool":"mute","args":{"on":"true"}}"#,
            r#"{"tool":"battery","args":{}}"#,
            r#"{"say":"The sound is off, the battery has 82 percent."}"#,
            r#"{"say":"Der Ton ist aus, der Akku hat 82 Prozent."}"#,
        ],
    );
    let told = "Der Ton ist aus, der Akku hat 82 Prozent.";
    assert_eq!((words(&text), times), (told, 4));
}
