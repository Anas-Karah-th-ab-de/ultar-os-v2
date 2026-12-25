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
fn a_script_without_a_pack_has_no_glyphs() {
    let mut engine = TextEngine::new().unwrap();
    let style = TextStyle::new(16.0, Lang::En);
    // no pack for Devanagari is installed: the letters are the "missing" glyph 0
    let hindi = engine.layout("नमक", &style, None);
    assert!(hindi.glyphs.iter().all(|g| g.id == 0), "{:?}", hindi.glyphs);
    assert!(!font_packs::drawable("नमक"));
}

/// The packs beside the embedded faces (OFFEN-PLAN 1.5): arrows, dingbats, symbols, the older
/// emoticons and Thai are drawn in every language; an emoji no pack has is known as such.
#[test]
fn symbols_emoticons_and_thai_have_glyphs() {
    let mut engine = TextEngine::new().unwrap();
    for text in ["←↑→↓", "☀☂★☎☺♪⚙✈✉✓✗", "❤ 😀😂", "❤\u{FE0F}", "ภาษาไทย"]
    {
        for lang in [Lang::En, Lang::Ar] {
            let l = engine.layout(text, &TextStyle::new(16.0, lang), None);
            assert!(!l.glyphs.is_empty());
            assert!(l.glyphs.iter().all(|g| g.id != 0), "{text}: {:?}", l.glyphs);
        }
        assert!(font_packs::drawable(text), "{text}");
    }
    // only the pack of the emoji has it, which is not in the source tree
    assert!(!font_packs::drawable("🦭"));
}

/// What `scripts/font-packs.sh` puts into the image: folders the toolkit reads, each with its
/// licence and faces that have the script's characters.
#[test]
fn the_image_gets_a_pack_for_every_shipped_script() {
    let out = std::env::temp_dir().join(format!("ultar-ui-packs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/font-packs.sh");
    // without the emoji, which are fetched for the image (`src/text/colour_tests.rs` has a few of them)
    let made = std::process::Command::new("sh")
        .arg(script)
        .arg(&out)
        .env("EMOJI", "0")
        .status();
    assert!(made.unwrap().success());
    for (name, text) in [
        ("Hebr", SHALOM),
        ("Zsym", "✓→☺😀"),
        ("Thai", "ภาษาไทย"),
        ("Hans", "中文文件ひらカナ"),
        ("Kore", "한국어"),
    ] {
        assert!(font_packs::valid_script(name));
        let (mut licence, mut faces) = (false, 0);
        for entry in std::fs::read_dir(out.join(name)).unwrap() {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            licence |= file.starts_with("LICENSE") || file == "OFL.txt";
            if !file.ends_with(".ttf") {
                continue;
            }
            faces += 1;
            let bytes = std::fs::read(&path).unwrap();
            assert!(bytes.len() as u64 <= font_packs::MAX_FILE_BYTES, "{file}");
            let face = rustybuzz::Face::from_slice(&bytes, 0).unwrap();
            for ch in text.chars().filter(|c| !c.is_whitespace()) {
                assert!(face.glyph_index(ch).is_some(), "{file}: {ch}");
            }
        }
        assert!(
            licence && (1..=font_packs::MAX_FILES).contains(&faces),
            "{name}"
        );
    }
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn text_of_another_script_loads_its_pack_whatever_the_language_is() {
    let mut engine = TextEngine::new().unwrap();
    // a Hebrew name in an Arabic sentence; nobody called `ensure_script`
    let style = TextStyle::new(16.0, Lang::Ar);
    let mixed = format!("ملف {SHALOM} 1");
    let l = engine.layout(&mixed, &style, None);
    assert!(l.glyphs.iter().all(|g| g.id != 0), "{:?}", l.glyphs);
    let hebrew = l.glyphs.iter().filter(|g| g.font.pack_slot().is_some());
    assert!(hebrew.count() >= 8);
    let arabic = l.glyphs.iter().filter(|g| g.font == FontId::Arabic);
    assert!(arabic.count() >= 3, "Arabic keeps its own face");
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
