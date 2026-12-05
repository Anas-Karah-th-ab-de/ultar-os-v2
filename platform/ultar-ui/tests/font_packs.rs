//! Font packs (UI plan §3.6 "Schriften"): a language names its script in its `lang.toml`; the
//! toolkit loads the script's font pack from the pack folders when it first lays out text of
//! that language. Hebrew (`Hebr`) is not embedded and comes as a pack (Noto Sans Hebrew, OFL,
//! `assets/fonts/packs/Hebr`); Cyrillic and Greek are covered by the embedded Noto Sans.

use std::path::PathBuf;
use ultar_ui::paint::{layout_text, PaintEnv, Resources, TextSpec};
use ultar_ui::text::{font_packs, FontId, TextEngine, TextStyle};
use ultar_ui::tokens::{ThemeKind, TypeSize};
use ultar_ui::Lang;

const SHALOM: &str = "שלום עולם";

/// Hebrew as a language pack: only its `lang.toml` (the script is what matters here).
fn hebrew() -> Lang {
    let root = std::env::temp_dir().join(format!("ultar-ui-fonts-{}", std::process::id()));
    let dir = root.join("he");
    std::fs::create_dir_all(&dir).unwrap();
    let toml =
        "tag = \"he\"\nname = \"עברית\"\ndirection = \"rtl\"\nscript = \"Hebr\"\nplural = \"he\"\n";
    std::fs::write(dir.join("lang.toml"), toml).unwrap();
    ultar_i18n::registry::register_dir(&dir).unwrap()
}

fn layout(engine: &mut TextEngine, lang: Lang) -> Vec<(FontId, u16)> {
    let style = TextStyle::new(16.0, lang);
    let l = engine.layout(SHALOM, &style, None);
    l.glyphs.iter().map(|g| (g.font, g.id)).collect()
}

#[test]
fn hebrew_letters_have_no_glyph_without_the_pack() {
    let mut engine = TextEngine::new().unwrap();
    let glyphs = layout(&mut engine, Lang::En);
    // the embedded faces have no Hebrew: the letters are the "missing" glyph 0
    assert!(glyphs.iter().any(|(_, id)| *id == 0), "{glyphs:?}");
}

#[test]
fn the_script_of_the_language_loads_its_font_pack() {
    let he = hebrew();
    assert_eq!(he.script(), "Hebr");
    let mut engine = TextEngine::new().unwrap();
    engine.ensure_script(he.script());
    let glyphs = layout(&mut engine, he);
    let letters: Vec<&(FontId, u16)> = glyphs
        .iter()
        .filter(|(font, _)| font.pack_slot().is_some())
        .collect();
    // eight letters and the space between them (a space takes the font of its neighbour)
    assert_eq!(
        letters.len(),
        glyphs.len(),
        "every glyph from the pack: {glyphs:?}"
    );
    assert!(glyphs.len() >= 8);
    assert!(glyphs.iter().all(|(_, id)| *id != 0), "{glyphs:?}");
    let (font, _) = letters[0];
    assert_eq!(font.family(), "Hebr");
    assert!(font.file_name().starts_with("NotoSansHebrew-"));
    assert!(!font.bytes().is_empty());
    // the painter does it by itself: the language's script decides
    let mut resources = Resources {
        text: TextEngine::new().unwrap(),
        icons: ultar_ui::icon::IconCache::new().unwrap(),
    };
    let env = PaintEnv::new(he, ThemeKind::Dark);
    let l = layout_text(
        &mut resources,
        &env,
        SHALOM,
        TextSpec::new(TypeSize::S15),
        None,
    );
    assert!(l.glyphs.iter().all(|g| g.id != 0));
    assert!(l.rtl, "Hebrew runs right to left");
}

#[test]
fn cyrillic_and_greek_need_no_pack() {
    let mut engine = TextEngine::new().unwrap();
    let style = TextStyle::new(16.0, Lang::En);
    let l = engine.layout("Привет Γειά", &style, None);
    assert!(l
        .glyphs
        .iter()
        .all(|g| g.id != 0 && g.font.pack_slot().is_none()));
    assert!(font_packs::built_in("Cyrl") && font_packs::built_in("Grek"));
    let dev = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/fonts/packs/Hebr"
    ));
    assert!(
        dev.join("OFL.txt").is_file(),
        "the licence ships with the pack"
    );
}
