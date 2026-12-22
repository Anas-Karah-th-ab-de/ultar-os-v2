//! The buttons of a notification in the phone's quick settings (board *CompactUpdateNotice*,
//! OFFEN-PLAN 2.14): the app's actions as buttons under the text, the first one standing out;
//! a tap runs the action through the notification service (`notify.invoke`) and the
//! notification goes. A notification without actions has no buttons (counter-check).

mod common;

use common::*;
use ultar_mobile::click::Click;
use ultar_mobile::model::Note;
use ultar_mobile::Effect;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

fn with_update_note() -> ultar_mobile::MobileApp {
    let mut m = sample(false);
    m.notes.insert(
        0,
        Note {
            id: 9,
            app: "org.ultar.store".into(),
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
    assert!(a.built().node(&Click::NoteAction(9, 0)).is_some());
    assert!(a.built().node(&Click::NoteAction(9, 1)).is_some());
    let all = names(&mut a).join("\n");
    assert!(all.contains("تحديث «الوسائط» جاهز: تحديث"), "{all}");
    assert!(all.contains("تحديث «الوسائط» جاهز: لاحقاً"), "{all}");
    // counter-check: the sample's notifications have no actions, so no buttons
    assert!(a.built().node(&Click::NoteAction(1, 0)).is_none());
    assert!(a.built().node(&Click::NoteAction(2, 0)).is_none());
}

#[test]
fn note_action_runs_the_action_and_the_notification_goes() {
    let mut a = with_update_note();
    tap(&mut a, &Click::Status);
    let effects = tap(&mut a, &Click::NoteAction(9, 1));
    assert_eq!(effects, vec![Effect::Invoke(9, "later".into())]);
    assert!(a.model.notes.iter().all(|n| n.id != 9));
    assert!(a.built().node(&Click::NoteAction(9, 0)).is_none());
    // the other notifications stay
    assert_eq!(a.model.notes.len(), 2);
    let mut a = with_update_note();
    tap(&mut a, &Click::Status);
    assert_eq!(
        tap(&mut a, &Click::NoteAction(9, 0)),
        vec![Effect::Invoke(9, "update".into())]
    );
}
