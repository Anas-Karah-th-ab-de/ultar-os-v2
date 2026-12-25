use super::*;
use crate::model::apps::system_apps;

fn ids(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .map(|i| match i {
            Item::App(a) => a.id.trim_start_matches("org.ultar.").to_owned(),
            Item::Folder(f) => format!("folder{}", f.id),
        })
        .collect()
}

fn unlocked() -> Mobile {
    let mut m = Mobile::default();
    m.unlocked();
    m
}

#[test]
fn without_an_arrangement_the_grid_is_the_launchers_order_without_the_dock() {
    let m = unlocked();
    let items = m.grid_items();
    assert_eq!(ids(&items)[..3], ["settings", "camera", "editor"]);
    assert!(items.iter().all(|i| matches!(i, Item::App(_))));
}

#[test]
fn an_app_moves_earlier_and_later_and_the_ends_hold() {
    let mut m = unlocked();
    assert!(m.app_menu("org.ultar.camera", menu::EARLIER));
    assert_eq!(ids(&m.grid_items())[..2], ["camera", "settings"]);
    assert!(
        !m.app_menu("org.ultar.camera", menu::EARLIER),
        "first already"
    );
    assert!(m.app_menu("org.ultar.camera", menu::LATER));
    assert_eq!(ids(&m.grid_items())[..2], ["settings", "camera"]);
    let last = ids(&m.grid_items()).last().cloned().unwrap();
    let last = format!("org.ultar.{last}");
    assert!(!m.app_menu(&last, menu::LATER) || last.starts_with("org.ultar.km"));
    assert!(m.launcher.dirty);
}

#[test]
fn folders_take_apps_in_and_out_and_an_empty_one_goes() {
    let mut m = unlocked();
    assert!(m.app_menu("org.ultar.camera", menu::NEW_FOLDER));
    let id = m.launcher.layout.folders[0].id;
    // the folder stands where the app stood
    assert_eq!(
        ids(&m.grid_items())[..2],
        ["settings", format!("folder{id}").as_str()]
    );
    assert!(m.app_menu("org.ultar.images", menu::INTO));
    assert_eq!(m.folder_apps(id).len(), 2);
    assert!(!ids(&m.grid_items()).contains(&"images".to_owned()));
    m.open_folder(id);
    assert_eq!(m.screen, Screen::Folder);
    assert!(m.app_menu("org.ultar.camera", menu::OUT));
    assert_eq!(m.screen, Screen::Folder, "one app is still in it");
    assert!(m.app_menu("org.ultar.images", menu::OUT));
    assert!(m.launcher.layout.folders.is_empty());
    assert_eq!(m.screen, Screen::Home, "the empty folder closed");
    let grid = ids(&m.grid_items());
    assert!(grid.contains(&"camera".to_owned()) && grid.contains(&"images".to_owned()));
}

#[test]
fn the_favourites_row_holds_four_and_gives_back() {
    let mut m = unlocked();
    assert_eq!(m.launcher.dock.len(), MAX_DOCK);
    assert!(!m.app_menu("org.ultar.camera", menu::TO_DOCK), "full");
    assert!(m.app_menu("org.ultar.browser", menu::FROM_DOCK));
    assert!(ids(&m.grid_items()).contains(&"browser".to_owned()));
    assert!(m.app_menu("org.ultar.camera", menu::TO_DOCK));
    assert!(m.launcher.dock.iter().any(|d| d == "org.ultar.camera"));
    assert!(!ids(&m.grid_items()).contains(&"camera".to_owned()));
}

#[test]
fn the_arrangement_is_kept_and_a_damaged_file_gives_the_standard() {
    let mut m = unlocked();
    m.app_menu("org.ultar.camera", menu::NEW_FOLDER);
    m.launcher.layout.rename(1, "Fotos\u{7} & Co");
    m.app_menu("org.ultar.editor", menu::EARLIER);
    let text = write(&m.launcher.layout, &m.launcher.dock);
    let (layout, dock) = read(&text).unwrap();
    assert_eq!(layout, m.launcher.layout);
    assert_eq!(
        layout.folders[0].name, "Fotos & Co",
        "no control characters"
    );
    assert_eq!(dock, m.launcher.dock);
    assert_eq!(read("something else"), None);
    assert_eq!(read("ULTAR-HOME 1\nplace x\n"), None);
    let (l, d) = read("ULTAR-HOME 1\napp ../../etc\ndock a b\napp ok.app\n").unwrap();
    assert_eq!(l.order, vec![Entry::App("ok.app".into())]);
    assert!(d.is_empty());
    // on disk, per person
    let dir = std::env::temp_dir().join(format!("ultar-mobile-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(file(Some(&dir), Some("../x")), None);
    let f = file(Some(&dir), Some("anas")).unwrap();
    assert!(save(&f, &m.launcher.layout, &m.launcher.dock));
    let mut fresh = unlocked();
    fresh.restore_home(Some(&f));
    assert_eq!(fresh.launcher.layout, m.launcher.layout);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn all_apps_lists_every_app_by_name() {
    let mut m = unlocked();
    m.app_menu("org.ultar.camera", menu::NEW_FOLDER);
    let all = m.all_apps(|a| a.id.clone());
    assert_eq!(all.len(), system_apps().len(), "dock and folders too");
    assert!(all
        .windows(2)
        .all(|w| w[0].id.to_lowercase() <= w[1].id.to_lowercase()));
}

/// A phone from before it told people apart: what lies in no person's folder becomes the first
/// administrator's, but never takes the place of something they have.
#[test]
fn what_was_kept_before_people_were_told_apart_is_taken_over_once() {
    let dir = std::env::temp_dir().join(format!("ultar-mobile-adopt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let before = dir.join("default");
    let put = |at: PathBuf, text: &str| {
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    };
    let has = |at: &str| std::fs::read_to_string(dir.join(at)).ok();
    put(before.join("home"), "old");
    put(before.join("figure"), "old");
    put(dir.join("anas/home"), "his");
    for nobody in ["default", "../x", ""] {
        assert!(!adopt(Some(&dir), nobody), "{nobody:?}");
    }
    assert_eq!(has("default/home").as_deref(), Some("old"));
    assert!(adopt(Some(&dir), "anas"));
    assert_eq!(has("anas/home").as_deref(), Some("his"), "his own stays");
    assert_eq!(has("anas/figure").as_deref(), Some("old"));
    assert!(!before.exists() && !adopt(Some(&dir), "anas"));
    // somebody without anything yet gets all of it
    put(before.join("home"), "old");
    assert!(adopt(Some(&dir), "leila"));
    assert_eq!(has("leila/home").as_deref(), Some("old"));
    std::fs::remove_dir_all(&dir).unwrap();
}
