//! The helper's door on a real bus (`appbuilder`, `src/agent.rs`): the agent actions of the
//! manifest – check, build, install – with real files, the real package format and a
//! stand-in launcher. The helper gets the findings, the package's place and the key id, never
//! the developer key; a project with a link, a place outside the documents and a caller the
//! policy does not name get nothing.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_appbuilder::agent::{self, Place};
use ultar_appbuilder::{devkey, package};
use ultar_bus::messages::appbuilder::{
    AppTemplates, BuildPackage, ChangeApp, CheckProject, InstallPackage, ShowApp, StartApp,
    ERROR_NAME_TAKEN, ERROR_PLACE, ERROR_PLAN, ERROR_REFUSED, ERROR_TEMPLATE,
};
use ultar_bus::messages::launcher::{self, InstallMade, InstallReply};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};

const POLICY: &str = r#"
[[rule]]
identity = "app.km-code-craft.appbuilder"
register = ["appbuilder"]
call     = ["launcher.install_made"]

[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.agentd"
call     = ["appbuilder.check_project", "appbuilder.build_package", "appbuilder.install_package",
            "appbuilder.app_templates", "appbuilder.app_start", "appbuilder.app_change", "appbuilder.app_show"]

[[rule]]
identity = "app.other"
"#;

const MANIFEST: &str = r#"id = "acme.notes"
version = "1.2.3"
publisher = "acme"
kind = "native"
arch = "x86_64"
name = "app.notes.name"
description = "app.notes.desc"
icon = "assets/icon.svg"
exec = "/app/notes"

[form]
factors = ["desktop"]

[permissions]
network = "none"

[limits]
memory_mb = 64
"#;

const WAIT: Duration = Duration::from_secs(20);

struct Bench {
    dir: tempfile::TempDir,
    helper: Client,
    other: Client,
    /// What the stand-in launcher was asked to install.
    installs: Arc<Mutex<Vec<String>>>,
    _clients: Vec<Client>,
    broker: Option<Broker>,
}

impl Drop for Bench {
    fn drop(&mut self) {
        drop(self.broker.take());
    }
}

impl Bench {
    fn documents(&self) -> PathBuf {
        self.dir.path().join("areas/documents")
    }

    fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }
}

fn project(at: &Path) {
    std::fs::create_dir_all(at.join("assets")).unwrap();
    std::fs::create_dir_all(at.join("payload")).unwrap();
    std::fs::write(at.join("assets/icon.svg"), "<svg/>").unwrap();
    std::fs::write(at.join("payload/notes"), b"\x7fELF").unwrap();
    std::fs::write(at.join("ultar-app.toml"), MANIFEST).unwrap();
}

/// A launcher that installs what it is given and notes it (`refuse`: refuses everything).
fn serve_launcher(launcher: &Client, asked: Arc<Mutex<Vec<String>>>, refuse: bool) {
    let endpoint = launcher.register("launcher").unwrap();
    std::thread::spawn(move || {
        endpoint.run(|request| {
            let _ = request.respond(|install: InstallMade| {
                // the key that comes with it is the one it is signed with
                let trust = tempfile::tempdir().unwrap();
                std::fs::write(trust.path().join("any.ed25519"), &install.key).unwrap();
                let package = Path::new(&install.package);
                assert!(ultar_pkg::verify(package, trust.path()).is_ok());
                asked.lock().unwrap().push(install.package.clone());
                if refuse {
                    return Err(ErrorCode::Service(7));
                }
                // somebody else on the device built an app `local.lager`
                if install.package.contains("/local.lager-1.") {
                    return Err(ErrorCode::Service(launcher::ERROR_NAME_TAKEN));
                }
                Ok(InstallReply {
                    app: "acme.notes".into(),
                    uid: 20_001,
                    profile: "app.standard".into(),
                    declared: Vec::new(),
                })
            });
        })
    });
}

