//! The world of the grouped-sidebar tests: settingsd as on a phone-capable laptop, users,
//! apps and drives, and the helpers that read the screen.
#![allow(dead_code)]

use super::common::*;
use ultar_bus::messages::account_local::{PictureInfo, UserKind};
use ultar_bus::messages::settings::{
    ChoiceInfo, ItemInfo, ItemKind, PanelInfo, RiskInfo, ScopeInfo, SettingValue,
};
use ultar_bus::Text;
use ultar_i18n::Lang;
use ultar_settings::service::fake::Shared;
use ultar_settings::service::system::{AppEntry, Drive, LocalUser};
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::NodeId;

pub fn row(key: &str, kind: ItemKind, value: SettingValue) -> ItemInfo {
    let stem: Vec<&str> = key.split('.').filter(|s| *s != "<id>").collect();
    let stem = stem.join(".");
    ItemInfo {
        key: key.into(),
        label: Text::key(&format!("settings.{stem}.label")),
        description: Text::key(&format!("settings.{stem}.desc")),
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

pub fn flag(key: &str) -> ItemInfo {
    row(key, ItemKind::Toggle, SettingValue::Flag(false))
}

/// settingsd as on a phone-capable laptop: the panels of the boards, the mobile network, a
/// text row on Date and time, the two wired rows and one waiting row on Mouse, and Sharing in full.
pub fn all_panels() -> Vec<PanelInfo> {
    let board = board_world(3, true).borrow().panels.clone();
    let mut panels = board.unwrap_or_default();
    panels.retain(|p| !["sharing", "date_time", "pointer"].contains(&p.id.as_str()));
    panels.push(panel("mobile", vec![flag("mobile.data")]));
    let zone = ItemKind::Text {
        format: "timezone".into(),
    };
    let zone = row(
        "datetime.timezone.name",
        zone,
        SettingValue::Text(String::new()),
    );
    panels.push(panel("date_time", vec![zone]));
    let pointer = vec![
        flag("pointer.natural_scroll"),
        flag("pointer.touchpad.gestures"),
    ];
    panels.push(panel("pointer", pointer));
    panels.push(panel("sharing", sharing_rows()));
    panels
}

/// Sharing as settingsd lists it: a host name, switches, a choice and a list of folders.
pub fn sharing_rows() -> Vec<ItemInfo> {
    let networks = ItemKind::Choice {
        choices: ["private", "all"]
            .iter()
            .map(|c| ChoiceInfo {
                id: (*c).into(),
                label: Text::key(&format!("settings.sharing.networks.choice.{c}")),
            })
            .collect(),
    };
    vec![
        row(
            "sharing.device_name",
            ItemKind::Text {
                format: "host".into(),
            },
            SettingValue::Text("ultar".into()),
        ),
        flag("sharing.visible"),
        row(
            "sharing.networks",
            networks,
            SettingValue::Text("private".into()),
        ),
        flag("sharing.files"),
        row(
            "sharing.files.folders",
            ItemKind::List {
                format: "path".into(),
                max_len: 16,
            },
            SettingValue::List(Vec::new()),
        ),
        flag("sharing.screen"),
        flag("sharing.ssh"),
        flag("sharing.remote_control"),
        flag(ultar_settings::wired::SHOW_PLANNED),
    ]
}

/// Turns the developer option "show planned settings" on or off in the world.
pub fn planned(world: &Shared, on: bool) {
    let mut w = world.borrow_mut();
    let panels = w.panels.as_mut().expect("panels");
    for item in panels.iter_mut().flat_map(|p| p.items.iter_mut()) {
        if item.key == ultar_settings::wired::SHOW_PLANNED {
            item.value = SettingValue::Flag(on);
        }
    }
}

pub fn panel(id: &str, items: Vec<ItemInfo>) -> PanelInfo {
    PanelInfo {
        id: id.into(),
        title: Text::key(&format!("settings.panel.{id}")),
        items,
    }
}

pub fn world() -> Shared {
    let world = board_world(3, true);
    {
        let mut w = world.borrow_mut();
        w.panels = Some(all_panels());
        w.system.users = Some(vec![user("anas", true), user("leila", false)]);
        w.system.apps = Some(vec![AppEntry {
            id: "org.ultar.files".into(),
            version: "0.8.0".into(),
            permissions: vec![("network".into(), true), ("background".into(), false)],
            rest: None,
        }]);
        let gib = 1u64 << 30;
        w.system.drives = Some(vec![
            Drive {
                own: true,
                total_bytes: 64 * gib,
                free_bytes: 16 * gib,
                ..Drive::default()
            },
            Drive {
                name: "KM-USB".into(),
                total_bytes: 8 * gib,
                free_bytes: 6 * gib,
                ..Drive::default()
            },
        ]);
    }
    world
}

pub fn user(name: &str, current: bool) -> LocalUser {
    LocalUser {
        name: name.into(),
        uid: 1000,
        display_name: name.into(),
        kind: if current {
            UserKind::Administrator
        } else {
            UserKind::Standard
        },
        picture: PictureInfo::Initials,
        auto_login: false,
        current,
        can_sign_in: true,
    }
}

pub fn wide(world: &Shared, lang: Lang, area: &str) -> App {
    app(
        world,
        lang,
        ThemeKind::Dark,
        content_size(1440.0, 900.0),
        area,
    )
}

/// Every name, value and description of the screen-reader tree, translated.
pub fn texts(app: &mut App) -> Vec<String> {
    let tree = app.ui.a11y_tree();
    let tr = app.ui.translator().clone();
    tree.iter()
        .flat_map(|n| [n.name.clone(), n.value.clone(), n.description.clone()])
        .flatten()
        // Names of users, apps and drives are shown isolated from the text direction.
        .map(|l| l.resolve(&tr).replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// The headings of the navigation list (its children that are not areas), translated.
pub fn headings(app: &mut App) -> Vec<(String, NodeId)> {
    let nav = app.view.nav.expect("nav");
    let tr = app.ui.translator().clone();
    let children = app.ui.children(nav).to_vec();
    let mut out = Vec::new();
    for child in children {
        if app.view.shell.act(child).is_some() {
            continue;
        }
        let text = app
            .ui
            .children(child)
            .first()
            .copied()
            .expect("heading text");
        let name = app.ui.a11y_node(text).and_then(|n| n.name).expect("name");
        out.push((name.resolve(&tr).into_owned(), text));
    }
    out
}
