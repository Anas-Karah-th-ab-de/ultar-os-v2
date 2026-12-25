//! Board CameraMic (OFFEN-PLAN 4.1c): the system dialog's question for the camera's microphone
//! has the two answers of the board – "Don't allow: video without sound" (the focus) and
//! "Allow" (kept) – and no "this time"; every other permission keeps its three.

use ultar_bus::messages::sysdialog::{AskPermission, Permission, REASON_VIDEO_SOUND};
use ultar_desktop::dialog::view::build;
use ultar_desktop::dialog::{Dialogs, Question};
use ultar_desktop::view::{Look, Target};
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;

fn ask(permission: Permission, reason: Option<&str>) -> Dialogs {
    ask_for("app.camera", permission, reason)
}

fn ask_for(app_name: &str, permission: Permission, reason: Option<&str>) -> Dialogs {
    let mut d = Dialogs::default();
    let question = Question::Permission(AskPermission {
        app_id: "camera".into(),
        app_name: app_name.into(),
        permission,
        reason: reason.map(ultar_bus::Text::key),
    });
    d.ask(1, question, 0);
    d
}

fn answers(d: &Dialogs, lang: Lang) -> (Vec<Target>, Vec<String>) {
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    let mut view = build(d, 0, Look::new(lang, ThemeKind::Light), &tr)
        .unwrap()
        .unwrap();
    let tree = view.ui.a11y_tree();
    let mut targets = Vec::new();
    let mut names = Vec::new();
    for n in tree {
        if let Some(t) = view.target(n.id) {
            targets.push(t.clone());
        }
        if let Some(l) = n.name {
            names.push(l.resolve(&tr).into_owned());
        }
    }
    (targets, names)
}

#[test]
fn the_microphone_for_the_video_has_two_answers() {
    let d = ask(Permission::Microphone, Some(REASON_VIDEO_SOUND));
    let (targets, names) = answers(&d, Lang::En);
    assert!(targets.contains(&Target::Deny) && targets.contains(&Target::AllowAlways));
    assert!(
        !targets.contains(&Target::AllowOnce),
        "no \"this time\": {targets:?}"
    );
    for want in ["Allow", "Don't allow: video without sound"] {
        assert!(names.iter().any(|n| n == want), "{want}: {names:?}");
    }
    assert!(names
        .iter()
        .any(|n| n.starts_with("Record sound with the video")));
    // the board's Arabic and the German texts are there too
    let (_, ar) = answers(&d, Lang::Ar);
    assert!(ar.iter().any(|n| n == "عدم السماح: فيديو بلا صوت"), "{ar:?}");
    let (_, de) = answers(&d, Lang::De);
    assert!(
        de.iter()
            .any(|n| n.starts_with("Ton mit dem Video aufnehmen")),
        "{de:?}"
    );
}

/// Gegenprobe: the microphone without that reason (an app from another system, a site) and
/// every other permission keep "this time".
#[test]
fn other_questions_keep_three_answers() {
    for d in [
        ask(Permission::Microphone, None),
        ask(Permission::Camera, Some(REASON_VIDEO_SOUND)),
    ] {
        let (targets, _) = answers(&d, Lang::En);
        assert!(targets.contains(&Target::AllowOnce), "{targets:?}");
    }
}

/// The VM of the device run, 25 December 2026: „„Mein-lager“ (auf diesem Gerät gebaut)“ …
#[test]
fn an_app_made_here_stands_in_one_pair_of_quotation_marks() {
    let d = ask_for("app.local.mein-lager", Permission::Camera, None);
    for (lang, title) in [
        (
            Lang::De,
            "„Mein-lager (auf diesem Gerät gebaut)“ die Kamera verwenden lassen?",
        ),
        (
            Lang::En,
            "Allow “Mein-lager (made on this device)” to use the camera?",
        ),
        (
            Lang::Ar,
            "السماح لـ «Mein-lager (صُنع على هذا الجهاز)» باستخدام الكاميرا؟",
        ),
    ] {
        let (_, names) = answers(&d, lang);
        // (every name stands in its own direction: invisible marks around it)
        let marks = ['\u{2068}', '\u{2069}'];
        let said = names.iter().any(|n| n.replace(marks, "") == title);
        assert!(said, "{title}: {names:?}");
    }
}
