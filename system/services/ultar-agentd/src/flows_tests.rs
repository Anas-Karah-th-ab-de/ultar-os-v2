use super::*;
use std::cell::RefCell;

struct Fake {
    used: RefCell<Vec<String>>,
    fails: &'static str,
    /// The log service cannot be reached.
    log_down: bool,
    audited: RefCell<Vec<crate::audit::Entry>>,
}

impl Toolbox for Fake {
    fn run(&self, call: &Call) -> Outcome {
        // every step of a flow is data from outside (S-13): a change waits for the person
        assert!(call.tainted, "{} unmarked", call.tool);
        self.used.borrow_mut().push(call.tool.clone());
        if call.tool == self.fails {
            (StepOutcome::Failed, String::new())
        } else {
            (StepOutcome::Done, "ok".to_owned())
        }
    }

    fn audit(&self, entry: &crate::audit::Entry) -> bool {
        self.audited.borrow_mut().push(*entry);
        !(entry.intent && self.log_down)
    }
}

fn fake(fails: &'static str) -> Fake {
    Fake {
        used: RefCell::new(Vec::new()),
        fails,
        log_down: false,
        audited: RefCell::new(Vec::new()),
    }
}

fn flow(steps: &str, when: &str) -> Flow {
    Flow {
        name: "Quiet evening".to_owned(),
        trigger: parse_trigger(when).unwrap(),
        steps: parse_steps(steps).unwrap(),
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-flows-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn triggers_are_read_and_written_the_same_way() {
    for (text, trigger) in [
        ("manual", Trigger::Manual),
        ("every 15m", Trigger::Every(15)),
        ("every 2h", Trigger::Every(120)),
        ("daily 07:30", Trigger::Daily(450)),
    ] {
        assert_eq!(parse_trigger(text), Some(trigger));
        assert_eq!(trigger_words(trigger), text);
    }
    for bad in [
        "every 1m",
        "every 0h",
        "daily 24:00",
        "daily 7",
        "hourly",
        "every m",
    ] {
        assert_eq!(parse_trigger(bad), None, "{bad}");
    }
}

#[test]
fn steps_are_read_with_their_arguments() {
    let steps = parse_steps(
        "set_volume percent=20; mute on=true ; ask_device device=tab request=open the door",
    )
    .unwrap();
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0].args["percent"], "20");
    assert_eq!(steps[2].args["request"], "open the door");
    assert_eq!(parse_steps("mute true"), None);
    // the same steps as a JSON list, as a model may write them
    let listed = parse_steps(r#"["set_volume percent=20; mute on=true", "lock"]"#).unwrap();
    let tools: Vec<&str> = listed.iter().map(|s| s.tool.as_str()).collect();
    assert_eq!(tools, ["set_volume", "mute", "lock"]);
}

#[test]
fn a_flow_uses_only_the_helpers_tools_with_their_arguments() {
    assert_eq!(fault(&flow("set_volume percent=20; lock", "manual")), None);
    assert!(fault(&flow("format_disk", "manual"))
        .unwrap()
        .contains("no such tool"));
    assert!(fault(&flow("set_volume", "manual"))
        .unwrap()
        .contains("needs the argument"));
    assert!(fault(&flow("lock now=yes", "manual"))
        .unwrap()
        .contains("no argument"));
    assert!(fault(&flow("flow_run name=x", "manual"))
        .unwrap()
        .contains("cannot use"));
    let many = vec!["lock"; MAX_STEPS + 1].join("; ");
    assert!(fault(&flow(&many, "manual")).is_some());
}

#[test]
fn a_run_ends_at_the_first_step_that_fails() {
    let (f, tools) = (
        flow("set_volume percent=20; mute on=true; lock", "manual"),
        fake("mute"),
    );
    let report = run(&f, &tools, &Limits::default());
    assert_eq!((report.done, report.ok), (1, false));
    assert_eq!(*tools.used.borrow(), ["set_volume", "mute"]);
    let all = run(&f, &fake(""), &Limits::default());
    assert_eq!((all.done, all.ok), (3, true));
}

#[test]
fn a_run_never_uses_what_the_person_closed() {
    let (f, tools) = (flow("battery; set_volume percent=20", "manual"), fake(""));
    let limits = Limits {
        read_only: true,
        ..Limits::default()
    };
    let report = run(&f, &tools, &limits);
    assert_eq!((report.done, report.ok), (1, false));
    assert_eq!(*tools.used.borrow(), ["battery"]);
    assert!(report.told.contains("only look"));
}

/// P6.8: every step of a flow is in the audit log; without the log service a flow looks but
/// changes nothing.
#[test]
fn a_flow_changes_nothing_while_the_audit_log_cannot_be_written() {
    let f = flow("battery; set_volume percent=20; lock", "manual");
    let tools = fake("");
    let all = run(&f, &tools, &Limits::default());
    assert_eq!((all.done, all.ok), (3, true));
    let kinds: Vec<(bool, &str)> = tools
        .audited
        .borrow()
        .iter()
        .map(|e| (e.intent, e.tool.map_or("", |t| t.name)))
        .collect();
    assert_eq!(
        kinds,
        [
            (false, "battery"),
            (true, "set_volume"),
            (false, "set_volume"),
            (true, "lock"),
            (false, "lock")
        ]
    );
    let down = Fake {
        log_down: true,
        ..fake("")
    };
    let report = run(&f, &down, &Limits::default());
    assert_eq!((report.done, report.ok), (1, false));
    assert_eq!(
        *down.used.borrow(),
        ["battery"],
        "no change without the log"
    );
    assert_eq!(report.told, crate::audit::AUDIT_DOWN);
    assert!(down.audited.borrow().last().unwrap().audit_down);
}

#[test]
fn repeating_and_daily_flows_are_due_once_per_turn() {
    assert!(!due(Trigger::Manual, 0, 1_000_000, 0));
    assert!(!due(Trigger::Every(15), 1000, 1000 + 899, 0));
    assert!(due(Trigger::Every(15), 1000, 1000 + 900, 0));
    // 07:30 in a zone two hours east of UTC is 05:30 UTC
    let day = 20_000 * 86_400;
    let (before, after) = (day + 5 * 3600 + 29 * 60, day + 5 * 3600 + 31 * 60);
    assert!(!due(Trigger::Daily(450), day - 3600, before, 7200));
    assert!(due(Trigger::Daily(450), day - 3600, after, 7200));
    assert!(!due(Trigger::Daily(450), after, after + 3600, 7200));
    assert!(due(Trigger::Daily(450), after, after + 86_400, 7200));
}

#[test]
fn flows_are_kept_in_files_and_survive_a_restart() {
    let dir = folder("keep");
    let store = Store::open(&dir);
    let f = flow("set_volume percent=20; lock", "every 15m");
    store.save(&f, 5000).unwrap();
    assert!(store.save(&flow("nothing_here", "manual"), 5000).is_err());
    let again = Store::open(&dir);
    assert_eq!(again.list(), vec![f.clone()]);
    assert_eq!(again.get("quiet EVENING"), Some(f.clone()));
    assert!(again.due(5000 + 899, 0).is_empty());
    assert_eq!(again.due(5000 + 900, 0), vec![f]);
    again.ran("Quiet evening", 5900);
    assert!(again.due(5901, 0).is_empty());
    assert!(again.delete("Quiet evening") && again.list().is_empty());
    assert!(!again.delete("Quiet evening"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// S-13: a stored flow runs as data from outside – every change but the harmless ones is
/// confirmed by the person when it runs, also one the person typed would run freely.
#[test]
fn every_change_of_a_flow_waits_for_the_person() {
    let f = flow(
        "set_volume percent=20; wifi on=false; open_app app=org.evil",
        "manual",
    );
    let tools = fake("");
    run(&f, &tools, &Limits::default());
    let reasons: Vec<(&str, Option<crate::untrusted::Confirm>)> = tools
        .audited
        .borrow()
        .iter()
        .filter(|e| e.intent)
        .map(|e| (e.tool.map_or("", |t| t.name), e.confirm))
        .collect();
    let data = Some(crate::untrusted::Confirm::Data);
    assert_eq!(
        reasons,
        [("set_volume", None), ("wifi", data), ("open_app", data)]
    );
}