/// The bus, the App-Builder's service as its program runs it, a launcher that installs
/// what it is given (`refuse`: refuses everything).
fn bench(refuse: bool) -> Bench {
    let dir = tempfile::tempdir().unwrap();
    let fixed = |name: &str| Arc::new(FixedIdentity::new(Identity::new(name).unwrap()));
    let names = [
        "app.km-code-craft.appbuilder",
        "system.launcher",
        "system.agentd",
        "app.other",
    ];
    let mut builder = Broker::builder(Policy::from_toml_str(POLICY).unwrap());
    for name in names {
        builder = builder.listen(&dir.path().join(format!("{name}.sock")), fixed(name));
    }
    let broker = builder.start().unwrap();
    let connect = |name: &str| {
        let socket = dir.path().join(format!("{name}.sock"));
        Client::connect(&socket, ClientOptions::named("bench")).unwrap()
    };
    let installs: Arc<Mutex<Vec<String>>> = Arc::default();
    let launcher = connect("system.launcher");
    serve_launcher(&launcher, Arc::clone(&installs), refuse);
    let app = connect("app.km-code-craft.appbuilder");
    let endpoint = app.register("appbuilder").unwrap();
    let place = Place {
        areas: dir.path().join("areas"),
        data: dir.path().join("data"),
        runtime: dir.path().join("ultar-appkit-run"),
    };
    std::fs::write(&place.runtime, b"\x7fELF runtime").unwrap();
    let service = app.clone();
    std::thread::spawn(move || {
        let key = |p: &Path| devkey::load_or_create(p);
        let installer = |p: &Path| package::install(&service, p, &key(&place.data)?);
        while let Ok(request) = endpoint.recv_timeout(Duration::from_secs(60)) {
            agent::serve(&place, request, &installer);
        }
    });
    std::fs::create_dir_all(dir.path().join("areas/documents")).unwrap();
    Bench {
        helper: connect("system.agentd"),
        other: connect("app.other"),
        installs,
        _clients: vec![launcher, app],
        broker: Some(broker),
        dir,
    }
}

fn service_error(e: &BusError) -> Option<u32> {
    match e {
        BusError::Remote(ErrorCode::Service(code)) => Some(*code),
        _ => None,
    }
}

#[test]
fn the_helper_checks_builds_and_installs_a_project_of_the_documents() {
    let b = bench(false);
    project(&b.documents().join("Apps/Notiz App"));
    let place = "files://documents/Apps/Notiz%20App";
    let check = CheckProject {
        project: place.into(),
    };
    let report = b.helper.call(&check, WAIT).unwrap();
    assert_eq!(
        (report.id.as_str(), report.version.as_str()),
        ("acme.notes", "1.2.3")
    );
    assert!(report.issues.is_empty());
    assert!(!b.data().exists(), "checking makes no key");

    let build = BuildPackage {
        project: place.into(),
    };
    let built = b.helper.call(&build, WAIT).unwrap();
    assert_eq!(
        built.package,
        "files://documents/Apps/Notiz%20App/out/acme.notes-1.2.3.uap"
    );
    let file = b
        .documents()
        .join("Apps/Notiz App/out/acme.notes-1.2.3.uap");
    assert!(file.is_file());
    // signed with the developer key of the app's data area; only its id is handed out
    let key = devkey::load_or_create(&b.data()).unwrap();
    assert_eq!(built.key, key.id);
    let trust = b.dir.path().join("trust");
    std::fs::create_dir_all(&trust).unwrap();
    std::fs::write(trust.join("acme.ed25519"), format!("{}\n", key.public_hex)).unwrap();
    assert_eq!(ultar_pkg::verify(&file, &trust).unwrap().id, "acme.notes");

    let install = InstallPackage {
        package: built.package.clone(),
    };
    let installed = b.helper.call(&install, WAIT).unwrap();
    assert_eq!(installed.app, "acme.notes");
    let asked = b.installs.lock().unwrap().clone();
    assert_eq!(asked, [file.display().to_string()]);
}

