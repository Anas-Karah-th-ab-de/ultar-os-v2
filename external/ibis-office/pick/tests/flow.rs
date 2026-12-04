//! The behaviour of the dialog: events in, state and answer out, over a real temporary
//! folder but without a screen.
mod common;

use common::*;
use ultar_office_pick::action::Msg;
use ultar_office_pick::args::Open;
use ultar_office_pick::name::NameError;
use ultar_office_pick::output::{self, EXIT_CHOSEN};
use ultar_office_pick::place::{FsError, Kind};
use ultar_office_pick::state::{Outcome, State};
use ultar_office_pick::update::{self, update};

#[test]
fn opening_walks_folders_and_takes_one_file() {
    let t = Tmp::new();
    board(&t);
    let request = open_request(Open {
        endings: strings(&["docx"]),
        ..Open::default()
    });
    let (mut s, roots) = state(&t, request, &[]);
    assert_eq!(s.shown.entries.len(), 2);
    assert_eq!(s.shown.filtered, 2);
    assert!(!update::primary_enabled(&s), "nothing selected");
    send(&mut s, &roots, Msg::Primary);
    assert_eq!(s.outcome, None);
    // one folder selected: the main button opens it
    send(&mut s, &roots, Msg::Select(strings(&["عقود"])));
    assert!(update::primary_enabled(&s));
    send(&mut s, &roots, Msg::Primary);
    assert_eq!(s.folder, Some(loc(&roots, "documents", &["عقود"])));
    assert!(s.selected.is_empty());
    // up, by the breadcrumbs, never above the root
    send(&mut s, &roots, Msg::Up);
    assert_eq!(s.folder, Some(loc(&roots, "documents", &[])));
    send(&mut s, &roots, Msg::Up);
    assert_eq!(s.folder, Some(loc(&roots, "documents", &[])));
    send(&mut s, &roots, Msg::Open("عقود".into()));
    send(&mut s, &roots, Msg::Crumb(5));
    assert_eq!(s.folder, Some(loc(&roots, "documents", &["عقود"])));
    send(&mut s, &roots, Msg::Crumb(0));
    assert_eq!(s.folder, Some(loc(&roots, "documents", &[])));
    // another place, and one that is not there
    send(&mut s, &roots, Msg::Place(1));
    assert_eq!(s.folder, Some(loc(&roots, "downloads", &[])));
    send(&mut s, &roots, Msg::Place(9));
    assert_eq!(s.folder, Some(loc(&roots, "downloads", &[])));
    send(&mut s, &roots, Msg::Place(0));
    // a single choice keeps one name
    send(
        &mut s,
        &roots,
        Msg::Select(strings(&["تقرير.docx", "عقود"])),
    );
    assert_eq!(s.selected, ["تقرير.docx"]);
    send(&mut s, &roots, Msg::Open("تقرير.docx".into()));
    let file = loc(&roots, "documents", &["تقرير.docx"]);
    assert_eq!(
        s.outcome,
        Some(Outcome::Opened {
            kind: Kind::File,
            locs: vec![file]
        })
    );
    // done is done
    send(&mut s, &roots, Msg::Cancel);
    assert!(matches!(s.outcome, Some(Outcome::Opened { .. })));
}

