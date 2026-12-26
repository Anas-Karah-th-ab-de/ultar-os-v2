//! Every app of the base system (`model::apps::all_base_apps`, 18) starts from the app grid,
//! the bar, the start surface and the search with an id the launcher knows: its launcher id
//! (`ports::bus::launcher_id`) is one the VMware image installs (`tools/vm/system-apps.sh`,
//! `SYSTEM_APPS`) and the manifest id (`apps/*/ultar-app.toml`) of a release package
//! (`tools/release/apps.list`). The assistant is no package of the launcher: every way to it
//! opens the shell's helper sheet and asks the launcher for nothing.
//!
//! The shell is in the state of a session on the VMware image: the catalog is what
//! `model::apps::from_launcher` makes of the launcher's list (`launcher.list`).

mod common;

use common::*;
use std::collections::BTreeSet;
use ultar_desktop::model::apps::{self, ASSISTANT};
use ultar_desktop::model::search::Hit;
use ultar_desktop::model::{Desktop, Open, StartView};
use ultar_desktop::ports::bus::{launcher_id, shell_id};
use ultar_desktop::shell::Effect;
use ultar_desktop::view::apps::item;
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::tokens::ThemeKind;

/// The launcher id of Ultar Office (`external/ibis-office/host/ultar-app.toml`).
const OFFICE_SUITE: &str = "office-suite";

fn repo(path: &str) -> String {
    let full = format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{full}: {e}"))
}

/// The launcher ids of the apps the desktop image installs (`tools/vm/system-apps.sh`, the one
/// list of `make-vmware.sh` and the kernel test `apps-e2e.sh`: `SYSTEM_APPS="id:binary:args|…"`),
/// and Ultar Office, the package `office-suite` that `make-vmware.sh` adds (`OFFICE_STAGING`).
fn vmware_apps() -> BTreeSet<String> {
    let script = repo("tools/vm/system-apps.sh");
    let list = script
        .lines()
        .find_map(|l| l.trim_start().strip_prefix("SYSTEM_APPS=\""))
        .expect("SYSTEM_APPS= in system-apps.sh");
    let image = repo("tools/vm/make-vmware.sh");
    let mut lines = image.lines().map(str::trim_start);
    assert!(
        lines.any(|l| l.starts_with("staged_app office-suite \"$OFFICE_STAGING\" ")),
        "the desktop image carries Ultar Office"
    );
    // … and what is staged is signed into the folder of the image's apps, and installed from there
    let staged = image
        .split("\nstaged_app() {\n")
        .nth(1)
        .expect("staged_app");
    let staged = staged.split("\n}\n").next().unwrap_or_default();
    for place in [
        "\"$W/staged\" \"$R/usr/lib/ultar/apps/$id.uap\" \"$KEY\"",
        "\"install\", \"/usr/lib/ultar/apps/@ID@.uap\"",
    ] {
        assert!(staged.contains(place), "staged_app: {place}");
    }
    list.split('|')
        .filter_map(|entry| entry.split(':').next())
        .map(str::to_owned)
        .chain([OFFICE_SUITE.to_owned()])
        .collect()
}

/// The manifest ids of the release packages (`tools/release/apps.list`) built from `apps/`.
fn release_apps() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let list = repo("tools/release/apps.list");
    let crates = list
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_whitespace().next());
    for name in crates {
        // the office suite is built outside `apps/` (external/ibis-office)
        let path = match name {
            "ultar-office-suite" => "external/ibis-office/host/ultar-app.toml".to_owned(),
            _ => format!("apps/{name}/ultar-app.toml"),
        };
        let manifest = repo(&path);
        let id = manifest.lines().find_map(|l| {
            let (key, value) = l.split_once('=')?;
            (key.trim() == "id").then(|| value.trim().trim_matches('"').to_owned())
        });
        out.insert(id.unwrap_or_else(|| panic!("{path}: no id")));
    }
    out
}

/// A session on the VMware image: the launcher answers and lists what the image installs.
fn session() -> Desktop {
    let mut d = Desktop::new(Lang::Ar);
    d.presence.launcher = true;
    d.presence.settings = true;
    d.presence.bus = true;
    let listed: Vec<String> = vmware_apps().iter().map(|id| shell_id(id)).collect();
    d.catalog = apps::from_launcher(&listed);
    d
}

fn harness() -> Harness {
    Harness::with(session(), Lang::Ar, ThemeKind::Dark)
}

fn ids() -> Vec<String> {
    apps::all_base_apps().into_iter().map(|a| a.id).collect()
}

