//! The answer on standard output and the exit code; every path is checked once more against
//! the file system right before it is printed.
mod common;

use common::*;
use std::path::Path;
use ultar_office_pick::output::{self, EXIT_CANCELLED, EXIT_CHOSEN};
use ultar_office_pick::place::{FsError, Kind, Loc};
use ultar_office_pick::state::Outcome;

#[test]
fn a_cancelled_dialog_prints_nothing_and_ends_with_one() {
    let t = Tmp::new();
    let roots = t.roots();
    let a = output::answer(&roots, &Outcome::Cancelled).unwrap();
    assert_eq!((a.code, a.stdout.as_str()), (EXIT_CANCELLED, ""));
    let nothing = Outcome::Opened {
        kind: Kind::File,
        locs: Vec::new(),
    };
    let a = output::answer(&roots, &nothing).unwrap();
    assert_eq!((a.code, a.stdout.as_str()), (EXIT_CANCELLED, ""));
    assert_eq!((EXIT_CHOSEN, EXIT_CANCELLED, output::EXIT_ERROR), (0, 1, 2));
}

#[test]
fn every_path_is_checked_once_more_before_it_is_printed() {
    let t = Tmp::new();
    board(&t);
    let roots = t.roots();
    let file = loc(&roots, "documents", &["تقرير.docx"]);
    let opened = |locs: Vec<Loc>, kind| Outcome::Opened { kind, locs };
    let a = output::answer(&roots, &opened(vec![file.clone()], Kind::File)).unwrap();
    assert_eq!(
        a.stdout,
        format!("{}\n", t.path("documents/تقرير.docx").display())
    );
    assert!(a
        .stdout
        .lines()
        .all(|l| Path::new(l).starts_with(t.areas())));
    // a folder where a file was asked for, and the other way round
    let folder = loc(&roots, "documents", &["عقود"]);
    assert!(output::answer(&roots, &opened(vec![folder.clone()], Kind::File)).is_err());
    assert!(output::answer(&roots, &opened(vec![file.clone()], Kind::Folder)).is_err());
    // one bad entry: nothing is printed at all
    let gone = loc(&roots, "documents", &["gone.docx"]);
    assert_eq!(
        output::answer(&roots, &opened(vec![file.clone(), gone], Kind::File)),
        Err(FsError::Gone)
    );
    // the file is swapped for a link after it was chosen
    std::fs::remove_file(t.path("documents/تقرير.docx")).unwrap();
    t.link("documents/تقرير.docx", &t.0.join("outside/secret.docx"));
    assert_eq!(
        output::answer(&roots, &opened(vec![file], Kind::File)),
        Err(FsError::Link)
    );
}

#[test]
fn a_path_to_save_under_is_checked_once_more_before_it_is_printed() {
    let t = Tmp::new();
    board(&t);
    let roots = t.roots();
    let folder = loc(&roots, "documents", &["عقود"]);
    let opened = |locs: Vec<Loc>, kind| Outcome::Opened { kind, locs };
    // the folder to save in is swapped for a link
    let saved = |folder: &Loc, name: &str| Outcome::Saved {
        folder: folder.clone(),
        name: name.to_owned(),
        format: None,
    };
    assert!(output::answer(&roots, &saved(&folder, "new.docx")).is_ok());
    std::fs::remove_file(t.path("documents/عقود/عقد.docx")).unwrap();
    std::fs::remove_dir(t.path("documents/عقود")).unwrap();
    t.link("documents/عقود", &t.0.join("outside"));
    assert_eq!(
        output::answer(&roots, &saved(&folder, "new.docx")),
        Err(FsError::Link)
    );
    // a name that was never checked does not get out
    let docs = loc(&roots, "documents", &[]);
    for bad in [
        "../outside/x.docx",
        "a/b.docx",
        "..",
        ".x",
        "two\nlines",
        " padded.docx",
    ] {
        assert_eq!(
            output::answer(&roots, &saved(&docs, bad)),
            Err(FsError::Outside),
            "{bad:?}"
        );
    }
    let forged = Loc {
        root: 0,
        parts: strings(&["..", "outside"]),
    };
    assert_eq!(
        output::answer(&roots, &saved(&forged, "x.docx")),
        Err(FsError::Outside)
    );
    assert_eq!(
        output::answer(&roots, &opened(vec![forged], Kind::Folder)),
        Err(FsError::Outside)
    );
}
