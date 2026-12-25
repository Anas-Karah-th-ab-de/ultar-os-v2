//! Settings › Mesh, the folder for received files, driven by clicks (docs/archiv/ui/mesh.md §2.1,
//! action `mesh.inbox`): Change opens Files as the picker for a folder, the answer with the
//! row's ticket goes to the mesh (`mesh.set_inbox`), which takes only a folder of the
//! person's areas; the row then reads the folder by its names. A mesh that keeps received
//! files in a folder of its own offers no choice, and the row is not there.

mod common;

use common::*;
use ultar_bus::messages::filepick::{Choice, Picked, Purpose};
use ultar_bus::messages::mesh::MeshState;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;

fn open(lang: Lang, inbox: Option<&str>) -> (Shared, App) {
    let world = board_world(1, true);
    {
        let mut w = world.borrow_mut();
        w.system.mesh.state = Some(MeshState {
            enabled: true,
            id: "abcd2345efgh6789ijkl".into(),
            name: "ultar-pc".into(),
            peers: Vec::new(),
        });
        w.system.mesh.inbox = inbox.map(str::to_owned);
    }
    let size = content_size(1440.0, 900.0);
    let app = app(&world, lang, ThemeKind::Dark, size, "mesh");
    (world, app)
}

/// Every text on the page and in its toasts (the accessibility tree), resolved, without the
/// isolation marks.
fn texts(app: &mut App) -> Vec<String> {
    let tr = app.ui.translator().clone();
    let tree = app.ui.a11y_tree();
    tree.iter()
        .flat_map(|n| [n.name.clone(), n.value.clone()])
        .flatten()
        .map(|l| l.resolve(&tr).replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn answer(ticket: &str, uri: Option<&str>) -> Picked {
    Picked {
        ticket: ticket.into(),
        choice: uri.map(|u| Choice {
            uri: u.into(),
            path: String::new(),
            name: "x".into(),
        }),
        replace: false,
    }
}

/// Presses Change; the ticket Files was opened with for a folder.
fn change(app: &mut App, world: &Shared) -> String {
    let node = node(app, Act::MeshInbox);
    app.ui.scroll_into_view(node).unwrap();
    click(app, node);
    let asked = world.borrow().system.picker.asked.clone();
    let (purpose, ticket) = asked.last().cloned().expect("the picker was opened");
    assert_eq!(purpose, Purpose::Folder);
    assert!(ultar_bus::messages::filepick::is_ticket(&ticket));
    ticket
}

fn sets(world: &Shared) -> Vec<String> {
    log(world)
        .into_iter()
        .filter(|l| l.starts_with("mesh.set_inbox"))
        .collect()
}

#[test]
fn the_folder_for_received_files_is_chosen_in_files_and_the_mesh_takes_it() {
    let (world, mut app) = open(Lang::En, Some(""));
    let shown = texts(&mut app);
    assert!(shown.iter().any(|t| t == "Folder for received files"));
    assert!(shown.iter().any(|t| t == "Downloads"), "{shown:?}");
    let ticket = change(&mut app, &world);
    // another requester's answer changes nothing, the choice stays open
    world.borrow_mut().system.picker.answers = vec![answer(
        "ffffffffffffffffffffffffffffffff",
        Some("files://home/"),
    )];
    app.poll().unwrap();
    assert!(sets(&world).is_empty());
    // ours
    let chosen = "files://documents/Vom%20Telefon";
    world.borrow_mut().system.picker.answers = vec![answer(&ticket, Some(chosen))];
    app.poll().unwrap();
    assert_eq!(sets(&world), [format!("mesh.set_inbox {chosen}")]);
    assert_eq!(world.borrow().system.mesh.inbox.as_deref(), Some(chosen));
    let shown = texts(&mut app);
    assert!(
        shown.iter().any(|t| t == "Documents › Vom Telefon"),
        "the folder by its names: {shown:?}"
    );
    assert!(!shown.iter().any(|t| t.contains("files://")));
    // the same answer again is nobody's
    world.borrow_mut().system.picker.answers = vec![answer(&ticket, Some("files://home/"))];
    app.poll().unwrap();
    assert_eq!(sets(&world).len(), 1);
}

#[test]
fn a_folder_outside_the_persons_areas_is_refused_and_said() {
    let (world, mut app) = open(Lang::De, Some(""));
    let ticket = change(&mut app, &world);
    let toasts = app.toasts_shown();
    let drive = "files://removable/stick/Fotos";
    world.borrow_mut().system.picker.answers = vec![answer(&ticket, Some(drive))];
    app.poll().unwrap();
    assert_eq!(sets(&world), [format!("mesh.set_inbox {drive}")]);
    assert_eq!(world.borrow().system.mesh.inbox.as_deref(), Some(""));
    assert_eq!(app.toasts_shown(), toasts + 1, "the refusal is said");
    let shown = texts(&mut app);
    let said =
        "Empfangene Dateien können nicht in diesen Ordner. Wähle einen deiner eigenen Ordner.";
    assert!(shown.iter().any(|t| t == said), "{shown:?}");
    assert!(
        shown.iter().any(|t| t == "Downloads"),
        "unchanged: {shown:?}"
    );
}

#[test]
fn cancel_changes_nothing() {
    let (world, mut app) = open(Lang::Ar, Some("files://documents/"));
    assert!(texts(&mut app).iter().any(|t| t == "المستندات"));
    let ticket = change(&mut app, &world);
    world.borrow_mut().system.picker.answers = vec![answer(&ticket, None)];
    app.poll().unwrap();
    assert!(sets(&world).is_empty());
    assert!(app.state.status.mesh.inbox_pick.is_none());
    if let Ok(dir) = std::env::var("ULTAR_SETTINGS_SHOTS") {
        write_png(
            &std::path::Path::new(&dir).join("settings-mesh-inbox-ar.png"),
            &mut app.ui,
        );
    }
}

#[test]
fn without_files_or_without_the_choice_nothing_is_asked() {
    // Files cannot be started: said, nothing waits for an answer
    let (world, mut app) = open(Lang::En, Some(""));
    world.borrow_mut().system.picker.available = false;
    let toasts = app.toasts_shown();
    let change = node(&app, Act::MeshInbox);
    click(&mut app, change);
    assert!(app.state.status.mesh.inbox_pick.is_none());
    assert_eq!(app.toasts_shown(), toasts + 1);
    // a mesh that keeps received files in a folder of its own offers no choice: no row
    let (_, mut app) = open(Lang::En, None);
    assert!(app.view.node(Act::MeshInbox).is_none());
    assert!(!texts(&mut app)
        .iter()
        .any(|t| t == "Folder for received files"));
}
