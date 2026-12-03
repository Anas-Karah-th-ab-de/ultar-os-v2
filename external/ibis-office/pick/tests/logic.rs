//! The dialog's rules without a screen: what is a root, what a folder shows, that no link
//! is entered, which names may be saved under, (The command line: `args.rs`; the
//! answer: `answer.rs`; the behaviour: `flow.rs`; the texts: `texts.rs`.)
mod common;

use common::*;
use std::path::{Path, PathBuf};
use ultar_office_pick::action::Msg;
use ultar_office_pick::args::Open;
use ultar_office_pick::name::{self, NameError, MAX_NAME};
use ultar_office_pick::place::{Filter, FsError, Kind, Listing, Loc, Probe, Roots, MAX_ENTRIES};
use ultar_office_pick::state::State;
use ultar_office_pick::update::update;

fn names(l: &Listing) -> Vec<&str> {
    l.entries.iter().map(|e| e.name.as_str()).collect()
}

fn all() -> Filter {
    Filter::default()
}

fn only(endings: &[&str]) -> Filter {
    Filter {
        folders_only: false,
        endings: strings(endings),
    }
}

#[test]
fn roots_are_the_real_subfolders_of_the_areas_and_nothing_else() {
    let t = Tmp::new();
    t.dir("zz-other");
    t.dir(".hidden");
    t.dir("trash");
    t.write("a-file.docx");
    t.link("linked", &t.0.join("outside"));
    let roots = t.roots();
    let got: Vec<&str> = roots.all().iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        got,
        ["documents", "downloads", "media-pictures", "zz-other"]
    );
    for r in roots.all() {
        assert!(r.path.starts_with(t.areas()), "{:?}", r.path);
    }
    // not absolute, not there, a file: no roots
    assert!(Roots::open(Path::new("areas")).all().is_empty());
    assert!(Roots::open(&t.0.join("nowhere")).all().is_empty());
    assert!(Roots::open(&t.path("a-file.docx")).all().is_empty());
    assert!(Roots::open(&t.0.join("areas/../areas")).all().is_empty());
}

#[test]
fn a_start_outside_the_roots_becomes_the_first_root() {
    let t = Tmp::new();
    t.dir("documents/عقود/2026");
    t.link("documents/away", &t.0.join("outside"));
    let roots = t.roots();
    let first = Some(Loc::root(0));
    assert_eq!(roots.start(None), first);
    for outside in [
        t.0.join("outside"),
        PathBuf::from("/etc"),
        PathBuf::from("/"),
        PathBuf::from("documents"),
        t.areas(),
        t.path("documents/../../outside"),
        t.path("documents/./عقود"),
        t.path("nothing-here/x"),
    ] {
        assert_eq!(roots.start(Some(&outside)), first, "{outside:?}");
    }
    assert_eq!(
        roots.start(Some(&t.path("downloads"))),
        Some(loc(&roots, "downloads", &[]))
    );
    assert_eq!(
        roots.start(Some(&t.path("documents/عقود/2026/"))),
        Some(loc(&roots, "documents", &["عقود", "2026"]))
    );
    // a folder that is not there: the nearest one above it that is
    assert_eq!(
        roots.start(Some(&t.path("documents/عقود/gone/deeper"))),
        Some(loc(&roots, "documents", &["عقود"]))
    );
    // through a link: not entered, the folder the link is in
    assert_eq!(
        roots.start(Some(&t.path("documents/away"))),
        Some(loc(&roots, "documents", &[]))
    );
    assert_eq!(Tmp::bare().roots().start(Some(&t.path("documents"))), None);
}

#[test]
fn places_are_plain_names_below_a_root() {
    let t = Tmp::new();
    let roots = t.roots();
    let docs = loc(&roots, "documents", &[]);
    for bad in ["", ".", "..", "a/b", "a\0b", "a\nb", "/etc"] {
        assert_eq!(docs.child(bad), None, "{bad:?}");
    }
    assert_eq!(docs.parent(), None);
    assert_eq!(docs.child("x").unwrap().parent(), Some(docs.clone()));
    assert_eq!(
        roots.locate(&t.path("documents/x/y")),
        Some(loc(&roots, "documents", &["x", "y"]))
    );
    assert_eq!(roots.locate(&t.path("documents/x/../y")), None);
    assert_eq!(roots.locate(&t.path("documents/../downloads")), None);
    assert_eq!(roots.locate(&t.0.join("outside/secret.docx")), None);
    assert_eq!(roots.locate(Path::new("documents/x")), None);
    // a place made by hand with a forbidden name or a missing root has no path
    let forged = Loc {
        root: docs.root,
        parts: strings(&["..", "..", "outside"]),
    };
    assert_eq!(roots.path(&forged), None);
    assert_eq!(roots.folder(&forged), Err(FsError::Outside));
    assert_eq!(roots.list(&forged, &all()), Err(FsError::Outside));
    assert_eq!(roots.existing(&forged, Kind::Folder), Err(FsError::Outside));
    assert_eq!(roots.path(&Loc::root(99)), None);
    assert_eq!(roots.folder(&Loc::root(99)), Err(FsError::Outside));
}

