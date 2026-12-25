//! The helper and the App-Builder's agent actions on a real bus: the real `ultar-agentd`, a
//! stand-in for the App-Builder's service `appbuilder` (its own test runs the real one,
//! `apps/ultar-appbuilder/tests/agent.rs`) and for the model, the settings, the system dialog
//! and the launcher.
//!
//! `check_project` is free; `build_package` and `install_package` happen only after the person
//! confirmed in the system dialog (the manifest's `[agent] confirm`); a build that cannot
//! happen – the project has problems – is refused before anybody is asked, as a package not
//! named as a build names it; without the App-Builder the answer is a clear text.

mod log_sink;
mod office_bench;

use office_bench::{ask, asked, latest, serve_dialog, serve_launcher, serve_model, serve_settings};
use office_bench::{Bench, Seen};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::agent::{Area, Reach, StepOutcome};
use ultar_bus::messages::appbuilder::{
    AppChanged, AppStarted, BuildPackage, ChangeApp, CheckProject, InstallPackage, PackageBuilt,
    PackageInstalled, ProjectReport, StartApp,
};
use ultar_bus::messages::llm::{LlmState, ModelClass};
use ultar_bus::{Call, ErrorCode, TextArg};
use ultar_svckit::testkit::World;

const POLICY: &str = r#"
[[rule]]
identity = "system.agentd"
register = ["agent"]
publish = ["agent.state", "agent.reach", "agent.activity", "agent.progress", "agent.card",
           "agent.operating"]
subscribe = ["session.state", "settings.person", "account.removed", "llm.state", "mesh.state",
             "llmcloud.state", "settings.changed", "lock.state",
             "notify.posted", "volumes.state", "folders.added"]
call = ["llm.complete", "llm.complete_stream", "settings.get", "sysdialog.authenticate", "sysdialog.consent", "launcher.start",
        "appbuilder.check_project", "appbuilder.build_package", "appbuilder.install_package",
        "appbuilder.app_start", "appbuilder.app_change"]

[[rule]]
identity = "app.km-code-craft.appbuilder"
register = ["appbuilder"]

[[rule]]
identity = "system.stand_in"
register = ["llm", "settings", "sysdialog", "launcher"]
publish = ["llm.state", "settings.changed"]

[[rule]]
identity = "system.shell"
call = ["agent.ask"]
subscribe = ["agent.operating"]

[[rule]]
identity = "app.settings"
subscribe = ["agent.reach"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]
"#;

const PROJECT: &str = "files://documents/Apps/notes";
const BROKEN: &str = "files://documents/Apps/broken";
const PACKAGE: &str = "files://documents/Apps/notes/out/acme.notes-1.2.3.uap";

/// The App-Builder's service as a stand-in: answers as the real one does and notes each
/// method it was called with.
fn serve_appbuilder(world: &World, calls: &Arc<Mutex<Vec<String>>>) {
    let calls = Arc::clone(calls);
    world.serve(
        "app.km-code-craft.appbuilder",
        "appbuilder",
        move |request| {
            let method = request.method().to_owned();
            calls.lock().unwrap().push(method.clone());
            let _ = if method == CheckProject::METHOD {
                request.respond(|c: CheckProject| {
                    Ok::<_, ErrorCode>(if c.project == BROKEN {
                        ProjectReport {
                            issues: vec!["bad-id".into(), "no-icon".into()],
                            ..ProjectReport::default()
                        }
                    } else {
                        ProjectReport {
                            id: "acme.notes".into(),
                            version: "1.2.3".into(),
                            issues: Vec::new(),
                        }
                    })
                })
            } else if method == BuildPackage::METHOD {
                request.respond(|_: BuildPackage| {
                    Ok::<_, ErrorCode>(PackageBuilt {
                        package: PACKAGE.into(),
                        key: "0123456789abcdef".into(),
                        issues: Vec::new(),
                    })
                })
            } else if method == InstallPackage::METHOD {
                request.respond(|_: InstallPackage| {
                    Ok::<_, ErrorCode>(PackageInstalled {
                        app: "acme.notes".into(),
                    })
                })
            } else {
                serve_kit(request, &method)
            };
        },
    );
}

