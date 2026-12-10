//! The helper's door with the real office program (not the stand-in of `tests/agent.rs`):
//! `ULTAR_OFFICE_BIN=<…/ibisOffice> ULTAR_OFFICE_DOC=<a .docx> [ULTAR_OFFICE_RUNTIME_LIB=<…/runtime/lib>]
//!  cargo test -p ultar-office-suite --test real_office -- --include-ignored --nocapture`.
//! With `ULTAR_OFFICE_RUNTIME_LIB` the program is started through that directory's loader, as in
//! the cell. A plain `cargo test` shows the test as "ignored" (the program is only on a builder,
//! `pruefung/nachweis.sh`); run on purpose without `ULTAR_OFFICE_BIN` it fails: nothing would be
//! checked.

use std::path::PathBuf;
use ultar_office_suite::agent::job;
use ultar_office_suite::run::{run, Office};
use ultar_office_suite::LOADER;

const PLACE: &str = "files://documents/a.docx";

fn bench(tag: &str) -> (PathBuf, Office) {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let (Some(bin), Some(doc)) = (var("ULTAR_OFFICE_BIN"), var("ULTAR_OFFICE_DOC")) else {
        panic!(
            "real_office: ULTAR_OFFICE_BIN / ULTAR_OFFICE_DOC are not set – nothing was checked"
        );
    };
    let root = std::env::temp_dir().join(format!("ultar-office-real-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("areas/documents")).unwrap();
    std::fs::create_dir_all(root.join("outside")).unwrap();
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::copy(&doc, root.join("areas/documents/a.docx")).unwrap();
    std::fs::copy(&doc, root.join("outside/secret.docx")).unwrap();
    let data = root.join("data");
    let env = vec![
        ("HOME", data.clone().into_os_string()),
        ("XDG_CONFIG_HOME", data.join("config").into_os_string()),
        ("XDG_DATA_HOME", data.join("share").into_os_string()),
        ("XDG_CACHE_HOME", data.join("cache").into_os_string()),
    ];
    let office = match var("ULTAR_OFFICE_RUNTIME_LIB") {
        Some(lib) => {
            let lib = PathBuf::from(lib);
            let mut office = Office::new(lib.join(LOADER), root.join("areas"), env);
            office.lead = vec!["--library-path".into(), lib.into_os_string(), bin.into()];
            office
        }
        None => Office::new(PathBuf::from(bin), root.join("areas"), env),
    };
    let mut office = office;
    office.backups = Some(root.join("data/backups"));
    (root, office)
}

/// A piece of the document's text to replace: the start of its first word (any script).
fn word(text: &str) -> String {
    text.split(|c: char| !c.is_alphabetic())
        .find(|w| w.chars().count() >= 2)
        .expect("the document has a word")
        .chars()
        .take(4)
        .collect()
}

/// The bytes of `file`.
fn read(file: &std::path::Path) -> Vec<u8> {
    std::fs::read(file).unwrap()
}

/// The document as it was before the change lies in the app's data, once.
fn the_old_document_is_kept(root: &std::path::Path, before: &[u8]) {
    let copies: Vec<_> = std::fs::read_dir(root.join("data/backups"))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(copies.len(), 1, "one copy for one saved change");
    assert_eq!(
        read(&copies[0].path()),
        before,
        "the copy is the document before the change"
    );
}

/// A file outside the areas never reaches the program; an address made to leave them neither.
fn nothing_leaves_the_areas(root: &std::path::Path, areas: &std::path::Path, before: &[u8]) {
    assert!(job(
        false,
        "docx_get_text",
        "{}",
        "files://documents/../../outside/secret.docx",
        areas
    )
    .is_err());
    assert_eq!(read(&root.join("outside/secret.docx")), before);
}

#[test]
#[ignore = "needs the real office program: set ULTAR_OFFICE_BIN and ULTAR_OFFICE_DOC, run with --include-ignored"]
fn the_real_program_reads_changes_after_a_yes_and_refuses_the_rest() {
    let (root, office) = bench("all");
    let areas = root.join("areas");
    let file = areas.join("documents/a.docx");
    let before = std::fs::read(&file).unwrap();
    let call = |change: bool, tool: &str, args: &str, place: &str| {
        run(&office, &job(change, tool, args, place, &areas).unwrap())
    };

    // reading: the text comes back, the file stays as it was
    let text = call(false, "docx_get_text", "{}", PLACE).unwrap();
    eprintln!(
        "real_office: read {} bytes: {}",
        text.len(),
        text.chars().take(120).collect::<String>()
    );
    assert!(text.len() > 20, "no text: {text}");
    assert_eq!(read(&file), before, "reading changed the file");

    // a changing tool in a reading call: the program itself says no, the file stays
    let body: serde_json::Value = serde_json::from_str(&text).unwrap();
    let find = word(body["text"].as_str().expect("the answer carries the text"));
    let replace = serde_json::json!({ "find": find, "replace": "ULTARTEST" }).to_string();
    let refused = call(false, "docx_replace_text", &replace, PLACE);
    eprintln!("real_office: read-only answer: {refused:?}");
    assert!(refused.is_err());
    assert_eq!(read(&file), before, "a refused change changed the file");

    // the change: saved to the same file, read back
    let changed = call(true, "docx_replace_text", &replace, PLACE).unwrap();
    eprintln!("real_office: change answer: {changed}");
    let answer: serde_json::Value = serde_json::from_str(&changed).unwrap();
    assert!(
        answer["replaced"].as_u64().unwrap_or(0) >= 1,
        "nothing was replaced"
    );
    assert_ne!(read(&file), before, "the change was not saved");
    the_old_document_is_kept(&root, &before);
    let after = call(false, "docx_get_text", "{}", PLACE).unwrap();
    assert!(
        after.contains("ULTARTEST"),
        "the new text is not in the document"
    );

    nothing_leaves_the_areas(&root, &areas, &before);

    // the catalogue of the program holds the tools the contract names
    let version = call(false, "app_get_version", "{}", "").unwrap();
    eprintln!("real_office: version: {version}");
    assert!(version.contains("0.8.10"), "{version}");
    let _ = std::fs::remove_dir_all(&root);
}
