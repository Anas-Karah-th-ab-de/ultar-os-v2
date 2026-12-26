//! A change of a document the model has to guess the arguments for (Gerätelauf 24.12.2026:
//! "write 42 into D5 of excel-like.xlsx", four guesses, four questions, four failures): what
//! does not fit goes back to the model with what the office program takes, and nobody is asked;
//! what fits is asked once; what fails after a yes is asked at most once more.
//!
//! Bench and stand-ins: `office_bench` – a real bus, the real helper and office service, a
//! stand-in for the office program that describes its tools as the real one does.

mod log_sink;
mod office_bench;

use office_bench::*;
use std::sync::atomic::Ordering;
use ultar_bus::messages::agent::StepOutcome;
use ultar_bus::TextArg;

const BOOK: &str = "files://documents/excel-like.xlsx";
const SHEETS: &str = "[Daten]\n[Zweites]\n";

fn book(b: &Bench) -> std::path::PathBuf {
    b.world.dir.join("areas/documents/excel-like.xlsx")
}

fn set_cells(args: &str) -> String {
    use_tool("office_change", "xlsx_set_cells", BOOK, args)
}

fn say(words: &str) -> String {
    format!("{{\"say\":\"{words}\"}}")
}

fn copies(b: &Bench) -> usize {
    let kept = std::fs::read_dir(b.world.dir.join("office-data/backups"));
    kept.map_or(0, |entries| entries.count())
}

/// What the model was told in the turn that began `ago` prompts before the last.
fn earlier(b: &Bench, ago: usize) -> String {
    let prompts = b.seen.prompts.lock().unwrap();
    prompts[prompts.len() - 1 - ago].clone()
}

#[test]
fn guessed_arguments_go_back_to_the_model_and_nobody_is_asked() {
    let b = bench("agent-office-guess", true, 120, 60_000);
    std::fs::write(book(&b), SHEETS).unwrap();
    // the person would say yes to everything
    b.seen.confirm.store(true, Ordering::SeqCst);
    let answer = ask_all(
        &b,
        &[
            set_cells("{\"cells\":[{\"col\":4,\"row\":5,\"value\":42}]}"),
            set_cells("{\"range\":\"D5\",\"values\":[[42]]}"),
            // the right form, but the sheet has another name
            set_cells("{\"range\":\"D5\",\"sheet\":\"Sheet1\",\"values\":[[42]]}"),
            set_cells("{\"range\":\"D5\",\"sheet\":\"Daten\",\"values\":[[42]]}"),
            say("42 is in D5"),
        ],
    );
    let outcomes: Vec<StepOutcome> = answer.steps.iter().map(|s| s.outcome).collect();
    let failed = StepOutcome::Failed;
    assert_eq!(outcomes, [failed, failed, failed, StepOutcome::Done]);
    let first = earlier(&b, 3);
    for part in [
        "there is no argument \"cells\"",
        "\"sheet\" is missing",
        "\"Daten\", \"Zweites\"",
        "xlsx_set_cells takes: {",
    ] {
        assert!(first.contains(part), "{part}: {first}");
    }
    assert!(earlier(&b, 1).contains("no sheet \"Sheet1\""));
    // asked once, for the call that can happen; saved once, with one copy of the old workbook
    let asked = b.seen.asked_to_confirm.lock().unwrap().clone();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let right = "{\"range\":\"D5\",\"sheet\":\"Daten\",\"values\":[[42]]}";
    assert_eq!(asked[0].1[2], TextArg::Verbatim(right.to_owned()));
    let saved = std::fs::read_to_string(book(&b)).unwrap();
    assert_eq!(saved, format!("{SHEETS}Daten!D5=[[42]]\n"));
    assert_eq!(copies(&b), 1);
}

