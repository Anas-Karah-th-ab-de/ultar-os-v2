use super::*;
use ultar_surface::proto::{OutputId, WindowState};

#[test]
fn closed_apps_are_those_whose_last_window_went_away() {
    let mut closed = Vec::new();
    let two = [win(1, "a", true), win(2, "a", false), win(3, "b", false)];
    // one of a's two windows goes: a still shows one
    closed_apps(&mut closed, &two, &[win(1, "a", true), win(3, "b", false)]);
    assert!(closed.is_empty());
    // b's only window goes
    closed_apps(
        &mut closed,
        &[win(1, "a", true), win(3, "b", false)],
        &[win(1, "a", true)],
    );
    assert_eq!(closed, ["b"]);
    // a new window of b: not closed any more
    closed_apps(
        &mut closed,
        &[win(1, "a", true)],
        &[win(1, "a", true), win(4, "b", true)],
    );
    assert!(closed.is_empty());
}

fn win(id: u32, app: &str, focused: bool) -> ShellWindow {
    ShellWindow {
        id,
        app_id: app.into(),
        title: format!("t{id}"),
        state: WindowState::Normal,
        focused,
        unresponsive: false,
        output: OutputId(0),
        workspace: 0,
        waiting: false,
        on_top: false,
        closing: false,
    }
}

#[test]
fn the_systems_own_apps_are_named_in_the_language() {
    let tr = crate::i18n::translator(ultar_i18n::Lang::Ar).unwrap();
    for id in ["org.ultar.media", "org.ultar.images", "org.ultar.disks"] {
        let name = installed(id).display_name(&tr);
        assert!(
            !name.chars().any(|c| c.is_ascii_alphabetic()),
            "{id}: {name}"
        );
    }
}

#[test]
fn the_launchers_list_keeps_the_assistant_of_the_shell() {
    let ids: Vec<String> = ["org.ultar.files", "org.ultar.phone", "acme.notes"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let catalog = from_launcher(&ids);
    let listed: Vec<&str> = catalog.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(
        listed,
        [
            "org.ultar.files",
            "org.ultar.phone",
            "acme.notes",
            ASSISTANT
        ]
    );
    assert!(catalog[3].base && catalog[3].category == Some(Category::Tools));
    // listed by the launcher one day: still once
    let mut with = ids.clone();
    with.push(ASSISTANT.to_owned());
    let once = from_launcher(&with);
    assert_eq!(once.iter().filter(|a| a.id == ASSISTANT).count(), 1);
    // bounded, the assistant included
    let many: Vec<String> = (0..400).map(|i| format!("x.app{i}")).collect();
    assert_eq!(from_launcher(&many).len(), MAX_APPS);
    assert_eq!(all_base_apps().len(), 19);
}

#[test]
fn named_never_shows_the_id() {
    let tr = crate::i18n::translator(ultar_i18n::Lang::Ar).unwrap();
    let name = |id: &str| named(&[], id).1.resolve(&tr).into_owned();
    assert_eq!(name("org.ultar.phone"), tr.t("desk.app.phone"));
    assert_eq!(name("org.ultar.update"), tr.t("desk.note.app.update"));
    // Gerätelauf 25.12.2026 (11.4): a notification of Ultar Office came from "App"
    assert_eq!(name("office-suite"), tr.t("desk.app.office"));
    let unknown = name("com.example.thing");
    assert!(!unknown.contains("com.example"), "{unknown}");
    assert_eq!(unknown, tr.t(UNKNOWN_APP_KEY));
}

/// VM, 25.12.2026: what the mesh, the account and the language models say came from "App". A
/// service that gets a name of its own for its notifications needs one here.
#[test]
fn every_service_of_the_system_has_a_name() {
    let system = concat!(env!("CARGO_MANIFEST_DIR"), "/../../system");
    let mut files = vec![std::path::PathBuf::from(system)];
    let mut senders = Vec::new();
    while let Some(at) = files.pop() {
        if at.is_dir() {
            let skip = |p: &std::path::Path| p.ends_with("tests") || p.ends_with("target");
            let below = std::fs::read_dir(&at).unwrap().map(|e| e.unwrap().path());
            files.extend(below.filter(|p| !skip(p)));
        } else if at.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&at).unwrap();
            let ids = text.lines().filter_map(|l| {
                let rest = l.split_once("const APP_ID: &str = \"")?.1;
                Some(rest.split_once('"')?.0.to_owned())
            });
            senders.extend(ids);
        }
    }
    assert!(senders.len() >= 7, "{senders:?}");
    let unnamed = |id: &String| named(&[], id).1 == Label::key(UNKNOWN_APP_KEY);
    senders.retain(unnamed);
    assert!(senders.is_empty(), "these say \"App\": {senders:?}");
}

