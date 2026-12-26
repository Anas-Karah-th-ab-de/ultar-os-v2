//! Settings that name a file or a folder (formats `path` and `file`): the person chooses
//! the place in Files – there is no field to type a path into
//! (`docs/archiv/integration/file-picker.md`). The answer with the row's ticket is stored, a list
//! gets the folder added, "cancelled" and other requesters' answers change nothing.

mod common;

use common::*;
use ultar_bus::messages::filepick::{Choice, Picked, Purpose};
use ultar_bus::messages::settings::{
    ItemInfo, ItemKind, PanelInfo, RiskInfo, ScopeInfo, SettingValue,
};
use ultar_bus::messages::volumes::DriveKind;
use ultar_bus::Text;
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::service::system::Drive;
use ultar_settings::view::{control_of, place_text, Control};
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Widget;

const MODELS: &str = "/data/ultar/areas/documents/نماذج";

fn item(key: &str, kind: ItemKind, value: SettingValue) -> ItemInfo {
    ItemInfo {
        key: key.into(),
        label: Text::key(&format!("settings.{key}.label")),
        description: Text::key(&format!("settings.{key}.desc")),
        kind,
        value: value.clone(),
        default: value,
        risk: RiskInfo::Safe,
        scope: ScopeInfo::System,
        writable: true,
        pending: false,
        template: false,
    }
}

fn text(format: &str) -> ItemKind {
    ItemKind::Text {
        format: format.into(),
    }
}

/// The helper's page with the folder of the models (a row that takes effect).
fn world(place: &str) -> Shared {
    let world = board_world(1, true);
    {
        let mut w = world.borrow_mut();
        let mut panels = w.panels.clone().unwrap_or_default();
        panels.retain(|p| p.id != "assistant");
        panels.push(PanelInfo {
            id: "assistant".into(),
            title: Text::key("settings.panel.assistant"),
            items: vec![item(
                "assistant.model_place",
                text("path"),
                SettingValue::Text(place.into()),
            )],
        });
        w.panels = Some(panels);
    }
    world
}

fn open(world: &Shared, lang: Lang) -> App {
    app(
        world,
        lang,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        "assistant",
    )
}

fn answer(ticket: &str, path: Option<&str>) -> Picked {
    Picked {
        ticket: ticket.into(),
        choice: path.map(|p| Choice {
            uri: "files://documents/x".into(),
            path: p.into(),
            name: "x".into(),
        }),
        replace: false,
    }
}

fn sets(world: &Shared) -> Vec<String> {
    log(world)
        .into_iter()
        .filter(|l| l.starts_with("settings.set"))
        .collect()
}

#[test]
fn places_are_never_typed() {
    for (kind, value, place) in [
        (text("path"), SettingValue::Text("/a".into()), true),
        (text("file"), SettingValue::Text(String::new()), true),
        (text("host"), SettingValue::Text("ultar".into()), false),
        (
            ItemKind::List {
                format: "path".into(),
                max_len: 4,
            },
            SettingValue::List(vec!["/a".into()]),
            true,
        ),
        (
            ItemKind::List {
                format: "name".into(),
                max_len: 4,
            },
            SettingValue::List(Vec::new()),
            false,
        ),
    ] {
        let control = control_of(&item("k", kind.clone(), value));
        assert_eq!(
            matches!(control, Control::Place(_) | Control::Places(_)),
            place,
            "{kind:?}"
        );
        assert_eq!(matches!(control, Control::Edit(_)), !place, "{kind:?}");
    }
    // on the page: the row's control is a button, and no text field holds the path
    let world = world(MODELS);
    let mut app = open(&world, Lang::En);
    let pick = app.view.node(Act::PanelItem(0)).expect("choose button");
    assert!(matches!(app.ui.widget(pick), Some(Widget::Button(_))));
    let tree = app.ui.a11y_tree();
    let tr = app.ui.translator().clone();
    let shown: Vec<String> = tree
        .iter()
        .flat_map(|n| [n.name.clone(), n.value.clone()])
        .flatten()
        .map(|l| l.resolve(&tr).replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert!(
        shown.iter().any(|t| t == "Documents › نماذج"),
        "the place by its names: {shown:?}"
    );
    assert!(!shown.iter().any(|t| t.contains("/data/ultar")));
}

#[test]
fn the_chosen_folder_is_stored_and_only_our_answer_counts() {
    let world = world("");
    let mut app = open(&world, Lang::De);
    assert!(app.view.node(Act::PanelItemClear(0)).is_none());
    let pick = app.view.node(Act::PanelItem(0)).expect("choose button");
    click(&mut app, pick);
    let asked = world.borrow().system.picker.asked.clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, Purpose::Folder);
    let ticket = asked[0].1.clone();
    assert!(ultar_bus::messages::filepick::is_ticket(&ticket));
    assert!(sets(&world).is_empty());
    // somebody else's answer, then "cancelled" with another ticket: nothing changes
    world.borrow_mut().system.picker.answers = vec![
        answer(
            "ffffffffffffffffffffffffffffffff",
            Some("/data/ultar/areas/home/evil"),
        ),
        answer("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", None),
    ];
    app.poll().unwrap();
    assert!(sets(&world).is_empty());
    assert!(app.state.pick.is_some());
    // ours
    world.borrow_mut().system.picker.answers = vec![answer(&ticket, Some(MODELS))];
    app.poll().unwrap();
    assert_eq!(
        sets(&world),
        [format!(
            "settings.set assistant.model_place=Text({MODELS:?})"
        )]
    );
    assert!(app.state.pick.is_none());
    // the same answer again is nobody's
    world.borrow_mut().system.picker.answers =
        vec![answer(&ticket, Some("/data/ultar/areas/home/x"))];
    app.poll().unwrap();
    assert_eq!(sets(&world).len(), 1);
}