#[test]
fn a_folder_shows_folders_first_then_matching_files_by_name() {
    let t = Tmp::new();
    for f in [
        "b.docx",
        "A.DOCX",
        "c.xlsx",
        "notes.txt",
        "docx",
        ".hidden.docx",
        "تقرير.docx",
    ] {
        t.write(&format!("documents/{f}"));
    }
    t.dir("documents/zeta");
    t.dir("documents/Alpha");
    t.dir("documents/.git");
    let roots = t.roots();
    let docs = loc(&roots, "documents", &[]);
    let l = roots.list(&docs, &all()).unwrap();
    assert_eq!(&names(&l)[..2], ["Alpha", "zeta"]);
    assert_eq!(l.entries.len(), 8);
    assert!(!names(&l).iter().any(|n| n.starts_with('.')));
    assert_eq!((l.truncated, l.filtered), (false, 0));
    let l = roots.list(&docs, &only(&["docx"])).unwrap();
    // the system's order of names: Arabic first, letters without case
    assert_eq!(
        names(&l),
        ["Alpha", "zeta", "تقرير.docx", "A.DOCX", "b.docx"]
    );
    assert_eq!(l.filtered, 3, "c.xlsx, notes.txt and the file called docx");
    let l = roots.list(&docs, &only(&["xlsx", "txt"])).unwrap();
    assert_eq!(names(&l), ["Alpha", "zeta", "c.xlsx", "notes.txt"]);
    let folders = Filter {
        folders_only: true,
        endings: Vec::new(),
    };
    let l = roots.list(&docs, &folders).unwrap();
    assert_eq!(names(&l), ["Alpha", "zeta"]);
    assert_eq!(l.filtered, 0);
    // an empty folder, one that is not there, a file instead of a folder
    let empty = roots.list(&docs.child("zeta").unwrap(), &all()).unwrap();
    assert!(empty.entries.is_empty());
    assert_eq!(
        roots.list(&docs.child("gone").unwrap(), &all()),
        Err(FsError::Gone)
    );
    assert_eq!(
        roots.list(&docs.child("b.docx").unwrap(), &all()),
        Err(FsError::Gone)
    );
}

#[test]
fn links_are_neither_shown_nor_entered() {
    let t = Tmp::new();
    t.write("documents/real.docx");
    t.dir("documents/sub");
    t.write("documents/sub/inner.docx");
    t.link("documents/to-outside", &t.0.join("outside"));
    t.link("documents/to-file.docx", &t.0.join("outside/secret.docx"));
    t.link("documents/to-sub", &t.path("documents/sub"));
    t.link("documents/dangling.docx", Path::new("/nowhere/at/all"));
    let roots = t.roots();
    let docs = loc(&roots, "documents", &[]);
    let l = roots.list(&docs, &all()).unwrap();
    assert_eq!(names(&l), ["sub", "real.docx"]);
    for link in ["to-outside", "to-sub"] {
        let through = docs.child(link).unwrap();
        assert_eq!(roots.folder(&through), Err(FsError::Link), "{link}");
        assert_eq!(roots.list(&through, &all()), Err(FsError::Link), "{link}");
        assert_eq!(
            roots.existing(&through, Kind::Folder),
            Err(FsError::Link),
            "{link}"
        );
        // nor anything behind it
        let behind = through.child("secret.docx").unwrap();
        assert_eq!(
            roots.existing(&behind, Kind::File),
            Err(FsError::Link),
            "{link}"
        );
        assert_eq!(
            roots.target(&through, "new.docx"),
            Err(FsError::Link),
            "{link}"
        );
    }
    let file = docs.child("to-file.docx").unwrap();
    assert_eq!(roots.existing(&file, Kind::File), Err(FsError::Link));
    assert_eq!(roots.probe(&docs, "to-file.docx"), Ok(Probe::Other));
    assert_eq!(roots.probe(&docs, "dangling.docx"), Ok(Probe::Other));
    assert_eq!(roots.target(&docs, "to-file.docx"), Err(FsError::Link));
    // the logic cannot open what is not listed
    let mut s = State::new(
        open_request(Open::default()),
        strings(&["documents"]),
        Some(docs),
    );
    update(&mut s, Msg::Listed(Ok(l)));
    assert_eq!(update(&mut s, Msg::Open("to-outside".into())), []);
    assert_eq!(update(&mut s, Msg::Select(strings(&["to-file.docx"]))), []);
    assert!(s.selected.is_empty());
    assert_eq!(update(&mut s, Msg::Primary), []);
    assert_eq!(s.outcome, None);
}

