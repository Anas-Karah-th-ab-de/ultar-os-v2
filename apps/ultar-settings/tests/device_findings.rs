//! Findings of the device run on .70 (UI-UMBAU P0): the resolution reads left to right in
//! Arabic (N7), a 31.5″ desk monitor the framebuffer reports as internal is not called
//! "built-in" (N7), and the input languages show the ones in effect when none are chosen (N8).

mod common;

use common::*;
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::settings::{ItemInfo, ItemKind, PanelInfo, RiskInfo, ScopeInfo};
use ultar_bus::Text;
use ultar_i18n::Lang;
use ultar_settings::App;
use ultar_ui::tokens::ThemeKind;

fn texts(app: &mut App) -> Vec<String> {
    let tr = app.ui.translator().clone();
    app.ui
        .a11y_tree()
        .iter()
        .flat_map(|n| [n.name.clone(), n.value.clone()])
        .flatten()
        .map(|l| l.resolve(&tr).into_owned())
        .collect()
}

#[test]
fn resolutions_keep_their_order_in_arabic() {
    let world = board_world(3, true);
    let size = content_size(1440.0, 900.0);
    let mut app = app(&world, Lang::Ar, ThemeKind::Dark, size, "displays");
    let shown = texts(&mut app);
    let with = shown.iter().filter(|t| t.contains('×')).collect::<Vec<_>>();
    assert!(!with.is_empty(), "{shown:?}");
    for t in with {
        assert!(
            t.contains("\u{2068}3840 × 2160\u{2069}")
                || t.contains("\u{2068}1920 × 1080\u{2069}")
                || t.contains("\u{2068}2560 × 1440\u{2069}")
                || t.contains("\u{2068}1280 × 720\u{2069}"),
            "not isolated: {t:?}"
        );
    }
}

#[test]
fn a_large_internal_display_is_not_called_built_in() {
    let world = board_world(1, true);
    {
        let mut w = world.borrow_mut();
        let outputs = w.outputs.as_mut().expect("outputs");
        outputs[0].diagonal_tenths = 315;
    }
    let size = content_size(1440.0, 900.0);
    let mut app = app(&world, Lang::Ar, ThemeKind::Dark, size, "displays");
    let built_in = app
        .ui
        .translator()
        .t_args(
            "app.settings.display.builtin_long",
            &[("size", ultar_i18n::Arg::Str("31.5″"))],
        )
        .into_owned();
    let shown = texts(&mut app);
    assert!(!shown.contains(&built_in), "{shown:?}");
}

fn languages_item(value: Vec<String>) -> ItemInfo {
    ItemInfo {
        key: "keyboard.input_languages".into(),
        label: Text::key("settings.keyboard.input_languages.label"),
        description: Text::key("settings.keyboard.input_languages.desc"),
        kind: ItemKind::List {
            format: "name".into(),
            max_len: 8,
        },
        value: SettingValue::List(value.clone()),
        default: SettingValue::List(Vec::new()),
        risk: RiskInfo::Safe,
        scope: ScopeInfo::User,
        writable: true,
        pending: false,
        template: false,
    }
}

#[test]
fn empty_input_languages_show_the_ones_in_effect() {
    let world = board_world(3, true);
    {
        let mut w = world.borrow_mut();
        let panels = w.panels.as_mut().expect("panels");
        panels.retain(|p| p.id != "keyboard");
        panels.push(PanelInfo {
            id: "keyboard".into(),
            title: Text::key("settings.panel.keyboard"),
            items: vec![languages_item(Vec::new())],
        });
        let mut layouts = languages_item(Vec::new());
        layouts.key = "region.keyboard.layouts".into();
        layouts.value = SettingValue::Text("ar_en".into());
        let region = panels
            .iter_mut()
            .find(|p| p.id == "region")
            .expect("region");
        region.items.push(layouts);
    }
    let size = content_size(1440.0, 900.0);
    let mut app = app(&world, Lang::En, ThemeKind::Dark, size, "keyboard");
    let field = app
        .view
        .node(ultar_settings::action::Act::PanelItem(0))
        .expect("languages");
    assert_eq!(app.ui.text(field).unwrap(), "ar, en");
}
