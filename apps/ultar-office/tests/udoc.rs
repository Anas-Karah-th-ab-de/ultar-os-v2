//! `udoc`, the command line of the office library for the assistant and scripts (OFFEN-PLAN
//! 11.4): the program itself is run, as the helper runs it, on files in a temporary folder.

use std::path::PathBuf;
use std::process::Command;

const UDOC: &str = env!("CARGO_BIN_EXE_udoc");

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ultar-udoc-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Runs `udoc` with `args`: exit code, standard output.
fn udoc(args: &[&str]) -> (i32, String) {
    let out = Command::new(UDOC).args(args).output().unwrap();
    let code = out.status.code().unwrap_or(-1);
    (code, String::from_utf8(out.stdout).unwrap())
}

/// Runs `udoc --json` and returns the parsed answer.
fn json(args: &[&str]) -> serde_json::Value {
    let mut all = vec!["--json"];
    all.extend_from_slice(args);
    let (_, out) = udoc(&all);
    serde_json::from_str(out.trim()).unwrap()
}

fn path(d: &std::path::Path, name: &str) -> String {
    d.join(name).to_string_lossy().into_owned()
}

#[test]
fn a_docx_is_made_read_counted_and_changed() {
    let d = dir("docx");
    let file = path(&d, "brief.docx");
    let made = json(&["create", &file, "# Titel\\n\\nمرحبا Welt, Welt"]);
    assert_eq!(made["ok"], true);
    let (code, text) = udoc(&["text", &file]);
    assert_eq!(code, 0);
    assert!(
        text.contains("Titel") && text.contains("مرحبا Welt"),
        "{text}"
    );
    let info = json(&["info", &file]);
    assert_eq!(info["result"]["kind"], "doc");
    assert_eq!(info["result"]["words"], 4);
    assert_eq!(info["result"]["tables"], 0);
    let replaced = json(&["replace", &file, "Welt", "عالم"]);
    assert_eq!(replaced["result"], 2);
    let (_, text) = udoc(&["text", &file]);
    assert!(text.contains("مرحبا عالم, عالم"), "{text}");
}

#[test]
fn a_workbook_is_made_calculated_read_and_converted() {
    let d = dir("xlsx");
    let book = path(&d, "zahlen.xlsx");
    assert_eq!(json(&["create", &book, "a,b\\n1,2"])["ok"], true);
    let set = json(&["sheet-set", &book, "Sheet1!C2", "=A2+B2"]);
    assert_eq!(set["result"], "3");
    let (code, cell) = udoc(&["sheet-get", &book, "Sheet1!C2"]);
    assert_eq!(code, 0);
    assert_eq!(cell.trim(), "3 [=A2+B2]");
    assert_eq!(json(&["eval", "=SUM(1,2,3)*2"])["result"], "12");
    let csv = path(&d, "zahlen.csv");
    assert_eq!(json(&["convert", &book, &csv])["ok"], true);
    let written = std::fs::read_to_string(&csv).unwrap();
    assert!(written.contains("1,2,3"), "{written}");
}

#[test]
fn lines_are_read_and_inserted_in_a_text_file() {
    let d = dir("text");
    let file = path(&d, "notiz.txt");
    assert_eq!(json(&["create", &file, "eins\\nzwei"])["ok"], true);
    assert_eq!(json(&["insert", &file, "2", "سطر"])["ok"], true);
    assert_eq!(json(&["insert", &file, "0", "ende"])["ok"], true);
    let (code, lines) = udoc(&["lines", &file, "1", "9"]);
    assert_eq!(code, 0);
    assert_eq!(lines, "1: eins\n2: سطر\n3: zwei\n4: ende\n");
}

#[test]
fn mistakes_end_with_a_reason_and_a_nonzero_exit() {
    let d = dir("errors");
    let (code, out) = udoc(&["--json", "frobnicate"]);
    assert_eq!(code, 1);
    let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["ok"], false);
    assert!(v["error"].as_str().unwrap().contains("unknown command"));
    let missing = path(&d, "fehlt.docx");
    let (code, _) = udoc(&["text", &missing]);
    assert_eq!(code, 1);
    let (code, _) = udoc(&["eval", "=1/0"]);
    assert_eq!(code, 1, "an error value of a formula is an error");
    let (code, help) = udoc(&["--help"]);
    assert_eq!(code, 0);
    assert!(help.contains("udoc info"));
}