#[test]
fn a_root_swapped_for_a_link_is_not_entered() {
    let t = Tmp::new();
    let roots = t.roots();
    let docs = loc(&roots, "documents", &[]);
    std::fs::remove_dir(t.path("documents")).unwrap();
    t.link("documents", &t.0.join("outside"));
    assert_eq!(roots.list(&docs, &all()), Err(FsError::Link));
    assert_eq!(roots.existing(&docs, Kind::Folder), Err(FsError::Link));
    assert_eq!(roots.target(&docs, "a.docx"), Err(FsError::Link));
    // and a fresh look does not offer it
    assert!(t.roots().all().iter().all(|r| r.name != "documents"));
}

#[test]
fn names_that_could_forge_an_answer_are_not_listed() {
    let t = Tmp::new();
    t.write("documents/good.docx");
    t.write("documents/two\nlines.docx");
    t.write("documents/tab\there.docx");
    let roots = t.roots();
    let l = roots.list(&loc(&roots, "documents", &[]), &all()).unwrap();
    assert_eq!(names(&l), ["good.docx"]);
}

#[test]
fn at_most_five_thousand_entries_are_read() {
    let t = Tmp::new();
    assert_eq!(MAX_ENTRIES, 5000);
    for i in 0..MAX_ENTRIES + 3 {
        std::fs::write(t.path(&format!("downloads/f{i:05}.docx")), b"").unwrap();
    }
    let roots = t.roots();
    let down = loc(&roots, "downloads", &[]);
    let l = roots.list(&down, &all()).unwrap();
    assert!(l.truncated);
    assert_eq!(l.entries.len(), MAX_ENTRIES);
    std::fs::remove_file(t.path("downloads/f00000.docx")).unwrap();
    std::fs::remove_file(t.path("downloads/f00001.docx")).unwrap();
    std::fs::remove_file(t.path("downloads/f00002.docx")).unwrap();
    let l = roots.list(&down, &all()).unwrap();
    assert!(!l.truncated, "exactly the limit is no hint");
    assert_eq!(l.entries.len(), MAX_ENTRIES);
}

#[test]
fn file_names_to_save_under_are_checked() {
    assert_eq!(name::check_name("تقرير.docx"), Ok("تقرير.docx"));
    assert_eq!(name::check_name("  a b.docx  "), Ok("a b.docx"));
    assert_eq!(name::check_name(""), Err(NameError::Empty));
    assert_eq!(name::check_name("   "), Err(NameError::Empty));
    for bad in [
        "a/b",
        "/etc/passwd",
        "../x",
        "a\0b",
        "a\nb",
        "a\tb",
        "a\u{7f}b",
        "a\u{85}b",
    ] {
        assert_eq!(name::check_name(bad), Err(NameError::Character), "{bad:?}");
    }
    for bad in [".", "..", ".hidden", "..."] {
        assert_eq!(name::check_name(bad), Err(NameError::Reserved), "{bad:?}");
    }
    assert_eq!(MAX_NAME, 200);
    let long = "a".repeat(MAX_NAME);
    assert_eq!(name::check_name(&long), Ok(long.as_str()));
    assert_eq!(
        name::check_name(&"a".repeat(MAX_NAME + 1)),
        Err(NameError::TooLong)
    );
    // bytes count, not letters: 101 Arabic letters are 202 bytes
    assert_eq!(name::check_name(&"ت".repeat(101)), Err(NameError::TooLong));
    assert_eq!(name::check_name(&"ت".repeat(100)).map(str::len), Ok(200));
}

#[test]
fn the_ending_of_the_format_is_added_when_the_name_has_none_of_them() {
    let docx = strings(&["docx", "docm"]);
    assert_eq!(name::with_ending("تقرير", &docx), "تقرير.docx");
    assert_eq!(name::with_ending("a.docx", &docx), "a.docx");
    assert_eq!(name::with_ending("a.DOCX", &docx), "a.DOCX");
    assert_eq!(name::with_ending("a.docm", &docx), "a.docm");
    assert_eq!(name::with_ending("a.pdf", &docx), "a.pdf.docx");
    assert_eq!(name::with_ending("docx", &docx), "docx.docx");
    assert_eq!(name::with_ending("adocx", &docx), "adocx.docx");
    assert_eq!(name::with_ending("a.", &docx), "a..docx");
    assert_eq!(name::with_ending("a", &[]), "a");
    assert!(name::has_ending("x.tar.gz", "tar.gz"));
    assert!(!name::has_ending(".docx", "docx"));
}
