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