/// The stand-in's answers to `app_start` and `app_change` (a step naming `send_mail` is
/// refused as the real service refuses a part that does not exist).
fn serve_kit(request: ultar_bus::IncomingRequest, method: &str) -> Result<(), ultar_bus::BusError> {
    if method == StartApp::METHOD {
        request.respond(|c: StartApp| {
            Ok::<_, ErrorCode>(AppStarted {
                project: format!("files://documents/Apps/{}", c.template),
                summary: format!("app {}\ntable tasks: title (text)", c.name),
            })
        })
    } else if method == ChangeApp::METHOD {
        request.respond(|c: ChangeApp| {
            let refused = if c.steps.contains("send_mail") {
                "step 1: no such part: send_mail".to_owned()
            } else {
                String::new()
            };
            Ok::<_, ErrorCode>(AppChanged {
                summary: if c.undo { "undone" } else { "app x" }.into(),
                refused,
            })
        })
    } else {
        request.fail(ErrorCode::UnknownMethod)
    }
}

/// The helper with the App-Builder installed (`there`) or not.
fn bench(tag: &str, there: bool) -> (Bench, Arc<Mutex<Vec<String>>>) {
    let ids = [
        "system.agentd",
        "system.stand_in",
        "system.shell",
        "app.settings",
        "app.km-code-craft.appbuilder",
    ];
    let world = World::new(tag, POLICY, &ids);
    let seen = Arc::new(Seen::default());
    serve_model(&world, &seen);
    serve_settings(&world);
    serve_dialog(&world, &seen);
    // a launcher that starts only Ultar Office (not installed here): the App-Builder's
    // service is either there or cannot be started
    serve_launcher(&world, &seen, 120, 60_000);
    let calls = Arc::default();
    if there {
        serve_appbuilder(&world, &calls);
    }
    let stand_in = world.client("system.stand_in");
    let state = LlmState {
        ready: true,
        model: "own".into(),
        class: ModelClass::Small,
        loading: false,
    };
    stand_in.publish(&state).unwrap();
    let state_dir = world.subdir("agent-state");
    let log = log_sink::LogSink::new(&world.dir);
    let args = [
        "--log-socket",
        &log.arg(),
        "--state",
        state_dir.to_str().unwrap(),
    ];
    world.person_in_front(Some("amal"));
    let daemon = world.spawn(env!("CARGO_BIN_EXE_ultar-agentd"), "system.agentd", &args);
    let b = Bench {
        shell: world.client("system.shell"),
        settings: world.client("app.settings"),
        world,
        _daemon: daemon,
        stand_in,
        seen,
    };
    latest::<Reach>(&b.settings, |r| r.acts);
    (b, calls)
}

fn use_tool(tool: &str, arg: &str, value: &str) -> String {
    format!("{{\"tool\":\"{tool}\",\"args\":{{\"{arg}\":\"{value}\"}}}}")
}

fn called(calls: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    calls.lock().unwrap().clone()
}

#[test]
fn a_project_is_checked_freely_and_built_only_after_the_person_confirmed() {
    let (b, calls) = bench("agent-appbuilder-build", true);
    let check = ask(&b, &use_tool("check_project", "project", PROJECT));
    let step = &check.steps[0];
    assert_eq!(step.outcome, StepOutcome::Done);
    assert_eq!(
        (step.tool.as_str(), step.area),
        ("check_project", Area::Apps)
    );
    assert_eq!(asked(&b), 0, "checking asks nobody");
    assert_eq!(called(&calls), ["check_project"]);

    // "no": the project is checked first, then nothing is built
    let build = use_tool("build_package", "project", PROJECT);
    let refused = ask(&b, &build);
    assert_eq!(refused.steps[0].outcome, StepOutcome::NotConfirmed);
    assert_eq!(called(&calls), ["check_project", "check_project"]);
    {
        let asked = b.seen.asked_to_confirm.lock().unwrap();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].0, "agent.action.build_package");
        assert_eq!(asked[0].1, [TextArg::Verbatim(PROJECT.to_owned())]);
    }
    // "yes": built
    b.seen.confirm.store(true, Ordering::SeqCst);
    let built = ask(&b, &build);
    assert_eq!(built.steps[0].outcome, StepOutcome::Done);
    assert_eq!(
        called(&calls).last().map(String::as_str),
        Some("build_package")
    );
    assert_eq!(asked(&b), 2);

    // a project with problems is refused before anybody is asked
    let broken = ask(&b, &use_tool("build_package", "project", BROKEN));
    assert_eq!(broken.steps[0].outcome, StepOutcome::Failed);
    assert_eq!(asked(&b), 2);
    assert_eq!(
        called(&calls).last().map(String::as_str),
        Some("check_project")
    );
}

