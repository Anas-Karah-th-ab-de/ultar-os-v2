//! The system dialog of the remote view (`sysdialog.handoff` with the stage `RemoteView`):
//! its own words in Arabic, English and German ("<device> wants to see and control this
//! screen", Allow / Deny), what the other device may see (the whole screen or one window),
//! its own buttons, and the answer of the person.

mod common;

use common::render;
use common::shots::{blank_of, check, over, VARIANTS};
use ultar_bus::messages::mesh::{DeviceKind, Stage};
use ultar_bus::messages::mesh_dialog::{AskHandoff, HandoffDecision};
use ultar_desktop::dialog::{self, Answer, DialogEffect, Dialogs, Question, ShareWindow};
use ultar_desktop::view::{Look, Target, View};
use ultar_i18n::{Arg, Lang};
use ultar_ui::audit;
use ultar_ui::event::{ActionKind, Event, Key, Modifiers};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Label;

/// "Yes" or "no" to an offer of another device.
fn offer_answer(accept: bool) -> Answer {
    Answer::Handoff(HandoffDecision::plain(accept))
}

fn question() -> Question {
    Question::Handoff(AskHandoff {
        from_name: "Laptop".into(),
        from_kind: DeviceKind::Desktop,
        title: String::new(),
        app: String::new(),
        size: None,
        stage: Stage::RemoteView,
    })
}

#[test]
fn the_dialog_names_the_device_and_has_allow_and_deny_in_every_language() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let tr = ultar_desktop::i18n::translator(lang).unwrap();
        let mut d = Dialogs::default();
        d.ask(1, question(), 0);
        let look = Look::new(lang, ThemeKind::Dark);
        let mut v = dialog::view::build(&d, 0, look, &tr).unwrap().unwrap();
        let names: Vec<Label> =
            v.ui.a11y_tree()
                .into_iter()
                .filter(|n| n.focusable)
                .filter_map(|n| n.name)
                .collect();
        assert!(
            names.contains(&Label::key("dialog.view.accept")),
            "{lang:?}"
        );
        assert!(
            names.contains(&Label::key("dialog.view.decline")),
            "{lang:?}"
        );
        assert!(
            !names.contains(&Label::key("dialog.handoff.accept")),
            "{lang:?}"
        );
        let title = tr.t_args("dialog.view.title", &[("name", Arg::Str("Laptop"))]);
        assert!(
            title.contains("Laptop") && !title.contains("dialog.view"),
            "{lang:?}: {title}"
        );
    }
    let tr = ultar_desktop::i18n::translator(Lang::De).unwrap();
    let de = tr.t_args("dialog.view.title", &[("name", Arg::Str("Laptop"))]);
    assert_eq!(de, "Laptop möchte diesen Bildschirm sehen und steuern");
    let tr = ultar_desktop::i18n::translator(Lang::En).unwrap();
    assert_eq!(tr.t("dialog.view.accept"), "Allow");
    assert_eq!(tr.t("dialog.view.decline"), "Deny");
}

#[test]
fn only_a_yes_of_the_person_allows_it() {
    let mut d = Dialogs::default();
    d.ask(1, question(), 0);
    assert_eq!(
        d.answer(offer_answer(true)),
        vec![DialogEffect::Reply(1, offer_answer(true))]
    );
    d.ask(2, question(), 0);
    assert_eq!(
        d.dismiss(),
        vec![DialogEffect::Reply(2, offer_answer(false))]
    );
}

fn window(id: u32, app: &str, title: &str) -> ShareWindow {
    ShareWindow {
        id,
        app: app.into(),
        title: title.into(),
    }
}

/// The question with these windows of the device, the front one first.
fn asked(windows: Vec<ShareWindow>) -> Dialogs {
    let mut d = Dialogs::default();
    d.ask(1, question(), 0);
    d.share.offer(windows);
    d
}

fn built(d: &Dialogs, lang: Lang, theme: ThemeKind) -> View {
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    let look = Look::new(lang, theme);
    dialog::view::build(d, 0, look, &tr).unwrap().unwrap()
}

fn three() -> Vec<ShareWindow> {
    vec![
        window(7, "org.ultar.editor", "Einkaufsliste.txt"),
        window(9, "org.ultar.files", ""),
        window(4, "org.ultar.web", "Ultar OS"),
    ]
}

/// The whole screen stands first and is chosen; the windows follow, the front one first, each
/// with its app; one without a title goes by its app. The arrow keys choose, and the answer
/// carries the chosen window.
#[test]
fn the_person_chooses_the_whole_screen_or_one_window() {
    let mut d = asked(three());
    let mut v = built(&d, Lang::En, ThemeKind::Dark);
    let (_, drawn) = audit::record(|| {
        let size = v.ui.size();
        render(&mut v, size)
    });
    // (a name is data: it stands between direction marks)
    let plain = |t: &str| t.trim_matches(['\u{2068}', '\u{2069}']).to_owned();
    let texts: Vec<String> = drawn.texts.iter().map(|t| plain(&t.text)).collect();
    let at = |what: &str| texts.iter().position(|t| t == what);
    let order = ["Whole screen", "Einkaufsliste.txt", "Files", "Ultar OS"].map(at);
    assert!(order.iter().all(Option::is_some), "{texts:?}");
    assert!(order.is_sorted(), "{texts:?}");
    let group = v.node(&Target::ShareWhat).unwrap();
    v.ui.focus(group).unwrap();
    let down = Event::Key {
        key: Key::ArrowDown,
        modifiers: Modifiers::default(),
    };
    for (step, window) in [Some(7), Some(9), Some(4)].into_iter().enumerate() {
        let actions = v.ui.handle(down).actions;
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].node, group);
        assert_eq!(actions[0].kind, ActionKind::Selected(step + 1));
        d.share.choose(step + 1);
        let answer = HandoffDecision {
            window,
            ..HandoffDecision::plain(true)
        };
        assert_eq!(d.accept_offer(), Answer::Handoff(answer));
    }
}

/// Five windows with long titles fit the dialog in every language, and Allow and Deny stand
/// inside it.
#[test]
fn many_windows_with_long_titles_fit_the_dialog() {
    let long = "Protokoll der Besprechung vom Dienstag über die Lieferung der neuen Geräte.docx";
    let many = || (1..=9).map(|id| window(id, "org.ultar.doc", long));
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let mut v = built(&asked(many().collect()), lang, ThemeKind::Light);
        let size = v.ui.size();
        assert!(size.h <= 720.0, "{lang:?}: {size:?} on a screen of 768");
        let (_, drawn) = audit::record(|| render(&mut v, size));
        let problems = audit::problems(&drawn);
        assert!(problems.is_empty(), "{lang:?}: {problems:?}");
        for button in [Target::AllowOnce, Target::Deny] {
            let r = v.ui.rect(v.node(&button).unwrap()).unwrap();
            assert!(r.x >= 0.0 && r.right() <= size.w, "{lang:?}: {button:?}");
            assert!(r.y + r.h <= size.h, "{lang:?}: {button:?}");
        }
    }
}

#[test]
fn the_dialog_looks_as_designed() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        let mut d = asked(three());
        d.share.choose(1);
        let mut v = built(&d, lang, theme);
        let size = v.ui.size();
        let mut img = blank_of(theme, size);
        over(&mut img, &mut v, size, (0, 0));
        check("dialog-view", lang, theme, &img, &mut problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