/// What one click did: the apps asked of the launcher, or the helper sheet for the assistant.
fn started(h: &mut Harness, app: &str, way: &str) {
    let launched: Vec<String> = h
        .take()
        .into_iter()
        .filter_map(|e| match e {
            Effect::Launch { app, .. } => Some(app),
            _ => None,
        })
        .collect();
    if app == ASSISTANT {
        assert!(
            launched.is_empty(),
            "{way}: the launcher was asked for {launched:?}"
        );
        assert_eq!(h.shell.d.open, Open::Helper, "{way}: the helper sheet");
        assert!(h.popup.is_some(), "{way}: the helper sheet is built");
    } else {
        assert_eq!(launched, [app], "{way}: {app}");
        let id = launcher_id(app);
        assert!(vmware_apps().contains(id), "{way}: {id} not in the image");
        assert!(release_apps().contains(id), "{way}: {id} has no package");
    }
}

/// Scrolls the open popup until `target` is in view.
fn reveal(h: &mut Harness, target: &Target) {
    let p = h.popup.as_mut().expect("a popup is open");
    let node = p.view.node(target).expect("the node");
    p.view.ui.scroll_into_view(node).expect("scrolled");
    let _ = p.view.ui.content_size();
}

#[test]
fn every_base_app_is_a_package_of_the_launcher_or_the_shells_assistant() {
    let (image, packages) = (vmware_apps(), release_apps());
    assert_eq!(ids().len(), 19);
    let catalog: Vec<String> = session().catalog.into_iter().map(|a| a.id).collect();
    for app in ids() {
        let id = launcher_id(&app);
        if app == ASSISTANT {
            assert!(!image.contains(id) && !packages.contains(id), "{app}");
        } else {
            assert!(
                image.contains(id),
                "{app}: {id} is not installed by the image"
            );
            assert!(packages.contains(id), "{app}: {id} has no release package");
            assert_eq!(shell_id(id), app, "{app}: the way back");
        }
        assert!(catalog.contains(&app), "{app} is missing from the grid");
    }
    // the image installs nothing the shell cannot name
    for id in &image {
        assert!(ids().contains(&shell_id(id)), "{id} is no base app");
    }
}

#[test]
fn a_click_in_the_app_grid_starts_every_base_app() {
    for app in ids() {
        let mut h = harness();
        h.open_grid();
        h.click_popup(Target::AppItem(app.clone()));
        started(&mut h, &app, "grid click");
        // the item "Open" of its menu, and "New window"
        for id in [item::OPEN, item::NEW_WINDOW] {
            let mut h = harness();
            h.open_grid();
            let node = h
                .popup
                .as_ref()
                .and_then(|p| p.view.node(&Target::AppItem(app.clone())))
                .expect("the app in the grid");
            h.dispatch_popup(vec![Action {
                node,
                kind: ActionKind::MenuChosen(id),
            }]);
            started(&mut h, &app, "grid menu");
        }
    }
}

#[test]
fn a_tile_of_the_bar_starts_every_base_app_pinned_to_it() {
    // The bar holds at most `MAX_BAR_TILES`: the apps are pinned in turns of that many.
    for pinned in ids().chunks(apps::MAX_BAR_TILES) {
        let mut h = harness();
        h.shell.d.places.pinned = pinned.to_vec();
        h.apply(ultar_desktop::shell::Outcome::surfaces());
        for (i, app) in pinned.iter().enumerate() {
            h.click_bar(Target::App(i));
            started(&mut h, app, "bar tile");
            h.middle_bar(Target::App(i));
            started(&mut h, app, "bar middle click");
        }
    }
}

#[test]
fn the_search_and_the_start_surface_start_every_base_app() {
    for app in ids() {
        let mut h = harness();
        h.click_bar(Target::Search);
        assert_eq!(h.shell.d.open, Open::Start(StartView::Home));
        let name = apps::installed(&app).display_name(&h.shell.tr);
        h.type_popup(&name);
        let hit = Target::Result(Hit::App(app.clone()));
        assert!(h.popup_target(&hit), "{app}: no hit for {name}");
        h.click_popup(hit);
        started(&mut h, &app, "search hit");
        // every app in the groups of "All apps"
        let mut h = harness();
        h.click_bar(Target::Start);
        h.click_popup(Target::StartAll);
        assert_eq!(h.shell.d.open, Open::Start(StartView::All));
        // the groups are longer than the sheet: scrolled to like the wheel does
        reveal(&mut h, &Target::AppItem(app.clone()));
        h.click_popup(Target::AppItem(app.clone()));
        started(&mut h, &app, "all apps");
    }
    // the standard pins of the start surface, the assistant among them
    let mut h = harness();
    let pins = h.shell.d.places.start.clone();
    assert!(pins.contains(&ASSISTANT.to_owned()));
    for app in pins {
        h.click_bar(Target::Start);
        h.click_popup(Target::StartPin(app.clone()));
        started(&mut h, &app, "start pin");
        h.shell.close();
    }
}