#[test]
fn several_files_or_folders_can_be_chosen_when_asked_for() {
    let t = Tmp::new();
    board(&t);
    let many = open_request(Open {
        multiple: true,
        ..Open::default()
    });
    let (mut s, roots) = state(&t, many, &[]);
    send(
        &mut s,
        &roots,
        Msg::Select(strings(&["تقرير.docx", "عقود"])),
    );
    assert!(!update::primary_enabled(&s), "files and a folder together");
    send(
        &mut s,
        &roots,
        Msg::Select(strings(&["notes.txt", "تقرير.docx", "gone"])),
    );
    send(&mut s, &roots, Msg::Primary);
    let answer = output::answer(&roots, s.outcome.as_ref().unwrap()).unwrap();
    assert_eq!(answer.code, EXIT_CHOSEN);
    let docs = t.path("documents");
    assert_eq!(
        answer.stdout,
        format!("{0}/تقرير.docx\n{0}/notes.txt\n", docs.display()),
        "in the order shown"
    );
    // folders: the selected one, or the folder shown
    let folders = open_request(Open {
        folders: true,
        ..Open::default()
    });
    let (mut s, roots) = state(&t, folders.clone(), &[]);
    assert_eq!(s.shown.entries.len(), 1, "only folders are shown");
    assert_eq!(update::title_key(&s), "office-pick.title.folder");
    send(&mut s, &roots, Msg::Select(strings(&["عقود"])));
    send(&mut s, &roots, Msg::Primary);
    let answer = output::answer(&roots, s.outcome.as_ref().unwrap()).unwrap();
    assert_eq!(answer.stdout, format!("{}/عقود\n", docs.display()));
    let (mut s, roots) = state(&t, folders, &[]);
    send(&mut s, &roots, Msg::Primary);
    let answer = output::answer(&roots, s.outcome.as_ref().unwrap()).unwrap();
    assert_eq!(answer.stdout, format!("{}\n", docs.display()));
}

#[test]
fn saving_completes_the_name_and_asks_before_replacing() {
    let t = Tmp::new();
    board(&t);
    let request = save_request("تقرير", &[("Word", &["docx", "docm"]), ("PDF", &["pdf"])]);
    let (mut s, roots) = state(&t, request, &[]);
    assert_eq!(s.naming.name, "تقرير");
    assert_eq!(s.shown.entries.len(), 2, "the folder and the docx");
    // the file is there: asked first, nothing handed out
    send(&mut s, &roots, Msg::Primary);
    assert_eq!(s.naming.replace.as_deref(), Some("تقرير.docx"));
    assert_eq!(s.outcome, None);
    send(&mut s, &roots, Msg::Replace(false));
    assert_eq!((s.naming.replace.clone(), s.outcome.clone()), (None, None));
    send(&mut s, &roots, Msg::Primary);
    send(&mut s, &roots, Msg::Escape);
    assert_eq!(
        (s.naming.replace.clone(), s.outcome.clone()),
        (None, None),
        "Escape closes the question only"
    );
    send(&mut s, &roots, Msg::Primary);
    send(&mut s, &roots, Msg::Replace(true));
    let answer = output::answer(&roots, s.outcome.as_ref().unwrap()).unwrap();
    assert_eq!(answer.code, EXIT_CHOSEN);
    assert_eq!(
        answer.stdout,
        format!("{}\n0\n", t.path("documents/تقرير.docx").display())
    );

    // another format: the ending follows, the folder shows the files of that format
    let request = save_request("a.docm", &[("Word", &["docx", "docm"]), ("PDF", &["pdf"])]);
    let (mut s, roots) = state(&t, request, &["عقود"]);
    send(&mut s, &roots, Msg::Format(1));
    assert_eq!(s.naming.name, "a.pdf");
    assert!(s.shown.entries.is_empty());
    assert_eq!(s.shown.filtered, 1);
    send(&mut s, &roots, Msg::Format(7));
    assert_eq!(s.naming.format, 1);
    send(&mut s, &roots, Msg::Name("  جديد ".into()));
    send(&mut s, &roots, Msg::Primary);
    let answer = output::answer(&roots, s.outcome.as_ref().unwrap()).unwrap();
    assert_eq!(
        answer.stdout,
        format!("{}\n1\n", t.path("documents/عقود/جديد.pdf").display())
    );
    assert!(
        !t.path("documents/عقود/جديد.pdf").exists(),
        "the dialog writes nothing"
    );

    // no format: the name as typed, `-` as the index
    let (mut s, roots) = state(&t, save_request("x.bin", &[]), &[]);
    send(&mut s, &roots, Msg::Primary);
    let answer = output::answer(&roots, s.outcome.as_ref().unwrap()).unwrap();
    assert_eq!(
        answer.stdout,
        format!("{}\n-\n", t.path("documents/x.bin").display())
    );
}

