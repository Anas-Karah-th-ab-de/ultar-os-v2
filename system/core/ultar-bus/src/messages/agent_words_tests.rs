//! Tests of how an answer is shown (`agent_words.rs`).

use super::*;

fn shown(words: &str) -> Vec<(String, bool)> {
    let blocks = blocks(words).into_iter();
    blocks.map(|block| (block.text, block.strong)).collect()
}

fn one(words: &str) -> String {
    let blocks = blocks(words);
    assert_eq!(blocks.len(), 1, "{blocks:?}");
    assert!(!blocks[0].strong, "{blocks:?}");
    blocks[0].text.clone()
}

/// The answer of the device's run (Qwen3.6-35B, German), shortened.
#[test]
fn an_answer_full_of_markdown_reads_as_text() {
    let words = "## Apps für Tabellen\n\nDu hast **sheet** und:\n\n- **Ultar Office** – `.xlsx`\n\
                 - *Editor*\n\n| App | Datei |\n|---|:---:|\n| sheet | `.csv` |\n| doc | .docx |\n\
                 ---\nMehr: [Handbuch](https://ultar.example/h)";
    let expected = [
        ("Apps für Tabellen", true),
        ("Du hast sheet und:", false),
        ("• Ultar Office – .xlsx\n• Editor", false),
        ("App · Datei", true),
        ("sheet · .csv\ndoc · .docx", false),
        ("Mehr: Handbuch (https://ultar.example/h)", false),
    ];
    let expected: Vec<(String, bool)> = expected.map(|(t, s)| (t.to_owned(), s)).to_vec();
    assert_eq!(shown(words), expected);
    assert!(plain(words).starts_with("Apps für Tabellen\nDu hast sheet und:\n• Ultar Office"));
}

#[test]
fn what_is_meant_as_it_stands_stays() {
    for text in [
        "3 * 4 = 12",
        "2**3 = 8",
        "2 ** 3 = 8",
        "snake_case und my_file_name.txt",
        "*.txt und *.pdf",
        "a * b * c",
        "#1 ist kein Titel",
        "Quelle [1] und [2], siehe [3]",
        "a | b",
        "5 - 3",
        "1. Erstens",
        "__init__",
        "„Zitat“ – ‚innen‘",
        "أهلًا * وسهلًا",
    ] {
        assert_eq!(one(text), text);
    }
    assert_eq!(one("`**kwargs` und `a_b`"), "**kwargs und a_b");
    let code = "```rust\nlet a = b * c;\n    // **x**\n\n```\nEnde";
    let expected = [
        ("let a = b * c;\n    // **x**".to_owned(), false),
        ("Ende".to_owned(), false),
    ];
    assert_eq!(shown(code), expected);
}

#[test]
fn signs_around_words_go_in_every_script() {
    for (words, text) in [
        ("**fett**, *schräg* und _auch_.", "fett, schräg und auch."),
        ("Das ist **sehr** wichtig!", "Das ist sehr wichtig!"),
        ("(**App**)", "(App)"),
        ("***beides***", "beides"),
        ("هذا **مهم** جدًا", "هذا مهم جدًا"),
        ("> Zitat **a**", "Zitat a"),
        ("* Punkt", "• Punkt"),
        ("  - innen", "  • innen"),
        (
            "[https://a.example](https://a.example)",
            "https://a.example",
        ),
        // still being written: what begins has no end yet
        ("Das ist **wicht", "Das ist wicht"),
        ("Du hast **", "Du hast **"),
    ] {
        let blocks = blocks(words);
        assert_eq!(blocks.len(), 1, "{words}");
        assert_eq!(blocks[0].text, text, "{words}");
    }
    for heading in ["# Titel", "### Titel ###", "**Titel**"] {
        assert_eq!(shown(heading), [("Titel".to_owned(), true)], "{heading}");
    }
    assert_eq!(shown("**a** und **b**"), [("a und b".to_owned(), false)]);
}