#[test]
fn a_package_is_installed_only_after_the_person_confirmed() {
    let (b, calls) = bench("agent-appbuilder-install", true);
    let install = use_tool("install_package", "package", PACKAGE);
    let refused = ask(&b, &install);
    assert_eq!(refused.steps[0].outcome, StepOutcome::NotConfirmed);
    assert!(called(&calls).is_empty(), "nothing installed without a yes");
    {
        let asked = b.seen.asked_to_confirm.lock().unwrap();
        assert_eq!(asked[0].0, "agent.action.install_package");
        assert_eq!(asked[0].1, [TextArg::Verbatim(PACKAGE.to_owned())]);
    }
    b.seen.confirm.store(true, Ordering::SeqCst);
    let done = ask(&b, &install);
    assert_eq!(done.steps[0].outcome, StepOutcome::Done);
    assert_eq!(called(&calls), ["install_package"]);
    // a package not named as a build names it: refused before anybody is asked
    for bad in [
        "/areas/documents/x.uap",
        "files://documents/Apps/notes",
        "files://downloads/x.uap",
    ] {
        let refused = ask(&b, &use_tool("install_package", "package", bad));
        assert_eq!(refused.steps[0].outcome, StepOutcome::Failed, "{bad}");
    }
    assert_eq!(asked(&b), 2);
    assert_eq!(called(&calls), ["install_package"]);
}

#[test]
fn without_the_app_builder_the_person_is_told_so() {
    let (b, _) = bench("agent-appbuilder-away", false);
    b.seen.confirm.store(true, Ordering::SeqCst);
    let check = ask(&b, &use_tool("check_project", "project", PROJECT));
    assert_eq!(check.steps[0].outcome, StepOutcome::Failed);
    assert_eq!(check.text.key, "agent.appbuilder.unavailable");
    // a build is not even put to the person
    let build = ask(&b, &use_tool("build_package", "project", PROJECT));
    assert_eq!(build.text.key, "agent.appbuilder.unavailable");
    assert_eq!(asked(&b), 0);
}

/// A wish becomes an app: `app_start` from a template and `app_change` with steps work
/// without the system dialog (they only write a project of the documents, the plan before
/// a change is kept); a refused step is a failed step with the reason; a start with both a
/// template and a sheet never reaches the App-Builder.
#[test]
fn an_app_is_started_from_a_template_and_extended_without_a_dialog() {
    let (b, calls) = bench("agent-appbuilder-kit", true);
    let start = ask(
        &b,
        r#"{"tool":"app_start","args":{"template":"tasks","name":"Meine Aufgaben"}}"#,
    );
    assert_eq!(start.steps[0].outcome, StepOutcome::Done);
    let change = ask(
        &b,
        r#"{"tool":"app_change","args":{"project":"files://documents/Apps/tasks","steps":[{"op":"add_field","table":"tasks","field":{"name":"Kosten","kind":"money"}}]}}"#,
    );
    assert_eq!(change.steps[0].outcome, StepOutcome::Done);
    let refused = ask(
        &b,
        r#"{"tool":"app_change","args":{"project":"files://documents/Apps/tasks","steps":[{"op":"add_part","screen":"overview","part":"send_mail"}]}}"#,
    );
    assert_eq!(refused.steps[0].outcome, StepOutcome::Failed);
    let undo = ask(
        &b,
        r#"{"tool":"app_change","args":{"project":"files://documents/Apps/tasks","steps":"undo"}}"#,
    );
    assert_eq!(undo.steps[0].outcome, StepOutcome::Done);
    let both = ask(
        &b,
        r#"{"tool":"app_start","args":{"template":"tasks","sheet":"files://documents/a.csv","name":"x"}}"#,
    );
    assert_eq!(both.steps[0].outcome, StepOutcome::Failed);
    assert_eq!(asked(&b), 0, "nobody is asked to confirm");
    assert_eq!(
        called(&calls),
        ["app_start", "app_change", "app_change", "app_change"]
    );
}
