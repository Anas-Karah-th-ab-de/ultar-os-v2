//! The inventory of the helper's tools (docs/archiv/integration/ultar-agentd.md, "Werkzeug-Inventar"):
//! every tool of the list is used once, by the helper's own code, on a real broker that runs the
//! **shipped** bus policy, against stand-ins for the services. A tool that is listed but not
//! connected, or whose call the policy refuses, fails here – and a new tool without a line in
//! [`LINES`] too. Which answers the services give is the matter of the tools' own tests.

mod log_sink;

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use ultar_agentd::approval::ADMINISTRATIVE;
use ultar_agentd::toolbox::BusTools;
use ultar_agentd::tools::{Call, Limits, Risk, Toolbox, TOOLS};
use ultar_agentd::untrusted::confirm_reason;
use ultar_bus::messages::agent::StepOutcome;
use ultar_bus::messages::doc_actions::Told;
use ultar_bus::messages::office::{Describe, Described, Description, Reply, ToolList};
use ultar_bus::messages::settings::{
    ItemInfo, ItemKind, ListReply, PanelInfo, RiskInfo, ScopeInfo, SettingValue,
};
use ultar_bus::messages::sysdialog::{AskConsent, AuthResult, Authenticate};
use ultar_bus::{Call as _, ErrorCode, Identity, Pattern, Policy, Text};
use ultar_svckit::testkit::World;

const SHIPPED: &str = include_str!("../../../../rootfs/etc/ultar/bus-policy.toml");

