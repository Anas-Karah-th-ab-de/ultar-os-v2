//! The buttons of a notification in the phone's quick settings (board *CompactUpdateNotice*,
//! OFFEN-PLAN 2.14): the app's actions as buttons under the text, the first one standing out;
//! a tap runs the action through the notification service (`notify.invoke`) and the
//! notification goes. A notification without actions has no buttons (counter-check).

mod common;

use common::*;
use ultar_bus::messages::notify::OPEN_APP;
use ultar_mobile::click::Click;
use ultar_mobile::model::{Note, WinAction, Window};
use ultar_mobile::Effect;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

fn button(id: u64, action: &str) -> Click {
    Click::NoteAction(id, action.to_owned())
}

fn with_update_note() -> ultar_mobile::MobileApp {
    let mut m = sample(false);
    m.notes.insert(
        0,
        Note {
            id: 9,
            app: "org.ultar.store".into(),
            sender: "app.store".into(),
            title: "تحديث «الوسائط» جاهز".into(),
            body: "الإصدار 1.4.2 · 38 MB".into(),
            time: "16:40".into(),
            actions: vec![
                ("update".into(), "تحديث".into()),
                ("later".into(), "لاحقاً".into()),
            ],
        },
    );
    app(Lang::Ar, ThemeKind::Dark, m)
}

fn names(a: &mut ultar_mobile::MobileApp) -> Vec<String> {
    let tr = a.ui().translator().clone();
    a.ui()
        .a11y_tree()
        .iter()
        .map(|n| n.describe(&tr).replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn a_notification_shows_its_buttons_named_with_its_title() {
    let mut a = with_update_note();
    tap(&mut a, &Click::Status);
    assert!(a.built().node(&button(9, "update")).is_some());
    assert!(a.built().node(&button(9, "later")).is_some());
    let all = names(&mut a).join("\n");
    assert!(all.contains("تحديث «الوسائط» جاهز: تحديث"), "{all}");
    assert!(all.contains("تحديث «الوسائط» جاهز: لاحقاً"), "{all}");
    // counter-check: the sample's notifications have no actions, so no buttons
    let pressable = |(_, click): &(_, Click)| matches!(click, Click::NoteAction(id, _) if *id != 9);
    assert!(!a.built().clicks.iter().any(pressable));
}

/// "Open" (`notify::OPEN_APP`, a notification of an Android app): the app's window comes to
/// the front, and an app without one is started – the launcher lets a held app go on by both.
#[test]
fn the_open_button_opens_the_app_and_tells_its_sender() {
    const CHAT: &str = "foreign.apk-chat";
    let press = |windows: Vec<Window>| {
        let mut m = sample(false);
        m.windows = windows;
        m.notes.insert(
            0,
            Note {
                id: 9,
                app: CHAT.into(),
                sender: "app.foreign.apk-chat".into(),
                title: "رسالة".into(),
                body: "مرحبا".into(),
                time: "16:40".into(),
                actions: vec![(OPEN_APP.into(), "فتح".into())],
            },
        );
        let mut a = app(Lang::Ar, ThemeKind::Dark, m);
        tap(&mut a, &Click::Status);
        let effects = tap(&mut a, &button(9, OPEN_APP));
        assert!(a.model.notes.iter().all(|n| n.id != 9));
        effects
    };
    let told = Effect::Invoke(9, OPEN_APP.into(), "app.foreign.apk-chat".into());
    let start = Effect::Launch(CHAT.into());
    assert_eq!(press(Vec::new()), vec![told.clone(), start]);
    let put_away = Window {
        id: 5,
        app: CHAT.into(),
        title: "رسائل".into(),
        minimized: true,
        focused: false,
        waiting: false,
    };
    let front = Effect::Window(5, WinAction::Activate);
    assert_eq!(press(vec![put_away]), vec![told, front]);
}

#[test]
fn note_action_runs_the_action_and_the_notification_goes() {
    let mut a = with_update_note();
    tap(&mut a, &Click::Status);
    let effects = tap(&mut a, &button(9, "later"));
    let told = |action: &str| vec![Effect::Invoke(9, action.into(), "app.store".into())];
    assert_eq!(effects, told("later"));
    assert!(a.model.notes.iter().all(|n| n.id != 9));
    assert!(a.built().node(&button(9, "update")).is_none());
    // the other notifications stay
    assert_eq!(a.model.notes.len(), 2);
    let mut a = with_update_note();
    tap(&mut a, &Click::Status);
    assert_eq!(tap(&mut a, &button(9, "update")), told("update"));
}
