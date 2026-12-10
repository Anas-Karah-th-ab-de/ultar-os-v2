//! S29 of the UI plan (§3.6 "Layout-Schutz"): the test languages `xx-long` (every text 40 %
//! longer) and `xx-rtl` (mirrored layout, Latin text), installed as packs at run time, on every
//! area of Settings in a compact and a wide window. What each page draws is audited
//! (`ultar_ui::audit`): no text is cut off unless it was shortened on purpose with "…", and no
//! two texts are drawn over each other. `ULTAR_CONFORMANCE_OUT=<dir>` also writes the renders
//! (`s29-<lang>-<w>x<h>-<area>.png`).

mod common;

use common::*;
use std::path::PathBuf;
use std::sync::OnceLock;
use ultar_i18n::Lang;
use ultar_settings::areas::AREAS;
use ultar_ui::audit;
use ultar_ui::tokens::ThemeKind;

/// The two test packs, made from the English catalogs of the source tree, registered once.
fn test_langs() -> [Lang; 2] {
    static PACKS: OnceLock<PathBuf> = OnceLock::new();
    let root = PACKS.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("ultar-settings-s29-{}", std::process::id()));
        let parts = ultar_i18n::tooling::find_parts(&repo());
        for tag in ["xx-long", "xx-rtl"] {
            ultar_i18n::tooling::test_pack(&parts, tag, &dir).expect("test pack");
        }
        dir
    });
    ["xx-long", "xx-rtl"].map(|tag| {
        ultar_i18n::registry::register_dir(&root.join(tag)).expect("register the test pack")
    })
}

/// The compact window (a small screen) and a wide one.
const SIZES: [(f32, f32); 2] = [(640.0, 480.0), (1280.0, 800.0)];

#[test]
fn s29_test_languages_on_every_settings_area_cut_and_overlap_nothing() {
    let out = std::env::var_os("ULTAR_CONFORMANCE_OUT").map(PathBuf::from);
    let mut problems = Vec::new();
    for lang in test_langs() {
        assert!(lang.is_available() && !lang.is_built_in());
        for (w, h) in SIZES {
            for area in AREAS.iter() {
                let world = board_world(2, true);
                {
                    let mut w = world.borrow_mut();
                    w.net = Some(Default::default());
                    w.bluetooth = Some(Default::default());
                    w.audio = Some(Default::default());
                    w.system.mesh.state = Some(two_devices());
                }
                let mut app = app(&world, lang, ThemeKind::Dark, content_size(w, h), area.id);
                app.ui.layout();
                let (canvas, drawn) = audit::record(|| ultar_ui::snapshot::render(&mut app.ui));
                let canvas = canvas.expect("render");
                assert!(
                    drawn.texts.len() > 3,
                    "{} {lang} {w}x{h}: nothing drawn",
                    area.id
                );
                for p in audit::problems(&drawn) {
                    problems.push(format!("{lang} {w}x{h} {}: {p}", area.id));
                }
                if let Some(dir) = &out {
                    let image = ultar_ui::snapshot::Image::from_canvas(&canvas);
                    let name = format!("s29-{lang}-{w}x{h}-{}.png", area.id);
                    std::fs::create_dir_all(dir).expect("dir");
                    std::fs::write(dir.join(name), image.encode_png().expect("png"))
                        .expect("write");
                }
            }
        }
    }
    problems.dedup();
    assert!(
        problems.is_empty(),
        "{} layout problems:\n{}",
        problems.len(),
        problems
            .iter()
            .take(120)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The mesh with a connected and an absent paired device (cards with every label).
fn two_devices() -> ultar_bus::messages::mesh::MeshState {
    use ultar_bus::messages::mesh::{DeviceKind, Grant, MeshState, Peer};
    let mut near = Peer::new("phone-id", "KM One", DeviceKind::Phone);
    (near.paired, near.reachable) = (true, true);
    near.set_grants(vec![
        Grant::Files,
        Grant::Clipboard,
        Grant::Call,
        Grant::View,
    ]);
    let mut away = Peer::new("tab-id", "Tab", DeviceKind::Tablet);
    away.paired = true;
    away.set_grants(vec![Grant::Control, Grant::Compute, Grant::Model]);
    MeshState {
        enabled: true,
        id: "abcd2345efgh6789ijkl".into(),
        name: "ultar-pc".into(),
        peers: vec![near, away],
    }
}

/// The test languages really are what they claim: longer texts, mirrored layout.
#[test]
fn the_test_languages_are_long_and_mirrored() {
    let [long, rtl] = test_langs();
    assert!(!long.is_rtl() && rtl.is_rtl());
    let en = translator(Lang::En);
    let tr_long = translator(long);
    let tr_rtl = translator(rtl);
    let key = "settings.region.language.label";
    assert!(tr_long.t(key).chars().count() > en.t(key).chars().count());
    assert_eq!(tr_rtl.t(key), en.t(key));
}

/// S29 on the pages that are no area of their own: the problem solver of every area that
/// has one, and the search results, on a device in use (the start page and "What changed?"
/// are areas: the test above covers them).
#[test]
fn s29_test_languages_on_the_solver_and_the_search_results() {
    let mut problems = Vec::new();
    for lang in test_langs() {
        for (w, h) in SIZES {
            let world = common::living::living_world();
            let mut apps = Vec::new();
            for area in ultar_settings::troubleshoot::AREAS {
                let mut app = app(&world, lang, ThemeKind::Dark, content_size(w, h), area);
                activate(&mut app, ultar_settings::action::Act::Troubleshoot);
                apps.push((format!("fix-{area}"), app));
            }
            let mut found = app(&world, lang, ThemeKind::Dark, content_size(w, h), "home");
            if let Some(field) = found.view.search {
                click(&mut found, field);
                type_text(&mut found, "s");
            }
            apps.push(("search".to_owned(), found));
            for (name, mut app) in apps {
                app.ui.layout();
                let (canvas, drawn) = audit::record(|| ultar_ui::snapshot::render(&mut app.ui));
                canvas.expect("render");
                for p in audit::problems(&drawn) {
                    problems.push(format!("{lang} {w}x{h} {name}: {p}"));
                }
            }
        }
    }
    problems.dedup();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
