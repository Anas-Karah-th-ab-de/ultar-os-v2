//! The phone's own settings behind the gear (OFFEN-PLAN 11.11): real pointer and key input on
//! the built tree; the effect checked on what the call service was asked and on the tree.

mod common;

use common::*;
use ultar_bus::messages::call::{Block, PhonePrefs, QuietCalls, RingTest, RingTone, SetPrefs};
use ultar_phone::model::{Dialog, Page};
use ultar_phone::{Click, Request};
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

fn key(a: &mut App, key: Key) {
    a.handle(Event::Key {
        key,
        modifiers: Modifiers::NONE,
    })
    .unwrap();
}

/// The phone with its settings open; the call service keeps `blocked`.
fn settings(blocked: &[&str]) -> App {
    let mut a = app(ready());
    a.port().blocked = blocked.iter().map(|n| n.to_string()).collect();
    click_action(&mut a, "phone.settings");
    assert!(matches!(a.model().dialog, Some(Dialog::Ring(_))));
    a
}

/// Opens the select of `click` and chooses the option after the chosen one.
fn choose_next(a: &mut App, click: Click) {
    let n = node_of(a, click);
    common::click(a, n);
    assert!(a.ui().is_open(n), "{click:?} opens its list");
    key(a, Key::ArrowDown);
    key(a, Key::Enter);
}

fn set_prefs(a: &mut App) -> Vec<PhonePrefs> {
    a.port()
        .sent
        .iter()
        .filter_map(|r| match r {
            Request::SetPrefs(SetPrefs { prefs }) => Some(*prefs),
            _ => None,
        })
        .collect()
}

#[test]
fn the_ringtone_is_chosen_and_heard_at_once() {
    let mut a = settings(&[]);
    choose_next(&mut a, Click::RingTone);
    let soft = PhonePrefs {
        tone: RingTone::Soft,
        ..PhonePrefs::default()
    };
    assert_eq!(set_prefs(&mut a), vec![soft]);
    assert_eq!(a.port().prefs, soft);
    let test = node_of(&a, Click::RingTest);
    click(&mut a, test);
    assert_eq!(
        a.port().sent.last(),
        Some(&Request::RingTest(RingTest {
            tone: RingTone::Soft
        }))
    );
    // silent: nothing to hear, the button is off
    key(&mut a, Key::Escape);
    assert!(a.model().dialog.is_none());
    a.port().prefs.tone = RingTone::Silent;
    click_action(&mut a, "phone.settings");
    let test = node_of(&a, Click::RingTest);
    assert!(a.ui().is_disabled(test));
}

#[test]
fn do_not_disturb_exceptions_and_other_devices_are_kept() {
    let mut a = settings(&[]);
    choose_next(&mut a, Click::RingQuiet);
    let everyone = PhonePrefs {
        quiet: QuietCalls::Everyone,
        ..PhonePrefs::default()
    };
    assert_eq!(a.port().prefs, everyone);
    let switch = node_of(&a, Click::RingOthers);
    click(&mut a, switch);
    assert_eq!(
        a.port().prefs,
        PhonePrefs {
            other_devices: false,
            ..everyone
        }
    );
    assert_eq!(set_prefs(&mut a).len(), 2);
}

#[test]
fn the_vibration_switch_shows_only_with_a_motor_and_is_kept() {
    let mut a = settings(&[]);
    assert!(!has(&a, Click::RingVibrate), "no motor: no switch");
    key(&mut a, Key::Escape);
    a.port().can_vibrate = true;
    click_action(&mut a, "phone.settings");
    let switch = node_of(&a, Click::RingVibrate);
    click(&mut a, switch);
    assert_eq!(
        a.port().prefs,
        PhonePrefs {
            vibrate: false,
            ..PhonePrefs::default()
        }
    );
    let switch = node_of(&a, Click::RingVibrate);
    click(&mut a, switch);
    assert_eq!(a.port().prefs, PhonePrefs::default());
    assert_eq!(set_prefs(&mut a).len(), 2);
}

#[test]
fn a_blocked_number_is_set_free_and_another_one_blocked() {
    let mut a = settings(&["0933111222", "+96311555"]);
    let names = names(&mut a);
    assert!(names.iter().any(|n| n.contains("0933111222")), "{names:?}");
    let free = node_of(&a, Click::Unblock(0));
    click(&mut a, free);
    assert!(a.port().sent.contains(&Request::Block(Block {
        number: "0933111222".into(),
        on: false,
    })));
    // the list comes again from the call service
    assert!(!has(&a, Click::Unblock(1)));
    assert!(has(&a, Click::Unblock(0)));
    // "Block" is off until a number is typed
    let add = node_of(&a, Click::BlockAdd);
    assert!(a.ui().is_disabled(add));
    type_into(&mut a, Click::BlockNumber, "0944 555");
    let add = node_of(&a, Click::BlockAdd);
    assert!(!a.ui().is_disabled(add));
    click(&mut a, add);
    assert!(a.port().sent.contains(&Request::Block(Block {
        number: "0944 555".into(),
        on: true,
    })));
    assert!(has(&a, Click::Unblock(1)));
    let Some(Dialog::Ring(r)) = &a.model().dialog else {
        panic!("the dialog stays open");
    };
    assert!(r.typed.is_empty());
}

#[test]
fn a_refused_change_shows_why_and_what_is_kept() {
    let mut a = settings(&[]);
    a.port().fail_next = Some(sent_error());
    choose_next(&mut a, Click::RingTone);
    assert!(a.toast_key().is_some());
    let Some(Dialog::Ring(r)) = &a.model().dialog else {
        panic!("the dialog stays open");
    };
    assert_eq!(r.prefs, PhonePrefs::default());
}

#[test]
fn without_the_call_service_the_gear_says_so() {
    let mut a = app(ready());
    a.port().ring_down = true;
    click_action(&mut a, "phone.settings");
    assert!(a.model().dialog.is_none());
    assert_eq!(a.toast_key(), Some("phone.error.service"));
}

#[test]
fn the_dialog_fits_a_phone_in_every_language() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let mut a = app_with(lang, ThemeKind::Light, PHONE, ready());
        a.port().blocked = (0..6).map(|i| format!("09331112{i:02}")).collect();
        // on a phone the gear is on the history page
        let tabs = a.built().page.expect("page tabs");
        a.ui().focus(tabs).unwrap();
        key(
            &mut a,
            if lang == Lang::Ar {
                Key::ArrowLeft
            } else {
                Key::ArrowRight
            },
        );
        assert_eq!(a.model().page, Page::Log);
        click_action(&mut a, "phone.settings");
        a.ui().layout();
        for text in names(&mut a) {
            assert!(!text.contains("phone."), "{lang:?}: untranslated {text}");
        }
        if let Ok(dir) = std::env::var("ULTAR_PHONE_OUT") {
            use ultar_ui::snapshot::{render, Image};
            let png = Image::from_canvas(&render(a.ui()).unwrap()).encode_png();
            let path = std::path::Path::new(&dir).join(format!("settings-phone-{lang:?}.png"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(path, png.unwrap()).unwrap();
        }
        let root = a.ui().root();
        let screen = a.ui().rect(root).unwrap();
        for click in [Click::RingTone, Click::BlockAdd, Click::CloseDialog] {
            let n = node_of(&a, click);
            let r = a.ui().rect(n).unwrap();
            assert!(
                r.x >= screen.x && r.right() <= screen.right() + 0.5,
                "{lang:?} {click:?} {r:?}"
            );
            assert!(
                r.bottom() <= screen.bottom() + 0.5,
                "{lang:?} {click:?} {r:?}"
            );
        }
    }
}
