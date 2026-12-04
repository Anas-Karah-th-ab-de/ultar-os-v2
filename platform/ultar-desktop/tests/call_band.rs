//! The incoming-call band of the system dialog service (`Role::CallScreen`): who calls,
//! "Answer" and "Decline" in Arabic, English and German, inside the band the compositor
//! gives while locked (30 % of the screen) and on the whole screen while unlocked.

use ultar_bus::messages::call::{
    Answer, CallInfo, CallState, Decline, Direction, Media, Others, Phase, Way,
};
use ultar_desktop::dialog::call::{build, CallAction, CallBand, FIRST_SIZE};
use ultar_desktop::view::{Look, Target, View};
use ultar_i18n::Lang;
use ultar_ui::geom::{Rect, Size};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Label;

fn ringing(name: Option<&str>, phase: Phase) -> CallState {
    let call = CallInfo {
        id: 9,
        way: Way::Cellular(1),
        direction: Direction::Incoming,
        number: "+963 944 000 111".into(),
        name: name.map(str::to_owned),
        phase,
        media: Media::default(),
        encrypted: false,
        active_since_ms: None,
        safety: None,
        key_changed: false,
    };
    CallState {
        calls: vec![call],
        ..CallState::default()
    }
}

fn band(name: Option<&str>, phase: Phase) -> CallBand {
    let mut band = CallBand::default();
    band.set(&ringing(name, phase));
    band
}

fn view(band: &CallBand, lang: Lang, size: Size) -> View {
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    let look = Look::new(lang, ThemeKind::Dark);
    let mut v = build(band.ring().unwrap(), size, look, &tr).unwrap();
    v.ui.layout();
    v
}

fn rect(v: &View, target: &Target) -> Rect {
    v.ui.rect(v.node(target).expect("the button")).unwrap()
}

fn names(v: &mut View) -> Vec<Label> {
    v.ui.a11y_tree()
        .into_iter()
        .filter_map(|n| n.name)
        .collect()
}

/// The bands of a 800 × 480, 800 × 600, 1280 × 800 and 1920 × 1080 screen and of a phone
/// held upright, then whole screens (unlocked).
const SIZES: [Size; 8] = [
    Size::new(800.0, 144.0),
    Size::new(800.0, 180.0),
    Size::new(1280.0, 240.0),
    Size::new(1920.0, 324.0),
    Size::new(360.0, 216.0),
    Size::new(1280.0, 800.0),
    Size::new(360.0, 720.0),
    FIRST_SIZE,
];

#[test]
fn the_band_names_the_caller_and_has_answer_and_decline_in_every_language() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let tr = ultar_desktop::i18n::translator(lang).unwrap();
        for key in [
            "dialog.call.incoming",
            "dialog.call.waiting",
            "dialog.call.unknown",
            "dialog.call.answer",
            "dialog.call.decline",
        ] {
            assert!(tr.catalog(lang).get(key).is_some(), "{key} in {lang:?}");
        }
        let mut v = view(&band(Some("Samer"), Phase::Ringing), lang, FIRST_SIZE);
        let shown = names(&mut v);
        for label in [
            Label::key("dialog.call.incoming"),
            Label::data("Samer"),
            Label::key("dialog.call.answer"),
            Label::key("dialog.call.decline"),
        ] {
            assert!(shown.contains(&label), "{lang:?}: {label:?}");
        }
        assert!(!shown.contains(&Label::key("dialog.call.waiting")));
        // No name: the number; a call while talking says so.
        let mut v = view(&band(None, Phase::Waiting), lang, FIRST_SIZE);
        let shown = names(&mut v);
        assert!(shown.contains(&Label::data("+963 944 000 111")), "{lang:?}");
        assert!(shown.contains(&Label::key("dialog.call.waiting")));
    }
    let de = ultar_desktop::i18n::translator(Lang::De).unwrap();
    assert_eq!(de.t("dialog.call.answer"), "Annehmen");
    assert_eq!(de.t("dialog.call.decline"), "Ablehnen");
    assert_eq!(de.t("dialog.call.incoming"), "Eingehender Anruf");
    let en = ultar_desktop::i18n::translator(Lang::En).unwrap();
    assert_eq!(en.t("dialog.call.answer"), "Answer");
    assert_eq!(en.t("dialog.call.decline"), "Decline");
}

