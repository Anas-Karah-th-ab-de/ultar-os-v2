//! Check → build → install, with real files, the real package format and a launcher double.

use std::path::{Path, PathBuf};
use ultar_appbuilder::state::{run, Command, Event, Phase, State, Target};
use ultar_appbuilder::{view, AppError, Issue};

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

fn project(dir: &Path, manifest: &str) -> PathBuf {
    let p = dir.join("notes");
    std::fs::create_dir_all(p.join("assets")).unwrap();
    std::fs::create_dir_all(p.join("payload")).unwrap();
    std::fs::write(p.join("assets/icon.svg"), "<svg/>").unwrap();
    std::fs::write(p.join("payload/notes"), b"\x7fELF").unwrap();
    std::fs::write(p.join("ultar-app.toml"), manifest).unwrap();
    p
}

fn no_launcher(_: &Path) -> Result<String, AppError> {
    Err(AppError::NoLauncher)
}

#[test]
fn check_build_and_install_a_project() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = project(tmp.path(), MANIFEST);
    let data = tmp.path().join("data");
    let mut s = State::default();
    s.set_project(dir.to_str().unwrap());
    assert_eq!(s.act(Target::Install), None); // nothing built yet
    assert_eq!(s.phase, Phase::Failed(AppError::NotChecked));

    let cmd = s.act(Target::Check).unwrap();
    assert!(s.busy());
    assert_eq!(s.act(Target::Build), None); // busy: nothing starts twice
    s.event(run(cmd, &data, &no_launcher));
    assert_eq!(
        s.phase,
        Phase::Checked {
            id: "acme.notes".into(),
            version: "1.2.3".into()
        }
    );

    let cmd = s.act(Target::Build).unwrap();
    s.event(run(cmd, &data, &no_launcher));
    let pkg = s.package.clone().unwrap();
    assert_eq!(pkg, dir.join("out/acme.notes-1.2.3.uap"));
    let key = s.key.clone().unwrap();
    // The package verifies with the developer key under the publisher's name, and only then.
    let trust = tmp.path().join("trust");
    std::fs::create_dir_all(&trust).unwrap();
    assert!(ultar_pkg::verify(&pkg, &trust).is_err());
    std::fs::write(trust.join("acme.ed25519"), &key.public_hex).unwrap();
    let m = ultar_pkg::verify(&pkg, &trust).unwrap();
    assert_eq!((m.id.as_str(), m.arch.as_str()), ("acme.notes", "x86_64"));
    // No leftovers next to the package.
    let names: Vec<String> = std::fs::read_dir(dir.join("out"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["acme.notes-1.2.3.uap".to_string()]);

    // Install: no launcher → honest error; with the launcher → installed.
    let cmd = s.act(Target::Install).unwrap();
    s.event(run(cmd.clone(), &data, &no_launcher));
    assert_eq!(s.phase, Phase::Failed(AppError::NoLauncher));
    let ok = |p: &Path| -> Result<String, AppError> {
        assert!(p.ends_with("acme.notes-1.2.3.uap"));
        Ok("acme.notes".into())
    };
    s.event(run(cmd, &data, &ok));
    assert_eq!(s.phase, Phase::Installed("acme.notes".into()));

    // The same developer key signs the next build.
    let again = run(Command::Build(dir), &data, &no_launcher);
    let Event::Built(Ok((_, k2))) = again else {
        panic!("second build failed")
    };
    assert_eq!(k2.public_hex, key.public_hex);
}