/// A small model copies the words of an example for the sheet, and writes the file's name in
/// large letters (test VM, 25.12.2026): the only sheet is meant, and the person sees its name
/// when they are asked. A sheet the person named stays theirs: when it is not there, nothing is
/// written elsewhere.
#[test]
fn the_only_sheet_is_meant_unless_the_person_named_another() {
    let b = bench("agent-office-sheet", true, 120, 60_000);
    std::fs::write(book(&b), "[Daten]\n").unwrap();
    b.seen.confirm.store(true, Ordering::SeqCst);
    let write = |sheet: &str| {
        let args = format!("{{\"range\":\"D5\",\"sheet\":\"{sheet}\",\"values\":42}}");
        set_cells(&args)
    };
    let copied = write("the name xlsx_list_sheets gives").replace("excel-like", "Excel-Like");
    let words = "Write 42 into D5 of excel-like.xlsx";
    let answer = ask_about(&b, words, &[copied, say("42 is in D5")]);
    assert_eq!(answer.steps[0].outcome, StepOutcome::Done, "{}", told(&b));
    assert_eq!(answer.steps[0].detail, "excel-like.xlsx · D5 · Daten · 42");
    let question = b.seen.asked_to_confirm.lock().unwrap()[0].1.clone();
    assert_eq!(question[1], TextArg::Verbatim(BOOK.to_owned()));
    let right = "{\"range\":\"D5\",\"sheet\":\"Daten\",\"values\":42}";
    assert_eq!(question[2], TextArg::Verbatim(right.to_owned()));

    let words = "Write 42 into D5 of the sheet January in excel-like.xlsx";
    let script = [write("January"), write("Daten"), say("There is only Daten")];
    let answer = ask_about(&b, words, &script);
    assert_eq!(
        answer.text.key, "agent.says",
        "its own words, when it has some"
    );
    assert!(earlier(&b, 1).contains("no sheet \"January\""));
    assert!(told(&b).contains("write nowhere else"), "{}", told(&b));
    // it goes on with another sheet, or has no words: the system's own sentence is the answer
    let gone = |answer: &ultar_bus::messages::agent::Answer| {
        let text = |t: &str| TextArg::Verbatim(t.to_owned());
        let words = ["excel-like.xlsx", "January", "Daten"].map(text).to_vec();
        let key = "agent.tells.no_sheet";
        assert_eq!((&*answer.text.key, &answer.text.args), (key, &words));
    };
    let on = [
        write("January"),
        write("Daten"),
        write("Daten"),
        write("Daten"),
    ];
    let answer = ask_about(&b, words, &on);
    gone(&answer);
    let outcomes: Vec<StepOutcome> = answer.steps.iter().map(|s| s.outcome).collect();
    assert_eq!(
        outcomes,
        [StepOutcome::Failed; 3],
        "told once, then it ends"
    );
    let again = [(); 4].map(|()| write("January"));
    gone(&ask_about(&b, words, &again));
    assert_eq!(asked(&b), 1, "asked for the first only");
    let saved = std::fs::read_to_string(book(&b)).unwrap();
    assert_eq!(saved, "[Daten]\nDaten!D5=42\n");
}

/// "Add a sentence to the letter": a small model does not know the number of the last paragraph
/// and makes up tools (three guesses, no question, nothing written – test VM, 25.12.2026). The
/// end is meant when no other place is named.
#[test]
fn words_without_a_place_go_to_the_end_of_the_letter() {
    let b = bench("agent-office-end", true, 120, 60_000);
    let letter = b.world.dir.join("areas/documents/a.docx");
    b.seen.confirm.store(true, Ordering::SeqCst);
    for (tool, args) in [
        ("docx_insert_paragraph", "{\"text\":\"Best wishes\"}"),
        (
            "docx_append_text",
            "{\"position\":\"end\",\"text\":\"Best wishes\"}",
        ),
    ] {
        std::fs::write(&letter, "Dear Amal,\nthe price is 10.").unwrap();
        let answer = ask(&b, &use_tool("office_change", tool, PLACE, args));
        assert_eq!(answer.steps[0].outcome, StepOutcome::Done, "{}", told(&b));
        assert_eq!(answer.steps[0].detail, "a.docx · Best wishes");
        assert_eq!(document(&b), "Dear Amal,\nthe price is 10.\nBest wishes");
    }
    // the person saw the tool that is there, with the number of the paragraph
    let question = b.seen.asked_to_confirm.lock().unwrap()[1].1.clone();
    let right = "{\"paragraph\":1,\"position\":\"after\",\"text\":\"Best wishes\"}";
    assert_eq!(
        question[0],
        TextArg::Verbatim("docx_insert_paragraph".to_owned())
    );
    assert_eq!(question[2], TextArg::Verbatim(right.to_owned()));
    // another place is not the end: the model is told what is wrong, and nobody is asked
    let start = "{\"at\":\"start\",\"text\":\"Best wishes\"}";
    let answer = ask(
        &b,
        &use_tool("office_change", "docx_add_text", PLACE, start),
    );
    assert_eq!(answer.steps[0].outcome, StepOutcome::Failed);
    let known = "the nearest are docx_replace_text, docx_insert_text";
    assert!(told(&b).contains(known), "{}", told(&b));
    assert_eq!(asked(&b), 2);
}