#[test]
fn broken_and_empty_texts_do_no_harm() {
    for words in [
        "", "\n\n", "**", "****", "|", "||", "|-|", "```", "`", "[", "[](", "[a](b", "*", "_",
    ] {
        let _ = plain(words);
    }
    assert!(blocks("|---|\n---\n\n").is_empty());
    assert_eq!(plain("a\r\nb"), "a\nb");
}

#[test]
fn an_answer_keeps_its_sources_and_its_warning() {
    let words = |text: &str| TextArg::Verbatim(text.to_owned());
    let said = Text::key("agent.says_sources")
        .with(words("**10** Euro [1]"))
        .with(TextArg::Key("agent.sources".into()))
        .with(words("[1] a.pdf"));
    assert_eq!(words_of(&said), Some("**10** Euro [1]"));
    assert_eq!(plain_text(&said).args[0], words("10 Euro [1]"));
    let rest = beside(&said).unwrap();
    assert_eq!(
        (rest.args[0].clone(), &rest.args[1..]),
        (words(""), &said.args[1..])
    );
    assert_eq!(beside(&Text::key("agent.says").with(words("a"))), None);
    // as a surface shows it: the words, then the sources
    let say = |text: &Text| {
        let arg = |arg: &TextArg| match arg {
            TextArg::Verbatim(text) | TextArg::Key(text) => text.clone(),
            TextArg::Number(number) => number.to_string(),
        };
        text.args.iter().map(arg).collect::<Vec<_>>().join(" ")
    };
    let part = |text: &str, strong| Block {
        text: text.to_owned(),
        strong,
    };
    let mut said = said;
    said.args[0] = words("# Preis\n**10** Euro [1]");
    let expected = [
        part("Preis", true),
        part("10 Euro [1]", false),
        part("agent.sources [1] a.pdf", false),
    ];
    assert_eq!(parts(&said, &say), expected);
    let done = Text::key("agent.reminder").with(words("*a*"));
    assert_eq!(parts(&done, &say), [part("*a*", false)]);
    // a sentence of the helper has names in it, no words of a model
    let name = Text::key("agent.reminder").with(words("*a*"));
    assert_eq!((words_of(&name), plain_text(&name)), (None, name.clone()));
}

#[test]
fn a_request_is_judged_by_its_answer() {
    let step = |outcome| Step {
        tool: "file_read".into(),
        outcome,
        area: Default::default(),
        detail: String::new(),
        why: Default::default(),
    };
    let (done, failed) = (step(StepOutcome::Done), step(StepOutcome::Failed));
    let asked = step(StepOutcome::NotConfirmed);
    let says = Text::key("agent.says_sources").with(TextArg::Verbatim("Seite 2".into()));
    let how = |said: Option<&Text>, steps: &[&Step]| {
        let steps: Vec<Step> = steps.iter().map(|s| (*s).clone()).collect();
        verdict(said, &steps)
    };
    // the first way failed, the second worked, and the question was answered
    assert_eq!(how(Some(&says), &[&failed, &done]), Some(StepOutcome::Done));
    assert_eq!(
        how(Some(&says), &[&done, &failed]),
        Some(StepOutcome::Failed)
    );
    assert_eq!(
        how(Some(&says), &[&done, &asked]),
        Some(StepOutcome::NotConfirmed)
    );
    assert_eq!(how(Some(&says), &[]), None, "it only answered");
    // the helper's own sentences say it themselves
    for (key, outcome) in [
        ("agent.done", Some(StepOutcome::Done)),
        ("agent.tried", Some(StepOutcome::Failed)),
        ("agent.model.memory", Some(StepOutcome::Failed)),
        ("agent.model_silent", Some(StepOutcome::Failed)),
        ("agent.office.unavailable", Some(StepOutcome::Failed)),
        ("agent.act_off", Some(StepOutcome::NotAllowed)),
        ("agent.stopped", None),
    ] {
        assert_eq!(
            how(Some(&Text::key(key)), &[&done, &failed, &done]),
            outcome,
            "{key}"
        );
    }
}