#[test]
fn every_problem_of_a_bad_project_is_listed_and_nothing_is_built() {
    let tmp = tempfile::tempdir().unwrap();
    let bad = MANIFEST
        .replace("id = \"acme.notes\"", "id = \"notes\"")
        .replace("version = \"1.2.3\"", "version = \"1.2\"")
        .replace("kind = \"native\"", "kind = \"compat-apk\"")
        .replace("arch = \"x86_64\"", "")
        .replace("name = \"app.notes.name\"", "name = \"Notes\"")
        .replace("network = \"none\"", "network = \"everywhere\"")
        .replace("[limits]\nmemory_mb = 64\n", "")
        .replace("exec = \"/app/notes\"", "exec = \"/app/missing\"");
    let dir = project(tmp.path(), &bad);
    let ev = run(
        Command::Build(dir.clone()),
        &tmp.path().join("d"),
        &no_launcher,
    );
    let Event::Built(Err(AppError::Issues(issues))) = ev else {
        panic!("expected issues")
    };
    for expected in [
        Issue::BadId,
        Issue::BadVersion,
        Issue::BadKind,
        Issue::NameNotKey,
        Issue::BadArch,
        Issue::ExecMissing,
        Issue::MissingSection("limits"),
        Issue::BadNetwork,
    ] {
        assert!(issues.contains(&expected), "{expected:?} in {issues:?}");
    }
    assert!(!dir.join("out").exists());
    // No manifest / damaged manifest / empty payload.
    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert_eq!(
        ultar_appbuilder::project::check(&empty),
        Err(vec![Issue::NoManifest])
    );
    std::fs::write(empty.join("ultar-app.toml"), "id = [").unwrap();
    assert_eq!(
        ultar_appbuilder::project::check(&empty),
        Err(vec![Issue::ManifestDamaged])
    );
    let dir = project(tmp.path(), MANIFEST);
    std::fs::remove_dir_all(dir.join("payload")).unwrap();
    std::fs::create_dir_all(dir.join("payload")).unwrap();
    assert_eq!(
        ultar_appbuilder::project::check(&dir),
        Err(vec![Issue::NoPayload])
    );
}

#[test]
fn empty_project_field_is_refused_without_work() {
    let mut s = State::default();
    assert_eq!(s.act(Target::Check), None);
    assert!(matches!(s.phase, Phase::Failed(_)));
    assert_eq!(s.act(Target::Project), None);
}

/// What a pointer click on `id` reports, mapped the way the window maps it (`built.targets`).
fn click(
    ui: &mut ultar_ui::ui::Ui,
    built: &view::Built,
    id: ultar_ui::ui::NodeId,
) -> Option<Target> {
    use ultar_ui::event::{ActionKind, Event as Input, PointerButton};
    ui.layout();
    let pos = ui.rect(id).expect("shown").center();
    let mut actions = Vec::new();
    for input in [
        Input::PointerMove { pos },
        Input::PointerDown {
            pos,
            button: PointerButton::Primary,
        },
        Input::PointerUp {
            pos,
            button: PointerButton::Primary,
        },
    ] {
        actions.extend(ui.handle(input).actions);
    }
    actions
        .iter()
        .find(|a| a.kind == ActionKind::Activated)
        .and_then(|a| built.targets.get(&a.node).copied())
}

/// The window's buttons, clicked with the pointer: Check, Build and Install each report their
/// step and the step runs (no dead button); Install is disabled until a package is built.
#[test]
fn the_buttons_of_the_window_start_their_step() {
    use ultar_appbuilder::i18n;
    use ultar_i18n::Lang;
    use ultar_ui::paint::PaintEnv;
    use ultar_ui::tokens::{InputMode, ThemeKind};
    let tmp = tempfile::tempdir().unwrap();
    let dir = project(tmp.path(), MANIFEST);
    let data = tmp.path().join("data");
    let mut ui = ultar_ui::ui::Ui::new(
        PaintEnv::new(Lang::Ar, ThemeKind::Dark),
        InputMode::Pointer,
        ultar_ui::Size::new(960.0, 640.0),
        i18n::translator(Lang::Ar),
    )
    .unwrap();
    let mut s = State::default();
    s.set_project(dir.to_str().unwrap());
    let installed = |_: &Path| -> Result<String, AppError> { Ok("acme.notes".into()) };
    let mut built = view::build(&mut ui, &s).unwrap();
    let node = |built: &view::Built, t: Target| {
        built
            .targets
            .iter()
            .find(|(_, x)| **x == t)
            .map(|(n, _)| *n)
            .unwrap()
    };
    assert!(
        ui.is_disabled(node(&built, Target::Install)),
        "nothing built yet"
    );
    for (target, after) in [
        (
            Target::Check,
            Phase::Checked {
                id: "acme.notes".into(),
                version: "1.2.3".into(),
            },
        ),
        (
            Target::Build,
            Phase::Built(dir.join("out/acme.notes-1.2.3.uap")),
        ),
        (Target::Install, Phase::Installed("acme.notes".into())),
    ] {
        let id = node(&built, target);
        assert!(!ui.is_disabled(id), "{target:?} can be clicked");
        assert_eq!(click(&mut ui, &built, id), Some(target));
        let cmd = s.act(target).expect("the click starts its step");
        s.event(run(cmd, &data, &installed));
        assert_eq!(s.phase, after);
        built = view::build(&mut ui, &s).unwrap();
    }
}