#[test]
fn saving_refuses_bad_names_folders_and_links() {
    let t = Tmp::new();
    board(&t);
    t.link("documents/link.docx", &t.0.join("outside/secret.docx"));
    let (mut s, roots) = state(&t, save_request("", &[("Word", &["docx"])]), &[]);
    assert!(!update::primary_enabled(&s));
    for (typed, why) in [
        ("../../outside/x", NameError::Character),
        ("a/b", NameError::Character),
        ("..", NameError::Reserved),
        (".profile", NameError::Reserved),
    ] {
        send(&mut s, &roots, Msg::Name(typed.into()));
        send(&mut s, &roots, Msg::Primary);
        assert_eq!(s.naming.error, Some(why), "{typed:?}");
        assert_eq!(s.outcome, None, "{typed:?}");
    }
    // the name of a folder with the format's ending is another, free name
    send(&mut s, &roots, Msg::Name("عقود".into()));
    send(&mut s, &roots, Msg::Primary);
    assert!(matches!(&s.outcome, Some(Outcome::Saved { name, .. }) if name == "عقود.docx"));
    // the name with its ending may not pass the limit either
    let (mut s, roots) = state(
        &t,
        save_request(&"a".repeat(198), &[("Word", &["docx"])]),
        &[],
    );
    send(&mut s, &roots, Msg::Primary);
    assert_eq!(s.naming.error, Some(NameError::TooLong));
    // a folder and a link of that very name
    let (mut s, roots) = state(&t, save_request("عقود", &[]), &[]);
    send(&mut s, &roots, Msg::Primary);
    assert_eq!(
        (s.naming.error, s.outcome.clone()),
        (Some(NameError::Folder), None)
    );
    send(&mut s, &roots, Msg::Name("link.docx".into()));
    assert_eq!(s.naming.error, None, "typing clears the message");
    send(&mut s, &roots, Msg::Primary);
    assert_eq!(
        (s.naming.error, s.outcome.clone()),
        (Some(NameError::Taken), None)
    );
    // choosing a file lends its name
    send(&mut s, &roots, Msg::Select(strings(&["notes.txt"])));
    assert_eq!(s.naming.name, "notes.txt");
    send(&mut s, &roots, Msg::Select(strings(&["عقود"])));
    assert_eq!(s.naming.name, "notes.txt", "a folder does not");
}

#[test]
fn the_states_of_a_folder_reach_the_state() {
    let t = Tmp::new();
    let (mut s, roots) = state(&t, open_request(Open::default()), &[]);
    assert!(s.shown.entries.is_empty() && s.shown.error.is_none());
    // the folder goes away while it is shown
    send(&mut s, &roots, Msg::Place(1));
    std::fs::remove_dir(t.path("downloads")).unwrap();
    send(&mut s, &roots, Msg::Retry);
    assert_eq!(s.shown.error, Some(FsError::Gone));
    assert!(!update::primary_enabled(&s));
    std::fs::create_dir(t.path("downloads")).unwrap();
    send(&mut s, &roots, Msg::Retry);
    assert_eq!(s.shown.error, None);
    // no area at all
    let mut none = State::new(open_request(Open::default()), Vec::new(), None);
    assert!(!update::primary_enabled(&none));
    for msg in [
        Msg::Primary,
        Msg::Up,
        Msg::Retry,
        Msg::Place(0),
        Msg::Open("x".into()),
    ] {
        assert_eq!(update(&mut none, msg), []);
    }
    assert_eq!(none.outcome, None);
    assert_eq!(update(&mut none, Msg::Escape), []);
    assert_eq!(none.outcome, Some(Outcome::Cancelled));
}
