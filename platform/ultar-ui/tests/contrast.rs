//! S26 (UI plan §6b): every text and sign pair of the themes reaches its contrast – computed
//! from `[contrast]` of `tokens.toml`, so a new colour or a new role is checked without a
//! new test. Text 4.5:1 (high contrast 7:1), control edges and app tiles 3:1.

use ultar_ui::tokens::{contrast, ColorRole, Palette, DARK, HIGH_CONTRAST, LIGHT};

/// The pairs below `minimum`, as readable lines.
fn below(palette: &Palette, pairs: &[(ColorRole, ColorRole)], minimum: f32) -> Vec<String> {
    pairs
        .iter()
        .filter_map(|&(fg, bg)| {
            let ratio = palette.get(fg).contrast_ratio(palette.get(bg));
            (ratio < minimum).then(|| format!("{} on {}: {ratio:.2}", fg.name(), bg.name()))
        })
        .collect()
}

/// Every role of `fronts` on every role of `backs`.
fn cross(fronts: &[ColorRole], backs: &[ColorRole]) -> Vec<(ColorRole, ColorRole)> {
    fronts
        .iter()
        .flat_map(|&f| backs.iter().map(move |&b| (f, b)))
        .collect()
}

/// The themes with their text minimum and their grounds.
fn themes() -> [(&'static str, Palette, f32, &'static [ColorRole]); 3] {
    [
        ("dark", DARK, contrast::TEXT_MIN, contrast::GROUNDS),
        ("light", LIGHT, contrast::TEXT_MIN, contrast::GROUNDS),
        (
            "contrast",
            HIGH_CONTRAST,
            contrast::HIGH_CONTRAST_MIN,
            contrast::HIGH_CONTRAST_GROUNDS,
        ),
    ]
}

#[test]
fn every_text_role_is_readable_on_every_ground() {
    for (name, palette, minimum, grounds) in themes() {
        let failing = below(&palette, &cross(contrast::TEXT, grounds), minimum);
        assert!(failing.is_empty(), "{name}: {failing:?}");
        let failing = below(&palette, contrast::FILLS, minimum);
        assert!(failing.is_empty(), "{name}: {failing:?}");
    }
}

#[test]
fn control_edges_reach_three_to_one() {
    for (name, palette, _, grounds) in themes() {
        let failing = below(
            &palette,
            &cross(contrast::CONTROLS, grounds),
            contrast::SYMBOL_MIN,
        );
        assert!(failing.is_empty(), "{name}: {failing:?}");
    }
}

#[test]
fn every_app_tile_carries_a_readable_white_sign() {
    for (name, palette, minimum, _) in themes() {
        let signs = cross(&[contrast::APP_SIGN], contrast::APPS);
        let failing = below(&palette, &signs, minimum);
        assert!(failing.is_empty(), "{name}: {failing:?}");
    }
    // The tile itself stands out from where it lies (3:1, WCAG 1.4.11); in high contrast the
    // tile carries a `line` edge instead (app_symbol.rs).
    let backs = [ColorRole::Ground, ColorRole::Surface, ColorRole::Raised];
    for (name, palette) in [("dark", DARK), ("light", LIGHT)] {
        let failing = below(
            &palette,
            &cross(contrast::APPS, &backs),
            contrast::SYMBOL_MIN,
        );
        assert!(failing.is_empty(), "{name}: {failing:?}");
    }
}

#[test]
fn the_lists_name_real_roles_and_the_eight_groups() {
    assert_eq!(contrast::APPS.len(), 8);
    assert!(contrast::TEXT.contains(&ColorRole::Protected));
    assert!(contrast::GROUNDS.contains(&ColorRole::Line));
    assert!(!contrast::HIGH_CONTRAST_GROUNDS.contains(&ColorRole::Line));
}