/// The way out of a name that is somebody else's here: a button with the name offered; a project
/// that is not from the kit is its maker's to change. (The whole way: `tools/werkstatt-e2e`.)
#[test]
fn a_name_that_is_taken_shows_a_way_out() {
    use ultar_ui::widgets::Label;
    let mut ui = ultar_ui::ui::Ui::new(
        ultar_ui::paint::PaintEnv::new(ultar_i18n::Lang::En, ultar_ui::tokens::ThemeKind::Dark),
        ultar_ui::tokens::InputMode::Pointer,
        ultar_ui::Size::new(960.0, 640.0),
        ultar_appbuilder::i18n::translator(ultar_i18n::Lang::En),
    )
    .unwrap();
    let mut s = State::default();
    s.set_project("/documents/Apps/lager");
    assert_eq!(s.act(Target::Rename), None, "nothing is offered");
    for (offer, hint) in [("Lager 2", false), ("", true)] {
        s.phase = Phase::Failed(AppError::NameTaken {
            name: "Lager".into(),
            offer: offer.into(),
        });
        let built = view::build(&mut ui, &s).unwrap();
        let said: Vec<Label> = ui.a11y_tree().into_iter().filter_map(|n| n.name).collect();
        assert!(said.iter().any(|l| format!("{l:?}").contains("name-taken")));
        assert_eq!(
            said.contains(&Label::key("appbuilder.error.name-taken.id")),
            hint
        );
        let button = built.node(Target::Rename);
        assert_eq!(
            button.and_then(|id| click(&mut ui, &built, id)).is_some(),
            !hint
        );
    }
    assert_eq!(s.act(Target::Rename), None);
    s.phase = Phase::Failed(AppError::NameTaken {
        name: "Lager".into(),
        offer: "Lager 2".into(),
    });
    let work = Command::Rename("/documents/Apps/lager".into(), "Lager 2".into());
    assert_eq!(s.act(Target::Rename), Some(work));
}

/// OFFEN-PLAN 11.13: the window is built anew after every step; the keyboard stays on the button
/// the person used, also when it was disabled while the step ran.
#[test]
fn the_keyboard_stays_where_the_person_works() {
    use ultar_appbuilder::i18n;
    use ultar_i18n::Lang;
    use ultar_ui::paint::PaintEnv;
    use ultar_ui::tokens::{InputMode, ThemeKind};
    let tmp = tempfile::tempdir().unwrap();
    let dir = project(tmp.path(), MANIFEST);
    let mut ui = ultar_ui::ui::Ui::new(
        PaintEnv::new(Lang::En, ThemeKind::Dark),
        InputMode::Pointer,
        ultar_ui::Size::new(960.0, 640.0),
        i18n::translator(Lang::En),
    )
    .unwrap();
    let mut s = State::default();
    s.set_project(dir.to_str().unwrap());
    let first = view::build(&mut ui, &s).unwrap();
    assert_eq!(ui.focused(), first.project, "the window opens in the field");
    let check = first.node(Target::Check).unwrap();
    assert_eq!(click(&mut ui, &first, check), Some(Target::Check));
    let cmd = s.act(Target::Check).unwrap();
    let busy = view::rebuild(&mut ui, &s, &first).unwrap();
    assert!(ui.is_disabled(busy.node(Target::Check).unwrap()));
    assert_eq!(ui.focused(), None, "not in the project field");
    s.event(run(cmd, tmp.path(), &no_launcher));
    let done = view::rebuild(&mut ui, &s, &busy).unwrap();
    assert_eq!(ui.focused(), done.node(Target::Check));
}