/// How a tool reaches the system.
#[derive(Clone, Copy, Debug)]
enum By {
    /// A call: `service.method` (the one that does the work).
    Call(&'static str),
    /// A retained topic it reads.
    Topic(&'static str),
    /// The helper's own folder or its own knowledge: no other service.
    Own,
    /// The request's loop itself, not a tool of the box (`workshop`).
    Loop,
}
use By::{Call as C, Loop, Own, Topic as T};

type Line = (&'static str, &'static [(&'static str, &'static str)], By);

const PDF: &str = "files://documents/a.pdf";
const XLSX: &str = "files://documents/a.xlsx";
const DOCX: &str = "files://documents/a.docx";
const APP: &str = "files://documents/Apps/x";
const EXE: &str = "files://documents/x.exe";

/// Every tool with arguments that are right in form, and how it reaches the system.
const LINES: [Line; 93] = [
    ("list_apps", &[], C("launcher.list")),
    ("open_app", &[("app", "files")], C("launcher.start")),
    ("store_search", &[("words", "x")], C("store.search")),
    ("store_show", &[("app", "updates")], C("launcher.start")),
    ("close_app", &[("app", "files")], C("launcher.stop")),
    (
        "send_text",
        &[("number", "+4915112345678"), ("text", "hello")],
        C("call.text"),
    ),
    ("flows", &[], Own),
    (
        "flow_save",
        &[
            ("name", "Quiet"),
            ("when", "manual"),
            ("steps", "mute on=true"),
        ],
        Own,
    ),
    // its one step (`mute`) reaches the sound service
    ("flow_run", &[("name", "Quiet")], C("audio.set_mute")),
    ("flow_delete", &[("name", "Quiet")], Own),
    ("usual_save", &[("name", "Work")], C("launcher.list")),
    ("start_usual", &[("name", "Work")], C("launcher.start")),
    ("usual_delete", &[("name", "Work")], Own),
    (
        "check_project",
        &[("project", APP)],
        C("appbuilder.check_project"),
    ),
    (
        "build_package",
        &[("project", APP)],
        C("appbuilder.build_package"),
    ),
    (
        "install_package",
        &[("package", "files://documents/Apps/x/out/x-1.0.0.uap")],
        C("appbuilder.install_package"),
    ),
    (
        "app_start",
        &[("template", "tasks"), ("name", "x")],
        C("appbuilder.app_start"),
    ),
    (
        "app_change",
        &[("project", APP), ("steps", "undo")],
        C("appbuilder.app_change"),
    ),
    ("app_templates", &[], C("appbuilder.app_templates")),
    ("app_show", &[("project", APP)], C("appbuilder.app_show")),
    (
        "test_app",
        &[("address", "127.0.0.1:81")],
        C("apptest.start"),
    ),
    ("workshop", &[], Loop),
    ("code_start", &[("name", "x")], C("codewerk.act")),
    ("code_files", &[("project", APP)], C("codewerk.act")),
    (
        "code_read",
        &[("project", APP), ("file", "src/lib.rs")],
        C("codewerk.act"),
    ),
    (
        "code_write",
        &[("project", APP), ("file", "src/lib.rs"), ("text", "x")],
        C("codewerk.act"),
    ),
    (
        "code_edit",
        &[
            ("project", APP),
            ("file", "src/lib.rs"),
            ("old", "x"),
            ("new", "y"),
        ],
        C("codewerk.act"),
    ),
    (
        "code_search",
        &[("project", APP), ("text", "x")],
        C("codewerk.act"),
    ),
    ("code_test", &[("project", APP)], C("codewerk.act")),
    ("code_build", &[("project", APP)], C("codewerk.act")),
    ("win_inspect", &[("file", EXE)], C("codewerk.act")),
    ("win_analyze", &[("file", EXE)], C("codewerk.act")),
    (
        "rebuild_start",
        &[("file", EXE), ("name", "x")],
        C("codewerk.act"),
    ),
    (
        "rebuild_note",
        &[
            ("order", "files://documents/Werkstatt/x"),
            ("part", "tests"),
        ],
        C("codewerk.act"),
    ),
    (
        "rebuild_compare",
        &[
            ("order", "files://documents/Werkstatt/x"),
            ("original", "files://documents/a.csv"),
            ("rebuild", "files://documents/b.csv"),
        ],
        C("codewerk.act"),
    ),
    ("settings_panels", &[], C("settings.list")),
    (
        "settings_list",
        &[("panel", "appearance")],
        C("settings.list"),
    ),
    (
        "setting_get",
        &[("key", "appearance.dark")],
        C("settings.list"),
    ),
    (
        "setting_set",
        &[("key", "appearance.dark"), ("value", "true")],
        C("settings.set"),
    ),
    ("network_status", &[], T("net.state")),
    ("web_lookup", &[("words", "x")], C("web.lookup")),
    ("wifi", &[("on", "true")], C("net.set_wifi")),
    ("bluetooth", &[("on", "true")], C("bluetooth.set")),
    ("airplane", &[("on", "true")], C("net.set_airplane")),
    ("sound_status", &[], T("audio.state")),
    ("set_volume", &[("percent", "30")], C("audio.set_volume")),
    ("mute", &[("on", "true")], C("audio.set_mute")),
    ("media", &[("button", "next")], C("media.next")),
    ("screenshot", &[], C("capture.screenshot")),
    ("see_screen", &[], C("capture.region")),
    ("see_part", &[("where", "pointer")], C("capture.at")),
    ("lock", &[], C("lock.lock")),
    ("notifications", &[], C("notify.list")),
    ("dismiss_notification", &[("id", "1")], C("notify.dismiss")),
    ("storage", &[], C("volumes.usage")),
    ("drivers", &[], C("devices.list")),
    ("processes", &[], C("tasks.snapshot")),
    ("services", &[], C("tasks.services")),
    ("updates", &[], C("update.status")),
    ("update_check", &[], C("update.check")),
    ("eject", &[("drive", "usb1")], C("volumes.eject")),
    ("office_tools", &[("kind", "docx")], C("office.tools")),
    (
        "office_read",
        &[("tool", "docx_get_text"), ("place", DOCX)],
        C("office.read"),
    ),
    (
        "office_change",
        &[
            ("tool", "docx_replace_text"),
            ("place", DOCX),
            ("args", "{}"),
        ],
        C("office.change"),
    ),
    (
        "file_open",
        &[("place", PDF), ("page", "3")],
        C("launcher.start"),
    ),
    ("file_read", &[("place", PDF), ("part", "1")], C("pdf.look")),
    (
        "file_search",
        &[("place", PDF), ("words", "x")],
        C("pdf.look"),
    ),
    ("find_documents", &[("words", "x")], C("pdf.find")),
    ("find_files", &[("name", "a.pdf")], C("pdf.files")),
    (
        "sheet_write",
        &[("place", XLSX), ("range", "A1"), ("values", "[[1]]")],
        C("sheet.change"),
    ),
    (
        "sheet_add",
        &[("place", XLSX), ("name", "x")],
        C("sheet.change"),
    ),
    (
        "doc_insert",
        &[("place", DOCX), ("text", "x")],
        C("doc.change"),
    ),
    (
        "doc_replace",
        &[("place", DOCX), ("find", "x"), ("with", "y")],
        C("doc.change"),
    ),
    ("devices", &[], T("mesh.state")),
    (
        "continue_on",
        &[("device", "phone")],
        C("mesh.handoff_send"),
    ),
    (
        "send_file",
        &[("device", "phone")],
        C("launcher.pick_ticket"),
    ),
    (
        "ask_device",
        &[("device", "phone"), ("request", "mute")],
        C("mesh.act"),
    ),
    ("battery", &[], T("power.state")),
    ("suspend", &[], C("power.suspend")),
    ("sign_out", &[], C("session.sign_out")),
    ("restart", &[], C("power.restart")),
    ("power_off", &[], C("power.off")),
    ("help", &[("topic", "Wi-Fi")], Own),
    ("calculate", &[("expression", "2+2")], Own),
    ("what_can_you_do", &[], Own),
    ("what_did_you_do", &[], Own),
    ("remember", &[("text", "note")], Own),
    ("recall", &[], Own),
    ("forget", &[("id", "1")], Own),
    ("task_add", &[("text", "task")], Own),
    ("tasks", &[], Own),
    ("task_done", &[("id", "1")], Own),
    ("task_delete", &[("id", "1")], Own),
];

/// Every service the lines name (and the dialog).
fn services() -> Vec<&'static str> {
    let mut all: BTreeSet<&str> = LINES
        .iter()
        .filter_map(|(_, _, by)| match by {
            C(call) => call.split('.').next(),
            _ => None,
        })
        .collect();
    all.insert("sysdialog");
    all.into_iter().collect()
}

/// The shipped policy, and one more identity that stands in for the services.
fn policy() -> String {
    let names: Vec<String> = services().iter().map(|s| format!("\"{s}\"")).collect();
    let rule = "[[rule]]\nidentity = \"system.stand_in\"\npublish = [\"mesh.state\"]";
    format!("{SHIPPED}\n{rule}\nregister = [{}]\n", names.join(", "))
}

/// What the services were called with (`service.method`), the dialogs, and the person's answer.
#[derive(Default)]
struct Seen {
    calls: Mutex<Vec<String>>,
    dialogs: Mutex<Vec<String>>,
    /// Those of them that asked for an administrator's password.
    passwords: Mutex<Vec<String>>,
    yes: AtomicBool,
}

fn panels() -> ListReply {
    let item = ItemInfo {
        key: "appearance.dark".to_owned(),
        label: Text::default(),
        description: Text::default(),
        kind: ItemKind::Toggle,
        value: SettingValue::Flag(false),
        default: SettingValue::Flag(false),
        risk: RiskInfo::Safe,
        scope: ScopeInfo::System,
        writable: true,
        pending: false,
        template: false,
    };
    ListReply {
        panels: vec![PanelInfo {
            id: "appearance".to_owned(),
            title: Text::default(),
            items: vec![item],
        }],
    }
}

/// The office suite's tools as it describes them: what replaces changes, everything fits.
fn described(asked: &Describe) -> Description {
    let one = |name: &String| Described {
        name: name.clone(),
        changes: name.contains("replace"),
        document: true,
        about: String::new(),
        schema: "{}".to_owned(),
    };
    Description {
        tools: asked.tools.iter().map(one).collect(),
    }
}

/// The stand-ins: every call is noted; what a tool needs an answer to for going on is answered,
/// everything else is refused (the tool then fails – it got through, that is what counts here).
fn serve(world: &World, seen: &Arc<Seen>) {
    for service in services() {
        let seen = Arc::clone(seen);
        world.serve("system.stand_in", service, move |request| {
            let call = format!("{service}.{}", request.method());
            if service == "sysdialog" {
                if let Ok(ask) = ultar_svckit::testkit::dialog_asked(&request) {
                    let tool = ask.subject.as_ref().map(|s| s.tool.clone());
                    if request.method() == Authenticate::METHOD {
                        seen.passwords.lock().unwrap().extend(tool.clone());
                    }
                    seen.dialogs.lock().unwrap().extend(tool);
                    let answer = match seen.yes.load(Ordering::SeqCst) {
                        true => AuthResult::Authorized,
                        false => AuthResult::Cancelled,
                    };
                    let _ = request.reply(&ultar_svckit::testkit::dialog_answer(&ask, answer));
                }
                return;
            }
            seen.calls.lock().unwrap().push(call.clone());
            let _ = match call.as_str() {
                "settings.list" => request.reply(&panels()),
                "pdf.look" | "sheet.look" | "doc.look" => request.reply(&Told::done("text")),
                "office.tools" => request.reply(&ToolList::default()),
                "office.describe" => {
                    let answer = described(&request.decode().unwrap());
                    request.reply(&answer)
                }
                "office.read" => request.reply(&Reply::default()),
                "appbuilder.check_project" => {
                    request.reply(&ultar_bus::messages::appbuilder::ProjectReport::default())
                }
                _ => request.fail(ErrorCode::Service(99)),
            };
        });
    }
}

fn with_tools(tag: &str, check: impl Fn(&BusTools<'_>, &Seen)) {
    let world = World::new(tag, &policy(), &["system.agentd", "system.stand_in"]);
    let seen = Arc::new(Seen::default());
    serve(&world, &seen);
    let _mesh = world.mesh("system.stand_in", &["phone"]);
    let client = world.client("system.agentd");
    let dir = world.subdir("kept");
    let files = vec!["files".to_owned()];
    let shelf = ultar_agentd::usual::Shelf::open(&dir);
    shelf.keep("Work", files, Vec::new()).unwrap();
    let log = log_sink::LogSink::new(&world.dir);
    let tools = BusTools {
        client: &client,
        reach: "all".to_owned(),
        lately: "nothing".to_owned(),
        id: 1,
        shown: String::new(),
        limits: Limits::default(),
        flows: Some(ultar_agentd::flows::Store::open(&dir)),
        memory: Some(ultar_agentd::memory::Book::open(&dir)),
        stop: Arc::new(AtomicBool::new(false)),
        audit: ultar_agentd::audit::Audit::to_logd(&log.path),
        undo: None,
        sofar: Default::default(),
    };
    check(&tools, &seen);
}

fn call_of(line: &Line) -> Call {
    Call::new(line.0, line.1)
}

/// The list and the table are the same tools in the same order, each with arguments it has.
#[test]
fn every_tool_has_its_line() {
    for (tool, line) in TOOLS.iter().zip(LINES) {
        assert_eq!(tool.name, line.0);
        for (arg, _) in line.1 {
            assert!(tool.args.contains(arg), "{} has no {arg}", tool.name);
        }
    }
}

/// Every tool gets where it should: its call arrives at the service through the shipped
/// policy, its topic may be read, its own work succeeds. After the person's "yes" where it asks.
#[test]
fn every_tool_is_connected_and_allowed_by_the_shipped_policy() {
    let shipped = Policy::from_toml_str(SHIPPED).unwrap();
    let helper = Identity::new("system.agentd").unwrap();
    with_tools("inventory-yes", |tools, seen| {
        seen.yes.store(true, Ordering::SeqCst);
        for line in &LINES {
            seen.calls.lock().unwrap().clear();
            // (the stand-ins fail most of them; each is a request of its own)
            tools.sofar.vain.store(0, Ordering::SeqCst);
            let done = match line.2 {
                Loop | T(_) => None,
                _ => Some(tools.run(&call_of(line))),
            };
            let calls = seen.calls.lock().unwrap().clone();
            match line.2 {
                C(wanted) => assert!(
                    calls.iter().any(|c| c == wanted),
                    "{}: {wanted} was not reached: {calls:?} {done:?}",
                    line.0
                ),
                T(topic) => {
                    let pattern = Pattern::parse(topic).unwrap();
                    assert!(
                        shipped.may_subscribe(&helper, &pattern),
                        "{} {topic}",
                        line.0
                    );
                }
                Own => {
                    let (outcome, told) = done.unwrap();
                    assert_eq!(outcome, StepOutcome::Done, "{}: {told}", line.0);
                    assert!(calls.is_empty(), "{}: {calls:?}", line.0);
                }
                Loop => {}
            }
            println!("INVENTAR {} | {:?}", line.0, line.2);
        }
    });
}

/// The other half: with a "no" in the system dialog no tool that is confirmed reaches the
/// service that does its work – the dangerous ones always, every other change (but the harmless
/// ones) once data from outside was read.
#[test]
fn without_a_yes_no_confirmed_tool_reaches_its_service() {
    with_tools("inventory-no", |tools, seen| {
        for (tool, line) in TOOLS.iter().zip(&LINES) {
            for tainted in [false, true] {
                let call = Call {
                    tainted,
                    ..call_of(line)
                };
                let C(wanted) = line.2 else { continue };
                if confirm_reason(tool, &call).is_none() {
                    continue;
                }
                assert_ne!(tool.risk, Risk::Reads, "{}", tool.name);
                seen.calls.lock().unwrap().clear();
                seen.dialogs.lock().unwrap().clear();
                seen.passwords.lock().unwrap().clear();
                let (outcome, told) = tools.run(&call);
                assert_eq!(outcome, StepOutcome::NotConfirmed, "{}: {told}", tool.name);
                assert_eq!(*seen.dialogs.lock().unwrap(), [tool.name]);
                // a password only for what an administrator decides
                let password = !seen.passwords.lock().unwrap().is_empty();
                assert_eq!(
                    password,
                    ADMINISTRATIVE.contains(&tool.name),
                    "{}",
                    tool.name
                );
                let calls = seen.calls.lock().unwrap();
                assert!(
                    !calls.iter().any(|c| c == wanted),
                    "{}: {calls:?}",
                    tool.name
                );
            }
        }
    });
}

/// A name that is not connected does nothing – in particular it does not switch the device off
/// (the last line of the dispatch once was the power switch).
#[test]
fn an_unconnected_name_reaches_nobody() {
    with_tools("inventory-none", |tools, seen| {
        seen.yes.store(true, Ordering::SeqCst);
        // `workshop` is on the list and has no line in the toolbox: the request's loop opens it
        let (outcome, _) = tools.run(&Call::new("workshop", &[]));
        assert_eq!(outcome, StepOutcome::Failed);
        assert!(seen.calls.lock().unwrap().is_empty());
    });
}

#[test]
fn two_questions_are_the_only_ways_to_the_dialog() {
    let shipped = Policy::from_toml_str(SHIPPED).unwrap();
    let helper = Identity::new("system.agentd").unwrap();
    let may = |method: &str| shipped.may_call(&helper, Authenticate::SERVICE, method);
    assert!(may(Authenticate::METHOD) && may(AskConsent::METHOD));
    for other in [
        "permission",
        "memory_forget",
        "doc_sign",
        "print",
        "handoff",
    ] {
        assert!(!may(other), "{other}");
    }
    assert!(!shipped.may_register(&helper, Authenticate::SERVICE));
}

/// The lists of the model test (`examples/modelltest*.tsv`) name tools the helper has, and the
/// right way of today: until 2026-12-25 a sum done with `calculate` counted as wrong there.
#[test]
fn the_lists_of_the_model_test_name_the_tools_of_today() {
    let lists = [
        include_str!("../examples/modelltest-cases.tsv"),
        include_str!("../examples/modelltest-schwer.tsv"),
    ];
    let lines = lists.iter().flat_map(|l| l.lines());
    // (a line `# ar` says which language follows)
    for line in lines.filter(|l| !l.is_empty() && !l.starts_with("# ")) {
        let [request, tools, _] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("three columns: {line}");
        };
        for tool in tools.split('|') {
            let known = tool == "-" || TOOLS.iter().any(|t| t.name == tool);
            assert!(known, "{request}: {tool:?}");
        }
    }
}

/// Media, power, session and notifications answer only callers the shipped rules mark as
/// part of the system. Without that mark a tool passes the bus and is refused by the
/// service – which a stand-in never shows.
#[test]
fn the_shipped_rules_let_the_services_accept_the_helper() {
    let start = SHIPPED.find("identity  = \"system.agentd\"").unwrap();
    let rule = &SHIPPED[start..];
    let rule = &rule[..rule.find("\n\n").unwrap()];
    for service in ["media", "power", "session", "notify"] {
        assert!(rule.contains(&format!("\"{service}.")), "{service} is used");
        assert!(
            rule.contains(&format!("\"{service}.system\"")),
            "{service}.system"
        );
    }
    // and never more than its own narrow list (that an account was removed it only hears)
    let calls = &rule[rule.find("\ncall ").unwrap()..];
    for wide in [
        "settings.admin",
        "\"settings.*\"",
        "account.",
        "auth.",
        "init.",
        "launcher.grant",
        "notify.invoke",
    ] {
        assert!(!calls.contains(wide), "{wide}");
    }
}