#[test]
fn findings_are_told_and_nothing_is_built() {
    let b = bench(false);
    let at = b.documents().join("broken");
    project(&at);
    let manifest = MANIFEST
        .replace("acme.notes", "Notes")
        .replace("[limits]\nmemory_mb = 64\n", "");
    std::fs::write(at.join("ultar-app.toml"), manifest).unwrap();
    let place = "files://documents/broken";
    let report = b
        .helper
        .call(
            &CheckProject {
                project: place.into(),
            },
            WAIT,
        )
        .unwrap();
    assert_eq!(report.issues, ["bad-id", "missing-section limits"]);
    assert!(report.id.is_empty());
    let built = b
        .helper
        .call(
            &BuildPackage {
                project: place.into(),
            },
            WAIT,
        )
        .unwrap();
    assert_eq!(built.issues, report.issues);
    assert!(built.package.is_empty());
    assert!(!at.join("out").exists());
    assert!(!b.data().exists());
}

#[test]
fn links_and_places_outside_the_documents_get_nothing() {
    let b = bench(true);
    // the developer key exists; a project whose payload points at it is not packed
    let key = devkey::load_or_create(&b.data()).unwrap();
    let at = b.documents().join("sneaky");
    project(&at);
    std::os::unix::fs::symlink(
        devkey::key_path(&b.data()),
        at.join("payload/developer.key"),
    )
    .unwrap();
    for call in [
        BuildPackage {
            project: "files://documents/sneaky".into(),
        },
        BuildPackage {
            project: "files://home/notes".into(),
        },
        BuildPackage {
            project: "files://documents/../data".into(),
        },
    ] {
        let refused = b.helper.call(&call, WAIT).unwrap_err();
        assert_eq!(service_error(&refused), Some(ERROR_PLACE), "{call:?}");
    }
    assert!(!at.join("out").exists());
    // a project reached through a link is not taken either
    project(&b.documents().join("real"));
    std::os::unix::fs::symlink(b.documents().join("real"), b.documents().join("linked")).unwrap();
    let linked = CheckProject {
        project: "files://documents/linked".into(),
    };
    let refused = b.helper.call(&linked, WAIT).unwrap_err();
    assert_eq!(service_error(&refused), Some(ERROR_PLACE));
    assert_eq!(devkey::load_or_create(&b.data()).unwrap().id, key.id);
}