#[test]
fn cancel_changes_nothing_and_remove_forgets_the_place() {
    let world = world(MODELS);
    let mut app = open(&world, Lang::Ar);
    let pick = app.view.node(Act::PanelItem(0)).expect("choose button");
    click(&mut app, pick);
    let ticket = world.borrow().system.picker.asked[0].1.clone();
    world.borrow_mut().system.picker.answers = vec![answer(&ticket, None)];
    app.poll().unwrap();
    assert!(sets(&world).is_empty());
    assert!(app.state.pick.is_none());
    if let Ok(dir) = std::env::var("ULTAR_SETTINGS_SHOTS") {
        write_png(
            &std::path::Path::new(&dir).join("settings-place-ar.png"),
            &mut app.ui,
        );
    }
    let clear = app
        .view
        .node(Act::PanelItemClear(0))
        .expect("remove button");
    click(&mut app, clear);
    assert_eq!(
        sets(&world),
        ["settings.set assistant.model_place=Text(\"\")"]
    );
}

#[test]
fn without_files_the_row_says_so() {
    let world = world("");
    world.borrow_mut().system.picker.available = false;
    let mut app = open(&world, Lang::En);
    let pick = app.view.node(Act::PanelItem(0)).expect("choose button");
    click(&mut app, pick);
    assert!(app.state.pick.is_none());
    assert!(world.borrow().system.picker.asked.is_empty());
    assert!(sets(&world).is_empty());
}

#[test]
fn places_read_as_names() {
    let tr = translator(Lang::De);
    for (path, shown) in [
        ("/data/ultar/areas/documents", "Dokumente"),
        (
            "/data/ultar/areas/media-pictures/Urlaub/2026",
            "Bilder › Urlaub › 2026",
        ),
        ("/run/ultar/media/amal/STICK/Sicherung", "STICK › Sicherung"),
        ("/run/ultar/media/amal/STICK", "STICK"),
        ("/srv/models", "/srv/models"),
    ] {
        assert_eq!(place_text(path, &[], &tr), shown, "{path}");
    }
}

/// The Ultar kernel mounts a drive below `/media` under a name of its own; the person reads the
/// drive's label, or what it is and how big.
#[test]
fn a_place_on_a_drive_reads_as_the_drives_name() {
    let tr = translator(Lang::De);
    let drive = |folder: &str, name: &str, kind| Drive {
        folder: folder.into(),
        name: name.into(),
        kind,
        total_bytes: 32 << 30,
        ..Drive::default()
    };
    let drives = [
        drive("usb0-2048", "FOTOS", DriveKind::Usb),
        drive("nvme0n1-2048", "", DriveKind::Disk),
    ];
    for (path, shown) in [
        ("/media/usb0-2048/2026/Mai", "FOTOS › 2026 › Mai"),
        ("/media/usb0-2048", "FOTOS"),
        ("/media/nvme0n1-2048/llm", "Festplatte 32,0 GB › llm"),
        // pulled out, or not told of
        ("/media/usb1-2048/llm", "USB-Speicher › llm"),
        ("/media/nvme1n1-2048/llm", "Festplatte › llm"),
    ] {
        assert_eq!(place_text(path, &drives, &tr), shown, "{path}");
    }
}

/// The row of a place asks what the drive is called when the place lies on one – and only then.
#[test]
fn the_row_of_a_place_on_a_drive_says_its_name() {
    let world = world("/media/usb0-2048/Modelle");
    world.borrow_mut().system.drives = Some(vec![Drive {
        folder: "usb0-2048".into(),
        name: "FOTOS".into(),
        kind: DriveKind::Usb,
        ..Drive::default()
    }]);
    let mut app = open(&world, Lang::De);
    let texts = |app: &mut App| {
        let all = app.ui.a11y_tree().into_iter();
        let tr = app.ui.translator().clone();
        all.map(|n| n.describe(&tr)).collect::<Vec<_>>()
    };
    let all = texts(&mut app);
    assert!(all.iter().any(|t| t.contains("FOTOS › Modelle")), "{all:?}");
    assert!(!all.iter().any(|t| t.contains("usb0")), "{all:?}");
}
