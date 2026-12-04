//! The command line: the contract with the platform layer of ibisOffice.
mod common;

use common::*;
use std::path::PathBuf;
use ultar_office_pick::args::{self, Format, Mode, Open, Title, Usage};

#[test]
fn the_open_command_line_is_read() {
    assert_eq!(parse(&["open"]), Ok(open_request(Open::default())));
    let full = parse(&[
        "open",
        "--multiple",
        "--ext",
        "docx,.XLSX, *.pptx ,docx",
        "--start",
        "/areas/documents",
        "--title-key",
        "import",
        "--ext",
        "odt",
    ])
    .unwrap();
    assert_eq!(full.start, Some(PathBuf::from("/areas/documents")));
    assert_eq!(
        full.mode,
        Mode::Open(Open {
            multiple: true,
            folders: false,
            endings: strings(&["docx", "xlsx", "pptx", "odt"]),
            title: Title::Import,
        })
    );
    let Mode::Open(o) = parse(&["open", "--folders", "--title-key", "picture"])
        .unwrap()
        .mode
    else {
        panic!("open");
    };
    assert!(o.folders && !o.multiple && o.title == Title::Picture);
    // `*`: every file
    let Mode::Open(o) = parse(&["open", "--ext", "docx,*"]).unwrap().mode else {
        panic!("open");
    };
    assert!(o.endings.is_empty());
}

#[test]
fn a_wrong_open_command_line_is_refused() {
    for (line, wrong) in [
        (vec![], Usage::Command),
        (vec!["choose"], Usage::Command),
        (vec!["--multiple", "open"], Usage::Command),
        (vec!["open", "--bogus"], Usage::Option("--bogus".into())),
        (vec!["open", "file.docx"], Usage::Option("file.docx".into())),
        (vec!["open", "--name", "x"], Usage::Option("--name".into())),
        (vec!["open", "--ext"], Usage::Value("--ext".into())),
        (vec!["open", "--start"], Usage::Value("--start".into())),
        (vec!["open", "--ext", "do/cx"], Usage::Bad("--ext".into())),
        (
            vec!["open", "--ext", "docx,,xlsx"],
            Usage::Bad("--ext".into()),
        ),
        (vec!["open", "--ext", ""], Usage::Bad("--ext".into())),
        (
            vec!["open", "--title-key", "export"],
            Usage::Bad("--title-key".into()),
        ),
    ] {
        assert_eq!(parse(&line), Err(wrong), "{line:?}");
    }
    assert_eq!(args::EXIT_USAGE, 64);
}

#[test]
fn the_save_command_line_is_read() {
    let r = parse(&[
        "save",
        "--name",
        "تقرير",
        "--start",
        "/areas/downloads",
        "--format",
        "Word (2007–365):docx,docm",
        "--format",
        "PDF:pdf",
        "--format",
        "All files:*",
    ])
    .unwrap();
    assert_eq!(r.start, Some(PathBuf::from("/areas/downloads")));
    assert_eq!(
        r.mode,
        save_request(
            "تقرير",
            &[
                ("Word (2007–365)", &["docx", "docm"]),
                ("PDF", &["pdf"]),
                ("All files", &[])
            ]
        )
        .mode
    );
    assert_eq!(
        parse(&["save", "--name", "a.docx"]),
        Ok(save_request("a.docx", &[]))
    );
    // a suggestion is only a suggestion: its last step, without control characters
    let Mode::Save(s) = parse(&["save", "--name", "/etc/../x\ny.docx"])
        .unwrap()
        .mode
    else {
        panic!("save");
    };
    assert_eq!(s.name, "xy.docx");
    assert_eq!(
        args::format("Time 12:30:odt"),
        Some(Format {
            label: "Time 12:30".into(),
            endings: strings(&["odt"]),
        })
    );
}

#[test]
fn a_wrong_save_command_line_is_refused() {
    for (line, wrong) in [
        (vec!["save"], Usage::Name),
        (vec!["save", "--format", "PDF:pdf"], Usage::Name),
        (vec!["save", "--name"], Usage::Value("--name".into())),
        (
            vec!["save", "--name", "a", "--multiple"],
            Usage::Option("--multiple".into()),
        ),
        (
            vec!["save", "--name", "a", "--format", "pdf"],
            Usage::Bad("--format".into()),
        ),
        (
            vec!["save", "--name", "a", "--format", ":pdf"],
            Usage::Bad("--format".into()),
        ),
        (
            vec!["save", "--name", "a", "--format", "PDF:"],
            Usage::Bad("--format".into()),
        ),
        (
            vec!["save", "--name", "a", "--format", "P\nDF:pdf"],
            Usage::Bad("--format".into()),
        ),
    ] {
        assert_eq!(parse(&line), Err(wrong), "{line:?}");
    }
}