#[test]
fn pinned_first_then_running_grouped_by_app() {
    let catalog = base_apps();
    let pinned = vec!["org.ultar.files".to_owned(), "org.ultar.missing".to_owned()];
    let windows = [
        win(3, "org.ultar.terminal", false),
        win(1, "org.ultar.files", false),
        win(2, "org.ultar.files", true),
        win(4, "com.example.x", false),
    ];
    let tiles = bar_apps(&pinned, &catalog, &windows);
    let ids: Vec<&str> = tiles.iter().map(|t| t.app.id.as_str()).collect();
    assert_eq!(
        ids,
        ["org.ultar.files", "org.ultar.terminal", "com.example.x"]
    );
    assert_eq!(tiles[0].windows.len(), 2);
    assert!(tiles[0].pinned && tiles[0].active());
    assert!(!tiles[1].pinned && !tiles[1].active());
    assert_eq!(tiles[2].app.name, AppName::Data("t4".into()));
    let many: Vec<ShellWindow> = (0..40).map(|i| win(i, &format!("a{i}"), false)).collect();
    assert_eq!(bar_apps(&[], &catalog, &many).len(), MAX_BAR_TILES);
}

#[test]
fn a_running_app_shows_its_own_symbol_before_the_launcher_listed_it() {
    // G1, 24.12.2026: the launcher's list came too early; every app that ran without being
    // pinned had the grid as its symbol and its window's title as its name
    let run = [
        "camera",
        "images",
        "pdf",
        "disks",
        "tasks",
        "manual",
        "office-suite",
    ];
    let windows: Vec<ShellWindow> = (1..)
        .zip(run)
        .map(|(i, id)| win(i, &format!("org.ultar.{id}"), false))
        .chain([win(20, "foreign.exe-paint", false), win(21, "x.y", false)])
        .collect();
    let tiles = bar_apps(&[], &base_apps(), &windows);
    let mut icons: Vec<IconId> = tiles.iter().map(|t| t.app.icon).collect();
    assert_eq!(
        icons.pop(),
        Some(IconId::Apps),
        "nothing is known about this one"
    );
    assert_eq!(icons.last(), Some(&IconId::Windows));
    assert!(!icons.contains(&IconId::Apps), "{icons:?}");
    let names: std::collections::HashSet<&str> = icons.iter().map(|i| i.name()).collect();
    assert_eq!(names.len(), icons.len(), "all differ: {icons:?}");
    assert!(tiles[0].app.base && tiles[0].app.name == AppName::Key("desk.app.camera".into()));
}

#[test]
fn apps_sort_in_the_order_of_the_language() {
    let tr = crate::i18n::translator(ultar_i18n::Lang::En).unwrap();
    let names: Vec<String> = sorted(&base_apps(), &tr)
        .iter()
        .map(|a| a.display_name(&tr))
        .collect();
    let mut expected = names.clone();
    expected.sort();
    assert_eq!(names, expected);
    let ar = crate::i18n::translator(ultar_i18n::Lang::Ar).unwrap();
    let first = sorted(&base_apps(), &ar)[0].display_name(&ar);
    assert!(first.starts_with('ا'), "{first}");
    assert_eq!(default_pinned().len(), 6);
}
