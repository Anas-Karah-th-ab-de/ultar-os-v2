//! The browser wants to open an address in the home network (OFFEN-PLAN 2.10b): the question
//! names the address, says how far the answer goes, and offers "this time" – unlike the right to
//! the home network that the launcher keeps for an app.

use ultar_bus::messages::sysdialog::{AskPermission, Permission, REASON_LOCAL_SITE};
use ultar_bus::{Text, TextArg};
use ultar_desktop::dialog::view::build;
use ultar_desktop::dialog::{Dialogs, Question};
use ultar_desktop::view::{Look, Target};
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;

/// The answers and the texts of the question in `lang`.
fn shown(reason: Option<Text>, lang: Lang) -> (Vec<Target>, String) {
    let mut d = Dialogs::default();
    let question = Question::Permission(AskPermission {
        app_id: "browser".into(),
        app_name: "app.browser".into(),
        permission: Permission::LocalNetwork,
        reason,
    });
    d.ask(1, question, 0);
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    let look = Look::new(lang, ThemeKind::Light);
    let mut view = build(&d, 0, look, &tr).unwrap().unwrap();
    let (mut targets, mut said) = (Vec::new(), String::new());
    for n in view.ui.a11y_tree() {
        targets.extend(view.target(n.id).cloned());
        if let Some(l) = n.name {
            said = format!("{said}{}\n", l.resolve(&tr));
        }
    }
    (targets, said)
}

#[test]
fn an_address_at_home_can_be_opened_this_time_only() {
    let site = "192.168.0.1".to_owned();
    let reason = Text::key(REASON_LOCAL_SITE).with(TextArg::Verbatim(site));
    for (lang, says) in [
        (Lang::Ar, "في شبكتك المنزلية"),
        (Lang::De, "in deinem Heimnetz öffnen"),
        (Lang::En, "in your home network"),
    ] {
        let (targets, said) = shown(Some(reason.clone()), lang);
        for answer in [Target::Deny, Target::AllowOnce, Target::AllowAlways] {
            assert!(targets.contains(&answer), "{lang:?}: {targets:?}");
        }
        assert!(said.contains("192.168.0.1"), "{lang:?}: {said}");
        assert!(said.contains(says), "{lang:?}: {said}");
        assert!(!said.contains("local_site"), "{lang:?}: a key: {said}");
    }
}

/// Gegenprobe: the right of an app to the home network is kept or not, nothing in between.
#[test]
fn the_right_of_an_app_keeps_its_two_answers() {
    let (targets, _) = shown(None, Lang::En);
    assert!(!targets.contains(&Target::AllowOnce), "{targets:?}");
}
