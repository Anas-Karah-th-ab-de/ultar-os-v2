//! Settings › About (docs/referenz/MARKE.md §4): the brand facts from `ultar-brand`, version and build
//! from the installed release's os-release, never a constant; "not known" without one.

mod common;

use common::*;
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Size;

fn texts(app: &mut ultar_settings::App) -> Vec<String> {
    app.ui
        .a11y_tree()
        .iter()
        .filter_map(|n| n.name.as_ref())
        .map(|l| l.resolve(app.ui.translator()).into_owned())
        .collect()
}

#[test]
fn about_shows_the_brand_and_the_installed_release() {
    let dir = std::env::temp_dir().join(format!("ultar-about-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let release = dir.join("os-release");
    std::fs::write(
        &release,
        format!(
            "{}PRETTY_NAME=\"Ultar OS 0.9.1\"\nVERSION_ID=0.9.1\nBUILD_ID=20261124.7\n",
            ultar_brand::release::OS_RELEASE
        ),
    )
    .unwrap();
    for lang in [Lang::Ar, Lang::En] {
        let world = board_world(1, false);
        world.borrow_mut().about.os_release = Some(release.clone());
        let mut first = app(
            &world,
            lang,
            ThemeKind::Dark,
            Size::new(1440.0, 860.0),
            "about",
        );
        let all = texts(&mut first).join("\n");
        for fact in [
            ultar_brand::PRODUCT,
            ultar_brand::VENDOR,
            ultar_brand::WEBSITE,
            ultar_brand::CONTACT_EMAIL,
            "0.9.1",
            "20261124.7",
        ] {
            assert!(all.contains(fact), "{lang:?}: {fact} in\n{all}");
        }
        let developer = if lang == Lang::Ar {
            ultar_brand::DEVELOPER_AR
        } else {
            ultar_brand::DEVELOPER
        };
        assert!(all.contains(developer), "{lang:?}: developer");
        assert!(
            first
                .ui
                .a11y_tree()
                .iter()
                .any(|n| n.role == ultar_ui::ui::Role::Image
                    || n.name
                        .as_ref()
                        .is_some_and(|l| l.key_name() == Some("brand.label.mark"))),
            "the mark is named"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn about_without_a_release_file_says_so() {
    for lang in [Lang::Ar, Lang::En] {
        let world = board_world(1, false);
        let mut app2 = app(
            &world,
            lang,
            ThemeKind::Dark,
            Size::new(1440.0, 860.0),
            "about",
        );
        let none = texts(&mut app2).join("\n");
        assert!(!none.contains("0.9.1"));
        assert!(
            none.contains(&*app2.ui.translator().t("app.settings.about.unknown")),
            "{none}"
        );
    }
}

#[test]
fn a_release_without_a_build_says_not_known_never_a_dash() {
    let dir = std::env::temp_dir().join(format!("ultar-about-nb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let release = dir.join("os-release");
    std::fs::write(&release, "NAME=\"Ultar OS\"\nVERSION_ID=\"0.9.0\"\n").unwrap();
    let world = board_world(1, false);
    world.borrow_mut().about.os_release = Some(release);
    let size = Size::new(1440.0, 860.0);
    let mut app = app(&world, Lang::Ar, ThemeKind::Dark, size, "about");
    let shown = texts(&mut app);
    assert!(!shown.iter().any(|t| t == "—"), "{shown:?}");
    let unknown = app
        .ui
        .translator()
        .t("app.settings.about.unknown")
        .into_owned();
    assert!(shown.contains(&unknown), "{shown:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

fn identity(foreign: bool) -> ultar_settings::service::ident::Identity {
    ultar_settings::service::ident::Identity {
        code: Some("UGK-W12W-8MBM-5BK7-W".into()),
        serial: Some("KM1-A0-000123-7".into()),
        foreign,
        imei: Some("490154203237518".into()),
    }
}

/// Names and values (a row's sublabel is its value) of the accessibility tree.
fn names_and_values(app: &mut ultar_settings::App) -> String {
    let tr = app.ui.translator().clone();
    app.ui
        .a11y_tree()
        .iter()
        .flat_map(|n| [n.name.as_ref(), n.value.as_ref()])
        .flatten()
        .map(|l| l.resolve(&tr).into_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

fn about(world: &ultar_settings::service::fake::Shared, lang: Lang) -> ultar_settings::App {
    app(
        world,
        lang,
        ThemeKind::Dark,
        Size::new(1440.0, 860.0),
        "about",
    )
}

#[test]
fn about_shows_the_device_code_and_the_serial_number() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let world = board_world(1, false);
        world.borrow_mut().about.identity = identity(false);
        let mut page = about(&world, lang);
        let all = names_and_values(&mut page);
        let tr = page.ui.translator().clone();
        for fact in [
            "UGK-W12W-8MBM-5BK7-W",
            "KM1-A0-000123-7",
            "490154203237518",
            &tr.t("app.settings.about.imei"),
            &tr.t("app.settings.about.code"),
            &tr.t("app.settings.about.serial"),
        ] {
            assert!(all.contains(fact), "{lang:?}: {fact} in\n{all}");
        }
        assert!(
            !all.contains(&*tr.t("app.settings.about.moved")),
            "{lang:?}"
        );
    }
}

#[test]
fn about_without_identity_files_says_not_available_and_hides_the_serial() {
    let world = board_world(1, false);
    let mut page = about(&world, Lang::Ar);
    let all = texts(&mut page).join("\n");
    let tr = page.ui.translator().clone();
    assert!(
        all.contains(&*tr.t("app.settings.about.code.none")),
        "{all}"
    );
    assert!(!all.contains(&*tr.t("app.settings.about.serial")), "{all}");
    assert!(!all.contains(&*tr.t("app.settings.about.imei")), "{all}");
    assert!(page
        .view
        .node(ultar_settings::action::Act::AboutCopy)
        .is_none());
}

#[test]
fn about_warns_when_the_system_runs_on_other_hardware() {
    let world = board_world(1, false);
    world.borrow_mut().about.identity = identity(true);
    let mut page = about(&world, Lang::Ar);
    let all = texts(&mut page).join("\n");
    let warning = page
        .ui
        .translator()
        .t("app.settings.about.moved")
        .into_owned();
    assert!(all.contains(&warning), "{all}");
}

#[test]
fn the_device_code_is_copied() {
    let world = board_world(1, false);
    world.borrow_mut().about.identity = identity(false);
    let mut page = about(&world, Lang::En);
    let node = page
        .view
        .node(ultar_settings::action::Act::AboutCopy)
        .expect("copy button shown");
    click(&mut page, node);
    let copied = world.borrow().out.clipboard.clone();
    assert_eq!(copied.as_deref(), Some("UGK-W12W-8MBM-5BK7-W"));
}

#[test]
fn the_imei_is_copied() {
    let world = board_world(1, false);
    world.borrow_mut().about.identity = identity(false);
    // tall enough that the IMEI row is on screen without scrolling
    let size = Size::new(1440.0, 1600.0);
    let mut page = app(&world, Lang::De, ThemeKind::Dark, size, "about");
    let node = page
        .view
        .node(ultar_settings::action::Act::AboutCopyImei)
        .expect("copy button of the IMEI");
    click(&mut page, node);
    let copied = world.borrow().out.clipboard.clone();
    assert_eq!(copied.as_deref(), Some("490154203237518"));
}
