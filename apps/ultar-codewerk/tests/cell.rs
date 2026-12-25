//! The cell of `code_test` (OFFEN-PLAN 11.21): a test program that got past the judge still opens no
//! document of the person, though the workshop beside it may. The toolchain is a stand-in here:
//! its `cargo` names a tiny program made by hand, static like every program of the real one
//! (`tests/toolchain.rs` runs the real tests in the same cell).
#![cfg(target_arch = "x86_64")]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use ultar_codewerk::agent::act;
use ultar_codewerk::place::Place;

const CELL: &str = env!("CARGO_BIN_EXE_ultar-codewerk-zelle");
/// What the program says when it could not open the file, and when it could.
const CLOSED: &[u8] = b"test result: ok. 1 passed; it was refused\n";
const OPENED: &[u8] = b"test result: FAILED. it read the document\n";

/// A program without a loader that opens `file` and says whether it could.
fn opens(file: &Path) -> Vec<u8> {
    const LOAD: u64 = 0x40_0000;
    const HEAD: u64 = 64 + 56;
    let path = [file.as_os_str().as_encoded_bytes(), b"\0"].concat();
    let mut code: Vec<u8> = Vec::new();
    // open(path, 0, 0)
    code.extend([0xb8, 2, 0, 0, 0, 0x48, 0x8d, 0x3d]);
    let path_at = code.len();
    code.extend([0; 4]);
    code.extend([0x31, 0xf6, 0x31, 0xd2, 0x0f, 0x05, 0x85, 0xc0]);
    // the one text, over it with the other when the answer was not negative
    code.extend([0x48, 0x8d, 0x35]);
    let closed_at = code.len();
    code.extend([0; 4]);
    code.extend([0x78, 7, 0x48, 0x8d, 0x35]);
    let opened_at = code.len();
    code.extend([0; 4]);
    // write(1, text, length), exit(0)
    code.push(0xba);
    code.extend((CLOSED.len() as u32).to_le_bytes());
    code.extend([0xb8, 1, 0, 0, 0, 0xbf, 1, 0, 0, 0, 0x0f, 0x05]);
    code.extend([0x31, 0xff, 0xb8, 60, 0, 0, 0, 0x0f, 0x05]);
    let mut data = code.len();
    for (at, text) in [
        (path_at, &path[..]),
        (closed_at, CLOSED),
        (opened_at, OPENED),
    ] {
        let way = (data - (at + 4)) as u32;
        code[at..at + 4].copy_from_slice(&way.to_le_bytes());
        data += text.len();
    }
    code.extend([&path[..], CLOSED, OPENED].concat());

    let mut elf = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0".to_vec();
    elf.extend([2, 0, 62, 0, 1, 0, 0, 0]);
    for word in [LOAD + HEAD, 64, 0] {
        elf.extend(word.to_le_bytes());
    }
    elf.extend([0, 0, 0, 0, 64, 0, 56, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
    // one part of the file, readable and executable
    elf.extend([1, 0, 0, 0, 5, 0, 0, 0]);
    let size = HEAD + code.len() as u64;
    for word in [0, LOAD, LOAD, size, size, 0x1000] {
        elf.extend(word.to_le_bytes());
    }
    elf.extend(code);
    elf
}

fn program(at: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, bytes).unwrap();
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_test_that_got_past_the_judge_opens_no_document() {
    let tmp = tempfile::tempdir().unwrap();
    let document = tmp.path().join("areas/documents/geheim.txt");
    std::fs::create_dir_all(document.parent().unwrap()).unwrap();
    std::fs::write(&document, "4711").unwrap();
    let test = tmp.path().join("logik-test");
    program(&test, &opens(&document));
    // by itself it reads the document
    let alone = Command::new(&test).output().unwrap();
    assert_eq!(alone.stdout, OPENED);

    let rust = tmp.path().join("rust");
    let said = format!(
        r#"{{"reason":"compiler-artifact","target":{{"name":"logik"}},"executable":"{}"}}"#,
        test.display()
    );
    program(
        &rust.join("bin/cargo"),
        format!("#!/bin/sh\necho '{said}'\n").as_bytes(),
    );
    std::fs::create_dir_all(rust.join("sdk/vendor")).unwrap();
    let mut place = Place {
        areas: tmp.path().join("areas"),
        data: tmp.path().join("data"),
        rust,
        cell: CELL.into(),
    };
    let start = [("name".to_owned(), "Kasse".to_owned())];
    let (ok, text) = act(&place, "code_start", &start);
    assert!(ok, "{text}");
    let project = "files://documents/Apps/kasse".to_owned();
    let project = [("project".to_owned(), project)];
    let (ok, text) = act(&place, "code_test", &project);
    assert!(ok && text.contains("it was refused"), "{text}");
    // without its cell no test runs at all
    place.cell = tmp.path().join("none");
    let (ok, text) = act(&place, "code_test", &project);
    assert!(!ok && text.contains("no test was run"), "{text}");
}

#[test]
fn the_cell_reads_makes_reaches_and_starts_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let said = |word: &str| {
        let ran = Command::new(CELL)
            .arg(word)
            .current_dir(tmp.path())
            .output();
        let ran = ran.unwrap();
        (ran.status.code(), String::from_utf8(ran.stdout).unwrap())
    };
    let (code, text) = said("check");
    assert!(
        code == Some(0) && text.contains("codewerk-zelle: closed"),
        "{text}"
    );
    // (the same questions with nothing given up)
    let (code, text) = said("look");
    assert!(
        code == Some(1) && text.contains("codewerk-zelle: OPEN"),
        "{text}"
    );
    // a program that is not there, and none at all
    assert_eq!(said("/none").0, Some(71));
    assert_eq!(Command::new(CELL).status().unwrap().code(), Some(64));
}
