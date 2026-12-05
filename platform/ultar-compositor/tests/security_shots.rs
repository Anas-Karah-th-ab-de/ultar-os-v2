//! Reference pictures of the signs the compositor draws (UI plan §3.3): a system dialog with
//! its frame, the shield header and the dimmed rest; a title bar with the origin badge and
//! the recording marks over a window – Arabic and English, dark and light.
//! `ULTAR_UPDATE_SNAPSHOTS=1` writes the references.

mod common;

use common::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use ultar_compositor::app_rights::AppRights;
use ultar_compositor::{Compositor, Config, RightsTable};
use ultar_surface::proto::{OutputId, Request, Rights, Role, Sensors};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

const SHELL: u32 = 1001;
const DIALOG: u32 = 1002;
const ANDROID: u32 = 20003;

fn config(lang: Lang, theme: ThemeKind, name: &str) -> Config {
    let dir = temp_dir(name);
    let rights = dir.join("apps.toml");
    std::fs::write(&rights, "").unwrap();
    let origins = dir.join(ultar_compositor::app_origin::FILE_NAME);
    std::fs::write(&origins, format!("{ANDROID} = \"android\"\n")).unwrap();
    for p in [&rights, &origins] {
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    let me = std::fs::metadata(&rights).unwrap().uid();
    let mut table = RightsTable::default();
    table.grant(SHELL, Rights::SHELL);
    table.grant(DIALOG, Rights::SYSTEM_DIALOG);
    table.set_apps(AppRights::new(rights, 20000, 20009, me));
    Config {
        rights: table,
        lang,
        theme,
        ..test_config()
    }
}

#[test]
fn the_signs_look_as_designed() {
    for (lang, theme) in [
        (Lang::Ar, ThemeKind::Dark),
        (Lang::Ar, ThemeKind::Light),
        (Lang::En, ThemeKind::Dark),
        (Lang::En, ThemeKind::Light),
    ] {
        let suffix = format!(
            "{}_{}",
            if lang == Lang::Ar { "ar" } else { "en" },
            if theme == ThemeKind::Dark {
                "dark"
            } else {
                "light"
            }
        );
        let mut comp = compositor(
            config(lang, theme, &format!("shots-{suffix}")),
            &[(800, 500)],
        );
        let mut app = Peer::hello_as(&mut comp, ANDROID);
        let s = app.window(&mut comp, 1, 0x00_3a_4a_5a);
        app.send(&Request::SetTitle {
            surface: s,
            title: "WhatsApp".into(),
        });
        app.pump(&mut comp);
        let mut shell = Peer::hello_as(&mut comp, SHELL);
        shell.send(&Request::SensorMarks {
            sensors: Sensors {
                camera: true,
                microphone: true,
                screen: true,
            },
        });
        shell.pump(&mut comp);
        comp.render_now();
        assert_snapshot(
            &format!("signs_badge_{suffix}"),
            comp.frame(OutputId(0)).unwrap(),
        );
        dialog_shot(&mut comp, lang, theme, &suffix);
    }
}

/// The system dialog over the window: its plate and title, then the picture `signs_dialog_*`.
fn dialog_shot(comp: &mut Compositor, lang: Lang, theme: ThemeKind, suffix: &str) {
    let mut dialog = Peer::hello_as(comp, DIALOG);
    // the dialog's own surface in the theme's raised colour (tokens) and a title in the
    // language of the frame, like the real system dialog – never a white plate in the
    // dark theme or an English title in Arabic
    let plate = if theme == ThemeKind::Dark {
        0x00_1b_1f_27
    } else {
        0x00_ff_ff_ff
    };
    let d = dialog.window_role(comp, 1, Role::SystemDialog, plate);
    let title = if lang == Lang::Ar {
        "كلمة المرور"
    } else {
        "Password"
    };
    dialog.send(&Request::SetTitle {
        surface: d,
        title: title.into(),
    });
    dialog.pump(comp);
    comp.render_now();
    assert_snapshot(
        &format!("signs_dialog_{suffix}"),
        comp.frame(OutputId(0)).unwrap(),
    );
}
