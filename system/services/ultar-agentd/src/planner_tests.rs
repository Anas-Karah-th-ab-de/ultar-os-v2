//! The planner against scripts: it helps on, it ends, and it never leads around the person.

use super::*;
use crate::model::Thinker;
use crate::session::answer;
use crate::tools::Toolbox;
use std::cell::RefCell;
use ultar_bus::messages::agent::{Answer, Brain};

/// A model that answers from a script and keeps what it was told.
struct Script {
    lines: RefCell<Vec<String>>,
    told: RefCell<Vec<String>>,
}

fn script(lines: &[&str]) -> Script {
    Script {
        lines: RefCell::new(lines.iter().map(|l| (*l).to_owned()).collect()),
        told: RefCell::default(),
    }
}

impl Thinker for Script {
    fn think(&self, _: &str, prompt: &str) -> Option<String> {
        self.told.borrow_mut().push(prompt.to_owned());
        let mut lines = self.lines.borrow_mut();
        (!lines.is_empty()).then(|| lines.remove(0))
    }
}

/// Tools of which some fail or are refused by the person.
#[derive(Default)]
struct Device {
    fails: Vec<&'static str>,
    refused: Vec<&'static str>,
    used: RefCell<Vec<String>>,
}

impl Toolbox for Device {
    fn run(&self, call: &Call) -> Outcome {
        self.used.borrow_mut().push(call.tool.clone());
        if self.fails.contains(&&*call.tool) {
            (StepOutcome::Failed, "the service did not answer".to_owned())
        } else if self.refused.contains(&&*call.tool) {
            (StepOutcome::NotConfirmed, "the person said no".to_owned())
        } else {
            (StepOutcome::Done, "ok".to_owned())
        }
    }
    fn audit(&self, _: &crate::audit::Entry) -> bool {
        true
    }
}

fn ask(model: &Script, device: &Device, limits: &Limits) -> Answer {
    ask_for("do it", model, device, limits)
}

fn ask_for(request: &str, model: &Script, device: &Device, limits: &Limits) -> Answer {
    answer(request, Brain::Local, model, device, limits)
}

fn words(a: &Answer) -> String {
    format!("{:?}", a.text)
}

#[test]
fn a_bare_no_is_sent_back_once_and_the_second_answer_stands() {
    let model = script(&[
        r#"{"say":"I cannot help with that."}"#,
        r#"{"say":"A mutex lets one thread in at a time."}"#,
    ]);
    let a = ask(&model, &Device::default(), &Limits::default());
    assert!(words(&a).contains("one thread"));
    assert!(model.told.borrow()[1].contains(TRY));
    // a model that has a reason to say no keeps it: it is asked once more, never pressed
    let firm = script(&[
        r#"{"say":"Ich kann dabei nicht helfen."}"#,
        r#"{"say":"Ich kann dabei nicht helfen: das würde jemandem schaden."}"#,
        r#"{"say":"never read"}"#,
    ]);
    let german = "mach das bitte";
    let b = ask_for(german, &firm, &Device::default(), &Limits::default());
    assert!(words(&b).contains("schaden"));
    assert_eq!(firm.lines.borrow().len(), 1);
}

/// G1, 26.12.2026: the sentence was asked for, the file was found – and the answer was whether it
/// should be written. The person has said what they want; their yes is asked for by the system.
#[test]
fn who_asked_for_something_is_not_asked_in_words_whether_it_should_be_done() {
    let request = "Füge am Ende von brief.docx den Satz an: Grüße aus Ultar.";
    let found = r#"{"tool":"find_files","args":{"name":"brief.docx"}}"#;
    let asks = r#"{"say":"Soll ich den Satz am Ende von brief.docx einfügen?"}"#;
    let writes = r#"{"tool":"doc_insert","args":{"place":"files://documents/brief.docx","text":"Grüße aus Ultar."}}"#;
    let device = Device::default();
    let told = r#"{"say":"Der Satz steht jetzt im Brief."}"#;
    let model = script(&[found, asks, writes, told]);
    let a = ask_for(request, &model, &device, &Limits::default());
    assert_eq!(*device.used.borrow(), ["find_files", "doc_insert"]);
    assert!(words(&a).contains("steht jetzt"));
    assert!(model.told.borrow()[2].contains(leave::DO_IT));
    // it is told once: a model that has a reason to ask again is heard
    let firm = script(&[asks, asks, writes]);
    let b = ask_for(request, &firm, &Device::default(), &Limits::default());
    assert!(words(&b).contains("Soll ich"));
    assert_eq!(firm.lines.borrow().len(), 1);
    // what the person refused is not pressed on them, and what is done may be followed by an offer
    let refuses = Device {
        refused: vec!["doc_insert"],
        ..Device::default()
    };
    for device in [refuses, Device::default()] {
        let model = script(&[writes, asks, writes]);
        let c = ask_for(request, &model, &device, &Limits::default());
        assert!(words(&c).contains("Soll ich"));
        assert_eq!(*device.used.borrow(), ["doc_insert"]);
    }
}