#[test]
fn a_document_that_is_not_there_and_the_wrong_door_ask_nobody_either() {
    let b = bench("agent-office-door", true, 120, 60_000);
    b.seen.confirm.store(true, Ordering::SeqCst);
    let gone = "files://documents/none.docx";
    for (step, told_so) in [
        (
            use_tool("office_change", "docx_replace_text", gone, REPLACE),
            "file_not_found",
        ),
        (
            use_tool("office_change", "docx_get_text", PLACE, "{}"),
            "use it with office_read",
        ),
        (
            use_tool("office_change", "docx_make_coffee", PLACE, "{}"),
            "no tool docx_make_coffee",
        ),
        (
            use_tool("office_change", "docx_replace_text", "", REPLACE),
            "place is missing",
        ),
        (
            use_tool("office_read", "docx_find_text", PLACE, "{\"find\":\"10\"}"),
            "\"query\" is missing",
        ),
    ] {
        let answer = ask(&b, &step);
        assert_eq!(answer.steps[0].outcome, StepOutcome::Failed, "{step}");
        assert!(told(&b).contains(told_so), "{told_so}: {}", told(&b));
    }
    assert_eq!(asked(&b), 0);
    assert!(changing(&b).is_empty());
    // the whole of one tool, for a model that asks before it guesses
    let one = "{\"tool\":\"office_tools\",\"args\":{\"kind\":\"xlsx_set_cells\"}}";
    assert_eq!(ask(&b, one).steps[0].outcome, StepOutcome::Done);
    assert!(told(&b).contains("(office_change)") && told(&b).contains("\"range\""));
}

#[test]
fn after_two_failures_the_person_is_not_asked_a_third_time() {
    let b = bench("agent-office-vain", true, 120, 60_000);
    b.seen.confirm.store(true, Ordering::SeqCst);
    // the arguments fit, but the program refuses the change itself
    let refused = |with: &str| {
        let args = format!("{{\"find\":\"fake_refuse\",\"replace\":\"{with}\"}}");
        use_tool("office_change", "docx_replace_text", PLACE, &args)
    };
    let script = [
        refused("a"),
        refused("b"),
        refused("c"),
        say("It did not work: the document is protected"),
    ];
    let answer = ask_all(&b, &script);
    assert_eq!(answer.steps.len(), 3);
    assert!(answer
        .steps
        .iter()
        .all(|s| s.outcome == StepOutcome::Failed));
    assert_eq!(asked(&b), 2, "asked twice, not a third time");
    // the model had the program's own words before it answered, and no tool any more
    let last = told(&b);
    assert!(last.contains("the document is protected"), "{last}");
    assert!(last.contains("not asked a third time") && last.contains("No more tools"));
    assert_eq!(
        answer.text.args.first(),
        Some(&TextArg::Verbatim(
            "It did not work: the document is protected".to_owned()
        ))
    );
    assert_eq!((document(&b).as_str(), copies(&b)), (TEXT, 0));
    // a model that says nothing then: the sentence of the catalogue
    let answer = ask_all(&b, &script[..3]);
    assert_eq!(answer.text.key, "agent.tried");
    // the next request asks again
    assert_eq!(asked(&b), 4);
}