#[test]
fn a_caller_without_name_and_number_is_an_unknown_caller() {
    let mut state = ringing(None, Phase::Ringing);
    state.calls[0].number.clear();
    let mut band = CallBand::default();
    band.set(&state);
    let mut v = view(&band, Lang::En, FIRST_SIZE);
    assert!(names(&mut v).contains(&Label::key("dialog.call.unknown")));
}

#[test]
fn both_buttons_lie_inside_every_band_and_screen() {
    let long = "عبد الرحمن عبد اللطيف الحسيني القرشي";
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        for size in SIZES {
            for name in [Some("Samer"), Some(long), None] {
                let v = view(&band(name, Phase::Ringing), lang, size);
                let answer = rect(&v, &Target::CallAnswer);
                let decline = rect(&v, &Target::CallDecline);
                for r in [answer, decline] {
                    assert!(
                        r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= size.w && r.y + r.h <= size.h,
                        "{lang:?} {size:?} {name:?}: {r:?} outside"
                    );
                    assert!(r.w > 0.0 && r.h > 0.0, "{lang:?} {size:?}: empty button");
                }
                let apart = answer.x + answer.w <= decline.x || decline.x + decline.w <= answer.x;
                assert!(apart, "{lang:?} {size:?} {name:?}: the buttons overlap");
            }
        }
    }
}

#[test]
fn answer_and_decline_ask_the_call_service_for_the_call_that_rings() {
    let mut b = band(Some("Samer"), Phase::Ringing);
    let answer = Answer {
        id: 9,
        others: Others::Hold,
    };
    assert_eq!(
        b.press(&Target::CallAnswer),
        Some(CallAction::Answer(answer))
    );
    assert!(b.ring().is_none(), "the band goes with the press");
    let mut b = band(Some("Samer"), Phase::Ringing);
    assert_eq!(
        b.press(&Target::CallDecline),
        Some(CallAction::Decline(Decline { id: 9 }))
    );
    // Answered elsewhere (the phone app, a headset): the band goes without a press.
    let mut b = band(Some("Samer"), Phase::Ringing);
    assert!(b.set(&ringing(Some("Samer"), Phase::Active)));
    assert!(b.ring().is_none());
    assert_eq!(b.press(&Target::CallAnswer), None);
}

#[test]
fn a_low_band_puts_the_caller_and_the_buttons_in_one_row() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let b = band(Some("Samer"), Phase::Ringing);
        // Room enough: the buttons below the caller, both in the middle.
        let size = Size::new(1280.0, 800.0);
        let answer = rect(&view(&b, lang, size), &Target::CallAnswer);
        assert!(
            answer.y > size.h / 2.0,
            "{lang:?}: {answer:?} below the name"
        );
        // A band too low for that: one row, the buttons at the band's middle height.
        let size = Size::new(800.0, 96.0);
        let v = view(&b, lang, size);
        for target in [Target::CallAnswer, Target::CallDecline] {
            let r = rect(&v, &target);
            let middle = r.y + r.h / 2.0;
            assert!((middle - size.h / 2.0).abs() <= 1.0, "{lang:?}: {r:?}");
            assert!(r.y >= 0.0 && r.y + r.h <= size.h, "{lang:?}: {r:?} outside");
        }
    }
}

/// The shipped bus policy: the dialog service follows the calls and may answer or decline
/// one - nothing else of the call service.
#[test]
fn the_bus_policy_lets_the_dialog_service_answer_and_decline_only() {
    use ultar_bus::{Identity, Pattern, Policy};
    let text = include_str!("../../../rootfs/etc/ultar/bus-policy.toml");
    let policy = Policy::from_toml_str(text).unwrap();
    let who = Identity::new("system.sysdialog").unwrap();
    assert!(policy.may_subscribe(&who, &Pattern::parse("call.state").unwrap()));
    for method in ["answer", "decline"] {
        assert!(policy.may_call(&who, "call", method), "call.{method}");
    }
    for method in [
        "dial",
        "emergency",
        "hangup",
        "hold",
        "mute",
        "output",
        "dtmf",
        "video",
        "share",
    ] {
        assert!(!policy.may_call(&who, "call", method), "call.{method}");
    }
    assert!(!policy.may_subscribe(&who, &Pattern::parse("call.picture").unwrap()));
}
