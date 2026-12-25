//! `sysdialog.consent`: an ordinary step of the helper is allowed or denied without a password.
//! The dialog names the action and why it is asked, "Deny" has the focus, there is no field for
//! a password. With `ULTAR_CONSENT_OUT` set, each language is written there as a picture.

use ultar_bus::messages::sysdialog::{ActionSubject, AskConsent};
use ultar_bus::Text;
use ultar_desktop::dialog::view::{build, frame_title};
use ultar_desktop::dialog::{Dialogs, Question};
use ultar_desktop::view::{Look, Target};
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;

fn ask() -> Dialogs {
    let mut d = Dialogs::default();
    let question = Question::Consent(AskConsent {
        app_id: "org.ultar.helper".into(),
        app_name: "helper".into(),
        subject: ActionSubject::new("open_app", &[("app", "editor")]),
        why: Some(Text::key("agent.confirm.data")),
    });
    d.ask(1, question, 0);
    d
}

fn seen(lang: Lang) -> (Vec<Target>, Vec<String>, bool) {
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    let d = ask();
    assert!(!frame_title(&d, &tr).is_empty());
    let look = Look::new(lang, ThemeKind::Light);
    let mut view = build(&d, 0, look, &tr).unwrap().unwrap();
    if let Some(dir) = std::env::var_os("ULTAR_CONSENT_OUT") {
        let canvas = ultar_ui::snapshot::render(&mut view.ui).unwrap();
        let picture = ultar_ui::snapshot::Image::from_canvas(&canvas);
        let file = std::path::Path::new(&dir).join(format!("consent-{lang}.png"));
        std::fs::write(file, picture.encode_png().unwrap()).unwrap();
    }
    let tree = view.ui.a11y_tree();
    let known = tree.iter().filter_map(|n| view.target(n.id).cloned());
    let targets: Vec<Target> = known.collect();
    let names = tree.iter().filter_map(|n| n.name.as_ref());
    // (names inside a sentence stand between marks of their own direction)
    let plain = |l: String| l.replace(['\u{2068}', '\u{2069}'], "");
    let names = names
        .map(|l| plain(l.resolve(&tr).into_owned()))
        .collect();
    let deny = view.node(&Target::Deny);
    (targets, names, deny.is_some() && view.ui.focused() == deny)
}

#[test]
fn an_ordinary_step_is_allowed_or_denied_without_a_password() {
    for (lang, action, why, allow) in [
        (Lang::En, "open the app editor", "text from other", "Allow"),
        (Lang::De, "Die App editor öffnen", "Texte aus anderen", "Erlauben"),
        (Lang::Ar, "editor", "نصوصًا من مصدر آخر", "السماح"),
    ] {
        let (targets, names, deny_first) = seen(lang);
        assert_eq!(targets, [Target::Deny, Target::AllowOnce], "{lang}");
        assert!(deny_first, "{lang}: Enter alone allows nothing");
        let says = |text: &str| {
            let text = text.to_lowercase();
            names.iter().any(|n| n.to_lowercase().contains(&text))
        };
        assert!(says(action) && says(why) && says(allow), "{lang}: {names:?}");
        assert!(!names.iter().any(|n| n.contains("agent.")), "{names:?}");
    }
}
