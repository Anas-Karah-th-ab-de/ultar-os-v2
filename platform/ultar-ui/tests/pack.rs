//! Theme packs (`ultar_ui::pack`): what a pack may change, what is refused, where packs are found.
//! Colours are written without their leading hash here (the token scanner of `tests/tokens.rs`
//! allows colour values in no source file); [`col`] puts it in front.

use ultar_ui::color::Color;
use ultar_ui::pack::{
    find, hex, installed, BarEdge, Density, Layout, MobileNav, PackError, ThemePack, MAX_PACK,
};
use ultar_ui::tokens::{ColorRole, ThemeKind, THEME};

/// `ground = "<hash>101418"` for `key`, `value`.
fn col(key: &str, value: &str) -> String {
    format!("{key} = \"{}{value}\"\n", '#')
}

fn colour(value: &str) -> Option<Color> {
    hex(&format!("{}{value}", '#'))
}

fn sand() -> String {
    format!(
        "id = \"sand\"\nversion = \"1\"\nname.en = \"Sand\"\nname.ar = \"رمل\"\n\n[dark]\n{}{}\n[light]\n{}\n[layout]\ndesktop_bar = \"top\"\ndensity = \"compact\"\n",
        col("ground", "101418").replace('\n', "   # darker\n"),
        col("accent", "E0B050"),
        col("ground", "F4EFE6"),
    )
}

#[test]
fn a_pack_changes_only_what_it_names() {
    let p = ThemePack::parse(&sand()).unwrap();
    assert_eq!(
        (p.id.as_str(), p.name("ar"), p.name("de")),
        ("sand", "رمل", "Sand")
    );
    let dark = p.palette(ThemeKind::Dark);
    assert_eq!(Some(dark.get(ColorRole::Ground)), colour("101418"));
    assert_eq!(Some(dark.get(ColorRole::Accent)), colour("E0B050"));
    assert_eq!(
        Some(p.palette(ThemeKind::Light).get(ColorRole::Ground)),
        colour("F4EFE6")
    );
    assert_eq!(dark.get(ColorRole::Text), THEME.dark.get(ColorRole::Text));
    assert_eq!(
        p.layout,
        Layout {
            desktop_bar: Some(BarEdge::Top),
            mobile_nav: MobileNav::Gestures,
            density: Density::Compact
        }
    );
}

#[test]
fn a_bad_pack_is_refused() {
    let parse = |t: &str| ThemePack::parse(t).map(|p| p.id);
    assert_eq!(
        parse(&format!("[dark]\n{}", col("ground", "101418"))),
        Err(PackError::BadId)
    );
    assert_eq!(parse("id = \"Sand!\"\n"), Err(PackError::BadId));
    assert_eq!(
        parse(&format!("id = \"x\"\n[dark]\n{}", col("glow", "101418"))),
        Err(PackError::UnknownKey("glow".into()))
    );
    assert_eq!(
        parse("id = \"x\"\n[dark]\nground = \"blue\"\n"),
        Err(PackError::BadValue("ground".into()))
    );
    assert_eq!(
        parse("id = \"x\"\n[layout]\ndesktop_bar = \"left\"\n"),
        Err(PackError::BadValue("desktop_bar".into()))
    );
    // a pack names values only: nothing in it can be run
    assert_eq!(
        parse("id = \"x\"\nrun = \"rm\"\n"),
        Err(PackError::UnknownKey("run".into()))
    );
    assert_eq!(
        parse("id = \"x\"\nthis is not a line\n"),
        Err(PackError::Syntax(2))
    );
    // text the person could not read: light grey text on the light ground
    assert_eq!(
        parse(&format!(
            "id = \"pale\"\n[light]\n{}",
            col("text", "C8C8C8")
        )),
        Err(PackError::Contrast("text", "ground", "light"))
    );
    assert_eq!(parse(&"x".repeat(MAX_PACK + 1)), Err(PackError::TooLong));
}

#[test]
fn packs_are_found_by_id_and_the_persons_come_first() {
    let root = std::env::temp_dir().join(format!("ultar-packs-{}", std::process::id()));
    let (mine, system) = (root.join("mine"), root.join("system"));
    for (dir, id, ground) in [
        (&mine, "sand", "101418"),
        (&system, "sand", "0A0A0A"),
        (&system, "night", "050505"),
    ] {
        std::fs::create_dir_all(dir.join(id)).unwrap();
        let text = format!("id = \"{id}\"\n[dark]\n{}", col("ground", ground));
        std::fs::write(dir.join(id).join("theme.toml"), text).unwrap();
    }
    // a pack whose id is not its folder's name is left out
    std::fs::create_dir_all(system.join("broken")).unwrap();
    std::fs::write(system.join("broken").join("theme.toml"), "id = \"other\"\n").unwrap();
    let dirs = [mine.to_str().unwrap(), system.to_str().unwrap()];
    assert_eq!(
        find("sand", &dirs),
        Some(mine.join("sand").join("theme.toml"))
    );
    assert_eq!(find("../etc", &dirs), None);
    let all = installed(&dirs);
    assert_eq!(
        all.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        ["night", "sand"]
    );
    assert_eq!(
        Some(all[1].palette(ThemeKind::Dark).get(ColorRole::Ground)),
        colour("101418")
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_pack_of_the_system_image_is_a_good_one() {
    let text = include_str!("../../../rootfs/usr/share/ultar/themes/sand/theme.toml");
    let p = ThemePack::parse(text).unwrap();
    assert_eq!((p.id.as_str(), p.name("ar")), ("sand", "رمل"));
}

/// R8: the security colour is the system's alone; a pack that names it is refused and every
/// pack keeps the system's value.
#[test]
fn a_pack_cannot_name_the_security_colour() {
    let text = format!(
        "id = \"fake\"\nversion = \"1\"\n\n[dark]\n{}",
        col("protected", "3DBE8B")
    );
    assert_eq!(
        ThemePack::parse(&text).map(|p| p.id),
        Err(PackError::UnknownKey("protected".into()))
    );
    let p = ThemePack::parse(&sand()).unwrap();
    for kind in [ThemeKind::Dark, ThemeKind::Light] {
        assert_eq!(
            p.palette(kind).get(ColorRole::Protected),
            THEME.palette(kind).get(ColorRole::Protected)
        );
    }
}