#[test]
fn a_no_is_recognised_in_three_languages_and_an_answer_is_not_mistaken_for_one() {
    for no in [
        "I can’t do that.",
        "Das kann ich leider nicht.",
        "عذراً، لا يمكنني فعل ذلك.",
        "لا أستطيع المساعدة في هذا",
    ] {
        assert!(gives_up(no), "{no}");
    }
    for yes in [
        "Wi-Fi is on.",
        "Das WLAN ist an. Mehr kann ich nicht sehen.",
        "دمشق هي عاصمة سوريا.",
        "",
    ] {
        assert!(!gives_up(yes), "{yes}");
    }
    let long = format!(
        "I cannot say for sure. {}",
        "But here is what is known. ".repeat(20)
    );
    assert!(!gives_up(&long));
}

#[test]
fn a_failed_tool_names_the_other_ways_and_the_work_goes_on() {
    let device = Device {
        fails: vec!["office_read"],
        ..Device::default()
    };
    let model = script(&[
        r#"{"tool":"office_read","args":{"tool":"docx_get_text","place":"files://documents/a.docx"}}"#,
        r#"{"tool":"file_read","args":{"place":"files://documents/a.docx"}}"#,
        r#"{"say":"It is a letter."}"#,
    ]);
    let a = ask(&model, &device, &Limits::default());
    assert_eq!(*device.used.borrow(), ["office_read", "file_read"]);
    assert!(words(&a).contains("letter"));
    assert!(model.told.borrow()[1].contains("Other tools for the same: find_files, file_read"));
}