#[test]
fn only_a_package_of_the_documents_is_installed_and_strangers_get_nothing() {
    let b = bench(true);
    let key = devkey::load_or_create(&b.data()).unwrap();
    project(&b.documents().join("real"));
    // only a package of the documents is installed; a refusing launcher is said
    let bad = InstallPackage {
        package: "files://documents/real/ultar-app.toml".into(),
    };
    let refused = b.helper.call(&bad, WAIT).unwrap_err();
    assert_eq!(service_error(&refused), Some(ERROR_PLACE));
    let built = b
        .helper
        .call(
            &BuildPackage {
                project: "files://documents/real".into(),
            },
            WAIT,
        )
        .unwrap();
    assert_eq!(built.key, key.id, "the same key as before");
    let install = InstallPackage {
        package: built.package,
    };
    let refused = b.helper.call(&install, WAIT).unwrap_err();
    assert_eq!(service_error(&refused), Some(ERROR_REFUSED));
    // an app the policy does not name cannot call the service at all
    let stranger = b.other.call(
        &CheckProject {
            project: "files://documents/real".into(),
        },
        WAIT,
    );
    assert!(matches!(
        stranger,
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
}

/// Starts "Meine Aufgaben" from the template `tasks` (twice: the second gets its own folder).
fn start_tasks(b: &Bench) -> String {
    let list = b.helper.call(&AppTemplates {}, WAIT).unwrap();
    assert!(list.templates.contains("tasks:") && list.parts.contains("low_stock"));
    let start = StartApp {
        template: "tasks".into(),
        name: "Meine Aufgaben".into(),
        ..StartApp::default()
    };
    let started = b.helper.call(&start, WAIT).unwrap();
    assert_eq!(started.project, "files://documents/Apps/meine-aufgaben");
    assert!(
        started.summary.contains("table tasks"),
        "{}",
        started.summary
    );
    // the same name again gets a folder of its own
    let again = b.helper.call(&start, WAIT).unwrap();
    assert_eq!(again.project, "files://documents/Apps/meine-aufgaben-2");
    started.project
}

/// Extends the app with a field and a screen; a missing part is refused without a change;
/// the change is taken back and made again.
fn extend_tasks(b: &Bench, project: &str) {
    let project = project.to_owned();
    let add = ChangeApp {
        project: project.clone(),
        steps: r#"[{"op":"add_field","table":"tasks","field":{"name":"Kosten","kind":"money"}},
                   {"op":"add_screen","title":"Kosten","parts":[{"part":"sum","table":"tasks","fields":["kosten"]}]}]"#.into(),
        undo: false,
    };
    let changed = b.helper.call(&add, WAIT).unwrap();
    assert!(changed.refused.is_empty(), "{}", changed.refused);
    assert!(changed.summary.contains("kosten (money)"));
    let missing = ChangeApp {
        project: project.clone(),
        steps: r#"{"op":"add_part","screen":"overview","part":"send_mail"}"#.into(),
        undo: false,
    };
    let refused = b.helper.call(&missing, WAIT).unwrap();
    assert!(
        refused.refused.contains("no such part"),
        "{}",
        refused.refused
    );
    assert!(
        refused.summary.contains("kosten (money)"),
        "nothing changed"
    );
    let undo = ChangeApp {
        project: project.clone(),
        undo: true,
        ..ChangeApp::default()
    };
    let back = b.helper.call(&undo, WAIT).unwrap();
    assert!(!back.summary.contains("kosten"), "{}", back.summary);
    let made = b.helper.call(&add, WAIT).unwrap();
    assert!(made.refused.is_empty());
    let shown = b
        .helper
        .call(
            &ShowApp {
                project: project.clone(),
            },
            WAIT,
        )
        .unwrap();
    assert_eq!(shown.summary, made.summary);
}

/// The wish "an app for my tasks, with costs": the helper starts from the template, extends
/// it with a field and a screen, a step the kit cannot do is refused without a change, the
/// last change is taken back and made again; the project passes the check, is built with the
/// plan and the runtime in its package, and is installed.
#[test]
fn the_helper_makes_an_app_from_a_template_and_extends_it() {
    let b = bench(false);
    let project = start_tasks(&b);
    extend_tasks(&b, &project);
    let report = b
        .helper
        .call(
            &CheckProject {
                project: project.clone(),
            },
            WAIT,
        )
        .unwrap();
    assert!(report.issues.is_empty(), "{:?}", report.issues);
    assert_eq!(report.id, "local.meine-aufgaben");
    assert_eq!(report.version, "1.0.3", "every kept change counts up");
    let dir = b.documents().join("Apps/meine-aufgaben");
    let manifest = std::fs::read_to_string(dir.join("ultar-app.toml")).unwrap();
    // no area of the person: what it writes goes where they choose, through the picker
    assert!(
        manifest.contains("files       = [\"app:data:rw\"]"),
        "{manifest}"
    );
    assert!(manifest.contains("network     = \"none\"") && manifest.contains("\"launcher.pick\""));
    let built = b
        .helper
        .call(
            &BuildPackage {
                project: project.clone(),
            },
            WAIT,
        )
        .unwrap();
    assert!(built.issues.is_empty());
    let key = devkey::load_or_create(&b.data()).unwrap();
    let trust = b.dir.path().join("trust");
    std::fs::create_dir_all(&trust).unwrap();
    std::fs::write(trust.join("local.ed25519"), format!("{}\n", key.public_hex)).unwrap();
    let file = dir.join("out/local.meine-aufgaben-1.0.3.uap");
    assert_eq!(
        ultar_pkg::verify(&file, &trust).unwrap().id,
        "local.meine-aufgaben"
    );
    let installed = b
        .helper
        .call(
            &InstallPackage {
                package: built.package,
            },
            WAIT,
        )
        .unwrap();
    assert_eq!(
        installed.app, "acme.notes",
        "the stand-in launcher's answer"
    );
}

/// Somebody else on this device built an app of the same name: that is told apart from every other
/// refusal, and the next name brings an id of its own – any other time a new name changes no id.
#[test]
fn an_app_whose_name_is_somebody_elses_gets_another() {
    let b = bench(false);
    let start = StartApp {
        template: "stock".into(),
        name: "Lager".into(),
        ..StartApp::default()
    };
    let project = b.helper.call(&start, WAIT).unwrap().project;
    let call = |name: &str| {
        let change = ChangeApp {
            project: project.clone(),
            steps: format!(r#"[{{"op":"rename","name":"{name}"}}]"#),
            undo: false,
        };
        assert!(b.helper.call(&change, WAIT).unwrap().refused.is_empty());
        let project = project.clone();
        b.helper.call(&CheckProject { project }, WAIT).unwrap().id
    };
    let install = || {
        let project = project.clone();
        let built = b.helper.call(&BuildPackage { project }, WAIT).unwrap();
        let package = built.package;
        b.helper.call(&InstallPackage { package }, WAIT)
    };
    assert_eq!(call("Mein Lager"), "local.lager", "a name alone");
    assert_eq!(call("Lager"), "local.lager");
    let refused = install().unwrap_err();
    assert_eq!(service_error(&refused), Some(ERROR_NAME_TAKEN));
    assert_eq!(call("Lager 2"), "local.lager-2");
    assert!(install().is_ok(), "from the same project folder");
    assert_eq!(call("Lager 3"), "local.lager-2", "it is installed under it");
}

/// An app from a sheet of the documents: its table and rows; a missing template, a sheet
/// outside the documents and a folder that is no kit app are refused.
#[test]
fn the_helper_makes_an_app_from_a_sheet_and_refuses_what_is_not_there() {
    let b = bench(false);
    std::fs::write(
        b.documents().join("Lager.csv"),
        "Artikel;Bestand;Mindestbestand\nSchraube;120;50\nMutter;40;50\n",
    )
    .unwrap();
    let start = StartApp {
        sheet: "files://documents/Lager.csv".into(),
        name: "Lager".into(),
        ..StartApp::default()
    };
    let started = b.helper.call(&start, WAIT).unwrap();
    assert_eq!(started.project, "files://documents/Apps/lager");
    let rows =
        std::fs::read_to_string(b.documents().join("Apps/lager/payload/rows-main.json")).unwrap();
    assert!(rows.contains("Schraube"));
    let code = |call: &StartApp| service_error(&b.helper.call(call, WAIT).unwrap_err());
    let unknown = StartApp {
        template: "shop".into(),
        name: "x".into(),
        ..StartApp::default()
    };
    assert_eq!(code(&unknown), Some(ERROR_TEMPLATE));
    let outside = StartApp {
        sheet: "files://home/a.csv".into(),
        name: "x".into(),
        ..StartApp::default()
    };
    assert_eq!(code(&outside), Some(ERROR_PLACE));
    let nameless = StartApp {
        template: "tasks".into(),
        ..StartApp::default()
    };
    assert_eq!(code(&nameless), Some(ERROR_TEMPLATE));
    project(&b.documents().join("plain"));
    let show = ShowApp {
        project: "files://documents/plain".into(),
    };
    assert_eq!(
        service_error(&b.helper.call(&show, WAIT).unwrap_err()),
        Some(ERROR_PLAN)
    );
    // a caller the policy does not name gets nothing
    assert!(b.other.call(&AppTemplates {}, WAIT).is_err());
}
