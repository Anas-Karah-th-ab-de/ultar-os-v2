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
    BuildPackage, CheckProject, InstallPackage, ERROR_PLACE, ERROR_REFUSED,
};
use ultar_bus::messages::launcher::{Install, InstallReply};
use ultar_bus::{
    Broker, BusError, Client, ClientOptions, ErrorCode, FixedIdentity, Identity, Policy,
};

const POLICY: &str = r#"
[[rule]]
identity = "app.km-code-craft.appbuilder"
register = ["appbuilder"]
call     = ["launcher.install"]

[[rule]]
identity = "system.launcher"
register = ["launcher"]

[[rule]]
identity = "system.agentd"
call     = ["appbuilder.check_project", "appbuilder.build_package", "appbuilder.install_package"]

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
            let _ = request.respond(|install: Install| {
                asked.lock().unwrap().push(install.package);
                if refuse {
                    return Err(ErrorCode::Service(7));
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
    };
    let service = app.clone();
    std::thread::spawn(move || {
        let installer = |p: &Path| package::install(&service, p);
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