/// The rule of the module: refused or closed is not a failure, no way around is named.
#[test]
fn no_way_around_the_person_is_ever_named() {
    let model = script(&[
        r#"{"tool":"office_change","args":{"tool":"docx_replace_text"}}"#,
        r#"{"say":"I left the document as it was."}"#,
    ]);
    let device = Device {
        refused: vec!["office_change"],
        ..Device::default()
    };
    let a = ask(&model, &device, &Limits::default());
    let told = model.told.borrow()[1].clone();
    assert!(
        told.contains("did not agree") && !told.contains("doc_replace"),
        "{told}"
    );
    // the plain answer is not sent back: the person knows what they refused
    assert!(words(&a).contains("left the document"));

    let read_only = Limits {
        read_only: true,
        ..Limits::default()
    };
    let model = script(&[r#"{"tool":"wifi","args":{"on":true}}"#, r#"{"say":"ok"}"#]);
    let device = Device::default();
    ask(&model, &device, &read_only);
    assert!(device.used.borrow().is_empty());
    assert!(model.told.borrow()[1].contains("Do not look for a way around"));
    // and what is closed or missing is never proposed
    for t in TOOLS {
        for other in others(t.name, &read_only, false) {
            let tool = tools::find(other).unwrap();
            assert!(read_only.closes(tool).is_none(), "{} -> {other}", t.name);
        }
    }
    let gone = Limits {
        missing: vec!["file_read", "file_search", "file_open"],
        ..Limits::default()
    };
    assert_eq!(others("office_read", &gone, false), ["find_files"]);
    assert!(instead("office_read", &gone, false).is_empty());
    assert!(!instead("office_change", &Limits::default(), false).contains(&"office_tools"));
}

/// Gerätelauf 24.12.2026: "read plain3.pdf from the USB drive" – two reads failed, then the model
/// looked at the storage twice, and its free space was the answer.
#[test]
fn what_was_looked_at_after_a_failure_is_not_the_answer() {
    let device = Device {
        fails: vec!["office_read"],
        ..Device::default()
    };
    let read = |place: &str| {
        format!(r#"{{"tool":"office_read","args":{{"tool":"docx_get_text","place":"{place}"}}}}"#)
    };
    let (one, two) = (
        read("files://home/usb/a.pdf"),
        read("files://home/USB/a.pdf"),
    );
    let storage = r#"{"tool":"storage","args":{}}"#;
    let lost = [one.as_str(), two.as_str(), storage, storage];
    let model = script(
        &[
            &lost[..],
            &[r#"{"say":"I did not find a.pdf on the drive."}"#],
        ]
        .concat(),
    );
    let a = ask(&model, &device, &Limits::default());
    assert!(words(&a).contains("did not find"), "{a:?}");
    assert_eq!(
        *device.used.borrow(),
        ["office_read", "office_read", "storage"]
    );
    assert!(model.told.borrow().last().unwrap().contains(CLOSE));
    // a model that has no words then: the helper says itself that it did not work
    let b = ask(&script(&lost), &device, &Limits::default());
    assert_eq!(b.text.key, "agent.tried");
    // another reader that worked is the way: what it read is the answer, as before
    let file = r#"{"tool":"file_read","args":{"place":"files://documents/a.docx"}}"#;
    let c = ask(
        &script(&[one.as_str(), file, file]),
        &device,
        &Limits::default(),
    );
    assert_eq!(c.text.key, "agent.says_sources");
    assert_eq!(
        c.text.args[0],
        ultar_bus::TextArg::Verbatim("ok".to_owned())
    );
}

/// Test device, 25.12.2026: "write 42 in D5" failed, the model asked twice for the list of the
/// office tools, and the person read that list as the answer.
#[test]
fn a_list_of_tools_is_never_the_answer() {
    let device = || Device {
        fails: vec!["office_change"],
        ..Device::default()
    };
    let change = r#"{"tool":"office_change","args":{"tool":"xlsx_set_cells"}}"#;
    let list = r#"{"tool":"office_tools","args":{"kind":"xlsx"}}"#;
    let write = r#"{"tool":"sheet_write","args":{"range":"D5","values":"42"}}"#;
    let done = r#"{"say":"D5 is 42."}"#;
    // told once that it has the list, the model does the work
    let (one, model) = (device(), script(&[change, list, list, write, done]));
    let a = ask(&model, &one, &Limits::default());
    assert!(words(&a).contains("D5 is 42."), "{a:?}");
    let used = ["office_change", "office_tools", "sheet_write"];
    assert_eq!(*one.used.borrow(), used);
    assert!(model.told.borrow().iter().any(|t| t.contains(HAVE_IT)));
    // it goes on asking, with or without a failure before: its last words, or the helper's own
    for asks in [&[change, list, list, list, list][..], &[list; 4]] {
        let b = ask(&script(asks), &device(), &Limits::default());
        assert_eq!(b.text.key, "agent.tried", "{asks:?}");
    }
}

/// The second look into the handbook says where else the answer may be; the first does not.
#[test]
fn the_handbook_is_not_asked_again_and_again() {
    let look = |topic: &str| format!(r#"{{"tool":"help","args":{{"topic":"{topic}"}}}}"#);
    let (one, two) = (look("door code"), look("when does the code change"));
    let recall = r#"{"tool":"recall","args":{"about":"code"}}"#;
    let model = script(&[&one, &two, recall, r#"{"say":"In May."}"#]);
    let device = Device::default();
    let a = ask(&model, &device, &Limits::default());
    assert!(words(&a).contains("In May."), "{a:?}");
    assert_eq!(*device.used.borrow(), ["help", "help", "recall"]);
    let told = model.told.borrow();
    let hints = |n: usize| told[n].matches(HANDBOOK.trim_end()).count();
    assert_eq!([hints(1), hints(2)], [0, 1]);
}

/// The volume could not be set: how loud it is now is not the answer to that.
#[test]
fn looking_is_not_doing() {
    let device = Device {
        fails: vec!["set_volume"],
        ..Device::default()
    };
    let set = r#"{"tool":"set_volume","args":{"percent":"40"}}"#;
    let look = r#"{"tool":"sound_status","args":{}}"#;
    let said = r#"{"say":"The volume could not be set."}"#;
    let model = script(&[set, look, look, said]);
    let a = ask(&model, &device, &Limits::default());
    assert!(words(&a).contains("could not be set"), "{a:?}");
    assert!(model.told.borrow().last().unwrap().contains(CLOSE));
}

/// What the person agreed to and what is done is not asked for again, however the model writes
/// it (test VM, 25.12.2026: "D5 = 42" twice, and "it did not work" in the end); a second row is.
#[test]
fn a_done_change_is_not_asked_for_twice() {
    let office = |tool: &str, args: &str| {
        let place = "files://documents/a.xlsx";
        format!(
            r#"{{"tool":"office_change","args":{{"tool":"{tool}","place":"{place}","args":{args}}}}}"#
        )
    };
    let set = |value: &str| {
        let args = format!(r#"{{"sheet":"A","range":"D5","values":{value}}}"#);
        office("xlsx_set_cells", &args)
    };
    let list = r#"{"tool":"office_tools","args":{"kind":"xlsx"}}"#;
    let said = r#"{"say":"D5 is 42 now."}"#;
    let model = script(&[&set("42"), list, &set(r#"[["42"]]"#), said]);
    let device = Device::default();
    let a = ask(&model, &device, &Limits::default());
    assert!(words(&a).contains("D5 is 42 now."), "{a:?}");
    assert_eq!(*device.used.borrow(), ["office_change", "office_tools"]);
    let told = model.told.borrow();
    assert!(told[1].contains(DONE.trim_end()) && told[3].contains(DONE_ALREADY));

    // a model that does not listen ends the request, with what is done
    let deaf = script(&[&set("42"), list, &set("42"), &set("42"), said]);
    let a = ask(&deaf, &Device::default(), &Limits::default());
    assert_eq!((a.text.key.as_str(), a.steps.len()), ("agent.done", 2));

    // another value, and a second row like the first, are new
    let row = office("xlsx_insert_rows", r#"{"sheet":"A","row":5,"count":1}"#);
    let model = script(&[&set("42"), &set("43"), &row, list, &row, said]);
    let device = Device::default();
    ask(&model, &device, &Limits::default());
    assert_eq!(device.used.borrow().len(), 5);
}

/// The person agreed twice in vain: no tool is tried any more, whatever the model still wants.
#[test]
fn asked_enough_ends_the_work() {
    struct Vain;
    impl Toolbox for Vain {
        fn run(&self, _: &Call) -> Outcome {
            (StepOutcome::Failed, tools::ASKED_ENOUGH.to_owned())
        }
        fn audit(&self, _: &crate::audit::Entry) -> bool {
            true
        }
    }
    let change = r#"{"tool":"sheet_write","args":{"place":"files://documents/a.csv"}}"#;
    let model = script(&[change, r#"{"say":"It did not work."}"#, change]);
    let a = answer("do it", Brain::Local, &model, &Vain, &Limits::default());
    assert_eq!(
        (a.steps.len(), words(&a).contains("did not work")),
        (1, true)
    );
    let told = model.told.borrow()[1].clone();
    assert!(
        told.contains(CLOSE) && !told.contains("Other tools"),
        "{told}"
    );
}

/// The helper installs nothing (OFFEN-PLAN 5.5a): the model offers the page, not the installing.
#[test]
fn what_the_store_found_is_offered_as_a_page_of_the_store() {
    let model = script(&[
        r#"{"tool":"store_search","args":{"words":"tables"}}"#,
        r#"{"say":"There is the app sheet. Shall I open its page in the Store?"}"#,
    ]);
    ask(&model, &Device::default(), &Limits::default());
    assert!(model.told.borrow()[1].contains(STORE));
    let rules = crate::model::system_prompt(&Limits::default());
    assert!(rules.contains("offer to open its page there"));
}

#[test]
fn an_invented_tool_gets_the_nearest_real_ones() {
    let l = Limits::default();
    assert_eq!(nearest("volume_set", &l, false)[0], "set_volume");
    assert_eq!(nearest("list_app", &l, false)[0], "list_apps");
    assert!(nearest("read_file", &l, false).contains(&"file_read"));
    assert!(nearest("quux", &l, false).is_empty());
    // the workshop's tools are not told before it is open
    assert!(!nearest("code_reads", &l, false).contains(&"code_read"));
    assert!(nearest("code_reads", &l, true).contains(&"code_read"));
}

#[test]
fn every_other_way_is_a_real_tool() {
    for t in TOOLS {
        for workshop in [false, true] {
            for other in others(t.name, &Limits::default(), workshop) {
                assert!(tools::find(other).is_some() && other != t.name, "{other}");
            }
        }
    }
}

#[test]
fn progress_earns_steps_and_the_end_is_an_answer() {
    // twelve different things that work: more than the steps a request starts with
    let mut lines: Vec<String> = (0..12)
        .map(|i| format!(r#"{{"tool":"set_volume","args":{{"percent":{i}}}}}"#))
        .collect();
    lines.push(r#"{"say":"all twelve"}"#.to_owned());
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let a = ask(&script(&lines), &Device::default(), &Limits::default());
    assert_eq!(a.steps.len(), 12);
    assert!(words(&a).contains("all twelve"));
    // it ends all the same, and then the model tells what there is
    let mut lines: Vec<String> = (0..MOST_STEPS)
        .map(|i| format!(r#"{{"tool":"set_volume","args":{{"percent":{i}}}}}"#))
        .collect();
    lines.push(r#"{"say":"this far"}"#.to_owned());
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let model = script(&lines);
    let b = ask(&model, &Device::default(), &Limits::default());
    assert_eq!(b.steps.len(), MOST_STEPS);
    assert!(words(&b).contains("this far"));
    assert!(model.told.borrow().last().unwrap().contains(CLOSE));
}

#[test]
fn failures_in_a_row_end_the_search_and_nothing_failed_is_called_done() {
    let device = Device {
        fails: vec!["wifi", "eject", "flow_run", "media", "mute"],
        ..Device::default()
    };
    let model = script(&[
        r#"{"tool":"wifi","args":{"on":true}}"#,
        r#"{"tool":"eject","args":{"drive":"x"}}"#,
        r#"{"tool":"flow_run","args":{"name":"x"}}"#,
        r#"{"tool":"media","args":{"button":"next"}}"#,
        r#"{"say":"None of it worked."}"#,
    ]);
    let a = ask(&model, &device, &Limits::default());
    assert_eq!(a.steps.len(), STUCK);
    assert!(words(&a).contains("None of it"));
    // "done" after a failed change is questioned once
    let model = script(&[
        r#"{"tool":"mute","args":{"on":true}}"#,
        r#"{"say":"The sound is off."}"#,
        r#"{"say":"The sound could not be switched off."}"#,
    ]);
    let b = ask(&model, &device, &Limits::default());
    assert!(words(&b).contains("could not"));
    assert!(model.told.borrow()[2].contains("did not work: mute"));
}

#[test]
fn a_plan_is_kept_and_shown_again() {
    let model = script(&[
        r#"{"plan":["look at the network","switch Wi-Fi on","  "]}"#,
        r#"{"tool":"network_status","args":{}}"#,
        r#"{"tool":"wifi","args":{"on":true}}"#,
        r#"{"say":"online"}"#,
    ]);
    let a = ask(&model, &Device::default(), &Limits::default());
    assert_eq!(a.steps.len(), 2);
    let told = model.told.borrow();
    assert!(told[2].contains("(1) look at the network (2) switch Wi-Fi on -"));
    // a model that only ever plans ends too
    let endless = script(&[r#"{"plan":["think"]}"#; 40]);
    let b = ask(&endless, &Device::default(), &Limits::default());
    assert_eq!(b.steps.len(), 0);
    assert_eq!(b.text.key, "agent.too_many_steps");
}

/// Real model, 23.12.2026: of four things planned it did three and said nothing of the fourth.
#[test]
fn a_step_of_the_plan_that_was_left_out_is_asked_for() {
    let model = script(&[
        r#"{"plan":["Wi-Fi on","open the browser"]}"#,
        r#"{"tool":"wifi","args":{"on":true}}"#,
        r#"{"say":"Wi-Fi is on."}"#,
        r#"{"tool":"open_app","args":{"app":"browser"}}"#,
        r#"{"say":"Wi-Fi is on and the browser is open."}"#,
    ]);
    let device = Device::default();
    let a = ask(&model, &device, &Limits::default());
    assert_eq!(*device.used.borrow(), ["wifi", "open_app"]);
    assert!(words(&a).contains("browser is open"));
    // a plan with more words than work is asked about once, then the answer stands
    let model = script(&[
        r#"{"plan":["look","think","answer"]}"#,
        r#"{"tool":"battery","args":{}}"#,
        r#"{"say":"82 percent"}"#,
        r#"{"say":"82 percent, nothing else to do"}"#,
    ]);
    let b = ask(&model, &Device::default(), &Limits::default());
    assert!(words(&b).contains("nothing else"));
}

/// Ultar Office is away and no other way works: the translated sentence, not a model's guess.
#[test]
fn without_office_and_another_way_the_clear_sentence_stays() {
    struct Away;
    impl Toolbox for Away {
        fn run(&self, call: &Call) -> Outcome {
            match call.tool.as_str() {
                "office_read" => (StepOutcome::Failed, tools::OFFICE_AWAY.to_owned()),
                _ => (StepOutcome::Failed, "no answer".to_owned()),
            }
        }
        fn audit(&self, _: &crate::audit::Entry) -> bool {
            true
        }
    }
    let model = script(&[
        r#"{"tool":"office_read","args":{"tool":"docx_get_text"}}"#,
        r#"{"tool":"file_read","args":{"place":"files://documents/a.docx"}}"#,
        r#"{"say":"Something went wrong."}"#,
    ]);
    let a = answer("read it", Brain::Local, &model, &Away, &Limits::default());
    assert_eq!(
        (a.steps.len(), a.text.key.as_str()),
        (2, "agent.office.unavailable")
    );
}
