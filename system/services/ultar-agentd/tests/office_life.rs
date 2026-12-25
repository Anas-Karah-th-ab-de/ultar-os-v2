//! The office service over time and at its edges (bench and stand-ins: `office_bench`): what
//! the helper reaches, a slow program, leaving and being started again, a device without the
//! office suite, the area switched off.

mod log_sink;
mod office_bench;

use office_bench::*;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_bus::messages::agent::{Area, Reach, StepOutcome, ToolRisk};
use ultar_bus::messages::settings::{Changed, SettingValue};
use ultar_svckit::testkit::{wait_until, WAIT};

#[test]
fn what_the_helper_reaches_names_the_documents_and_marks_the_change() {
    let b = bench("agent-office-reach", true, 120, 60_000);
    // what the helper reaches names the area and marks the change as one the person confirms
    let reach = latest::<Reach>(&b.settings, |r| r.areas.len() == Area::ALL.len());
    let area = reach.areas.iter().find(|a| a.area == Area::Documents);
    let area = area.unwrap();
    let tools: Vec<(&str, ToolRisk)> = area
        .tools
        .iter()
        .map(|t| (t.name.as_str(), t.risk))
        .collect();
    let expected = [
        ("office_tools", ToolRisk::Reads),
        ("office_read", ToolRisk::Reads),
        ("office_change", ToolRisk::Confirms),
        // the document apps of the system (OFFEN-PLAN 5.11)
        ("file_open", ToolRisk::Changes),
        ("file_read", ToolRisk::Reads),
        ("file_search", ToolRisk::Reads),
        ("find_documents", ToolRisk::Reads),
        ("find_files", ToolRisk::Reads),
        ("sheet_write", ToolRisk::Confirms),
        ("sheet_add", ToolRisk::Confirms),
        ("doc_insert", ToolRisk::Confirms),
        ("doc_replace", ToolRisk::Confirms),
    ];
    assert_eq!(tools, expected);
    assert!(area.allowed);
}

#[test]
fn a_slow_office_program_is_ended_and_the_helper_says_so() {
    let b = bench("agent-office-slow", true, 120, 400);
    // (the stand-in waits 4 s with every tool on a document of this name)
    std::fs::write(b.world.dir.join("areas/documents/slow.docx"), TEXT).unwrap();
    let began = Instant::now();
    let place = "files://documents/slow.docx";
    let slow = ask(&b, &use_tool("office_read", "docx_get_text", place, "{}"));
    assert_eq!(slow.steps[0].outcome, StepOutcome::Failed);
    assert!(
        began.elapsed() < Duration::from_secs(3),
        "{:?}",
        began.elapsed()
    );
    assert!(told(&b).contains("took too long"), "{}", told(&b));
    // and the service goes on
    let read = ask(&b, &use_tool("office_read", "docx_get_text", PLACE, "{}"));
    assert_eq!(read.steps[0].outcome, StepOutcome::Done);
    // the program was ended: what it would have done after its wait never happens
    std::thread::sleep(Duration::from_millis(4500).saturating_sub(began.elapsed()));
    assert!(!b.world.dir.join("areas/documents/slow.late").exists());
}

#[test]
fn the_office_service_leaves_when_nobody_needs_it_and_is_started_again_for_the_next_call() {
    let b = bench("agent-office-idle", true, 1, 60_000);
    let read = use_tool("office_read", "docx_get_text", PLACE, "{}");
    assert_eq!(ask(&b, &read).steps[0].outcome, StepOutcome::Done);
    assert_eq!(b.seen.starts.load(Ordering::SeqCst), 1);
    // a second without a call: it ends by itself, with success
    let mut code = None;
    assert!(wait_until(WAIT, || {
        let mut office = b.seen.office.lock().unwrap();
        code = office[0]
            .0
            .try_wait()
            .ok()
            .flatten()
            .and_then(|status| status.code());
        code.is_some()
    }));
    assert_eq!(code, Some(0));
    // the next call has it started again
    assert_eq!(ask(&b, &read).steps[0].outcome, StepOutcome::Done);
    assert_eq!(b.seen.starts.load(Ordering::SeqCst), 2);
}

#[test]
fn without_the_office_suite_the_person_gets_a_clear_answer_instead_of_a_wait() {
    let b = bench("agent-office-away", false, 120, 60_000);
    b.seen.confirm.store(true, Ordering::SeqCst);
    for tool in [
        use_tool("office_read", "docx_get_text", PLACE, "{}"),
        use_tool("office_change", "docx_replace_text", PLACE, REPLACE),
        "{\"tool\":\"office_tools\",\"args\":{\"kind\":\"xlsx\"}}".to_owned(),
    ] {
        let began = Instant::now();
        let answer = ask(&b, &tool);
        assert_eq!(answer.steps[0].outcome, StepOutcome::Failed, "{tool}");
        // a text of the catalogue (ar/en/de), not the words of a model
        assert_eq!(answer.text.key, "agent.office.unavailable", "{tool}");
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "{:?}",
            began.elapsed()
        );
    }
    assert_eq!(asked(&b), 0, "nobody confirms what cannot happen");
    assert_eq!(document(&b), TEXT);
}

#[test]
fn the_person_switches_the_documents_area_off() {
    let b = bench("agent-office-off", true, 120, 60_000);
    let off = Changed {
        key: "assistant.reach.documents".into(),
        value: SettingValue::Flag(false),
    };
    b.stand_in.publish(&off).unwrap();
    let closed = |r: &Reach| {
        r.areas
            .iter()
            .any(|a| a.area == Area::Documents && !a.allowed)
    };
    latest::<Reach>(&b.settings, closed);
    b.seen.confirm.store(true, Ordering::SeqCst);
    for tool in [
        use_tool("office_read", "docx_get_text", PLACE, "{}"),
        use_tool("office_change", "docx_replace_text", PLACE, REPLACE),
    ] {
        assert_eq!(
            ask(&b, &tool).steps[0].outcome,
            StepOutcome::NotAllowed,
            "{tool}"
        );
    }
    assert_eq!(
        b.seen.starts.load(Ordering::SeqCst),
        0,
        "the office suite was not even started"
    );
    assert_eq!(asked(&b), 0);
    assert_eq!(document(&b), TEXT);
}
