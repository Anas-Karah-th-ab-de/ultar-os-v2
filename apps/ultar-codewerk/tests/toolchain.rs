//! The whole W3 path with the real toolchain: start a project from the template, test its
//! logic, build the program, change it, see the judge and the compiler answer. Runs only where
//! `ULTAR_TEST_RUST` names a toolchain made by tools/werkstatt/make-rust-toolchain.sh (CI: job
//! `test`, step „Code-Werkstatt with its real Rust toolchain“; without it the test says so and
//! passes).

use std::path::PathBuf;
use ultar_codewerk::agent::act;
use ultar_codewerk::place::Place;

fn args(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

const PROJECT: &str = "files://documents/Apps/einkaufsliste";

fn with_project(extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut a = args(&[("project", PROJECT)]);
    a.extend(args(extra));
    a
}

#[test]
fn a_project_is_tested_built_and_refused_when_wrong() {
    let Some(rust) = std::env::var_os("ULTAR_TEST_RUST").map(PathBuf::from) else {
        eprintln!("ULTAR_TEST_RUST not set: toolchain test skipped");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("areas/documents")).unwrap();
    let place = Place {
        areas: tmp.path().join("areas"),
        data: tmp.path().join("data"),
        rust,
        cell: env!("CARGO_BIN_EXE_ultar-codewerk-zelle").into(),
    };
    let (ok, text) = act(&place, "code_start", &args(&[("name", "Einkaufsliste")]));
    assert!(ok, "{text}");
    let (ok, text) = act(&place, "code_test", &with_project(&[]));
    assert!(ok && text.contains("2 passed"), "{text}");
    let (ok, text) = act(&place, "code_build", &with_project(&[]));
    assert!(ok && text.contains("version 1.0.1"), "{text}");
    let program = tmp
        .path()
        .join("areas/documents/Apps/einkaufsliste/payload/app");
    let head = std::fs::read(&program).unwrap();
    assert_eq!(&head[..4], b"\x7fELF");
    // the App-Builder takes the project as it is: it checks, packs and signs it
    let dir = tmp.path().join("areas/documents/Apps/einkaufsliste");
    let checked = ultar_appbuilder::project::check(&dir).unwrap();
    assert_eq!(
        (checked.id.as_str(), checked.version.as_str()),
        ("local.einkaufsliste", "1.0.1")
    );
    wrong_code_is_answered(&place);
}

/// A failing test, a compile error and a refused word come back so a model can fix them.
fn wrong_code_is_answered(place: &Place) {
    let broken = "#[test]\nfn adds_twice() { let mut s = logik::State::default(); s.add(\"a\"); assert_eq!(s.entries.len(), 2); }\n";
    let (ok, _) = act(
        place,
        "code_write",
        &with_project(&[("file", "tests/zwei.rs"), ("text", broken)]),
    );
    assert!(ok);
    let (ok, text) = act(place, "code_test", &with_project(&[]));
    assert!(!ok && text.contains("adds_twice"), "{text}");
    // a compile error comes back as file:line: error
    let edit = [
        ("file", "src/lib.rs"),
        ("old", "pub fn remove(&mut self, n: usize)"),
        ("new", "pub fn remove(&mut self, n: usize) -> u8"),
    ];
    assert!(act(place, "code_edit", &with_project(&edit)).0);
    let (ok, text) = act(place, "code_build", &with_project(&[]));
    assert!(
        !ok && text.contains("src/lib.rs:") && text.contains("error[E0308]"),
        "{text}"
    );
    // the judge refuses before anything is written
    let bad = [
        ("file", "src/lib.rs"),
        (
            "text",
            "pub fn f() { std::fs::remove_dir_all(\"/\").ok(); }",
        ),
    ];
    let (ok, text) = act(place, "code_write", &with_project(&bad));
    assert!(!ok && text.contains("`fs`"), "{text}");
}
