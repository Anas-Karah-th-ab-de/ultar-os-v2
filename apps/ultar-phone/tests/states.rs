//! Every state of the phone (DESKTOP-SPEC §12.2 "Zustände" and the task list): the ways'
//! availability, failed / busy / ended / missed calls, mute, speaker, hold, keypad, second call.

mod common;

use common::*;
use ultar_bus::messages::call::{Cellular, End, Failure, Output, Phase, Ultar, Way};
use ultar_phone::Screen;

fn shown(a: &mut App, needle: &str) -> bool {
    names(a).iter().any(|n| n.contains(needle))
}

#[test]
fn mobile_network_states_show_a_notice_and_allow_emergency_calls_only() {
    for (state, text) in [
        (Cellular::NoSim, "لا توجد شريحة SIM"),
        (Cellular::NoNetwork, "لا توجد شبكة"),
        (Cellular::Airplane, "وضع الطيران مفعّل"),
        (Cellular::EmergencyOnly, "مكالمات الطوارئ فقط"),
    ] {
        let mut st = ready();
        st.lines.cellular = state;
        st.lines.ultar = Ultar::SignedOut;
        let mut a = app(st);
        assert_eq!(a.model().current_way(), Way::Cellular(1));
        assert!(shown(&mut a, text), "{state:?}: {:?}", names(&mut a));
        for k in ['1', '1', '2'] {
            let d = digit(&a, k);
            click(&mut a, d);
        }
        assert!(
            !{
                let n = node(&a, "phone.call");
                a.ui().is_disabled(n)
            },
            "112 works in {state:?}"
        );
        click_backspace(&mut a);
        let d = digit(&a, '5');
        click(&mut a, d);
        assert!(
            {
                let n = node(&a, "phone.call");
                a.ui().is_disabled(n)
            },
            "115 does not in {state:?}"
        );
    }
}

#[test]
fn no_modem_makes_the_mobile_network_unavailable() {
    let mut st = ready();
    st.lines.cellular = Cellular::NoModem;
    st.lines.sims.clear();
    let mut a = app(st);
    assert!(shown(&mut a, "هذا الجهاز بلا مودم"), "{:?}", names(&mut a));
}

#[test]
fn ultar_signed_out_and_offline() {
    for (state, text) in [
        (Ultar::Offline, "خادم Ultar غير متاح"),
        (Ultar::SignedOut, "سجّل الدخول"),
    ] {
        let mut st = ready();
        st.lines.ultar = state;
        st.lines.own_number = None;
        st.lines.sims.clear();
        st.lines.cellular = Cellular::NoSim;
        let mut a = app(st);
        assert_eq!(a.model().current_way(), Way::Ultar);
        assert!(shown(&mut a, text), "{state:?}");
        assert!(
            super_none(&a, "account.copy"),
            "no own number, no copy button"
        );
    }
}

fn super_none(a: &App, action: &str) -> bool {
    nodes(a, action).is_empty()
}

#[test]
fn ended_busy_failed_and_missed_calls_are_announced_with_call_again() {
    for (end, text) in [
        (End::Local, "انتهت المكالمة"),
        (End::Remote, "أنهى الطرف الآخر"),
        (End::Busy, "الخط مشغول"),
        (End::Missed, "مكالمة فائتة"),
        (End::Failed(Failure::NoNetwork), "تعذّر الاتصال: لا توجد شبكة"),
        (End::Failed(Failure::PeerOffline), "غير متصل"),
    ] {
        let mut st = ready();
        st.ended = Some(call(9, Phase::Ended(end), false));
        let mut a = app(st);
        assert!(shown(&mut a, text), "{end:?}: {:?}", names(&mut a));
        let again = a
            .clicks()
            .iter()
            .find(|(_, c)| *c == ultar_phone::Click::Again)
            .unwrap()
            .0;
        click(&mut a, again);
        assert!(
            matches!(a.port().sent.last(), Some(ultar_phone::Request::Dial(d)) if d.number == "UOS-4821-7730")
        );
    }
}

#[test]
fn dialing_alerting_held_show_their_phase() {
    for (phase, text) in [
        (Phase::Dialing, "جارٍ الاتصال"),
        (Phase::Alerting, "يرنّ"),
        (Phase::Held, "المكالمة معلّقة"),
    ] {
        let mut c = call(1, phase, false);
        c.active_since_ms = None;
        let mut a = app(with_calls(vec![c]));
        assert_eq!(a.model().screen(), Screen::InCall(1));
        assert!(shown(&mut a, text), "{phase:?}");
    }
}

#[test]
fn timer_counts_while_active() {
    let mut a = app(with_calls(vec![call(1, Phase::Active, false)]));
    assert!(shown(&mut a, "02:14"), "{:?}", names(&mut a));
    a.tick(203_000, NOW_S).unwrap();
    assert!(shown(&mut a, "02:17"));
}

#[test]
fn speaker_choice_marks_the_current_output() {
    let mut st = with_calls(vec![call(1, Phase::Active, false)]);
    st.audio.output = Output::Speaker;
    st.audio.muted = true;
    let mut a = app(st);
    click_action(&mut a, "phone.output");
    let tree = names(&mut a).join("|");
    assert!(tree.contains("مكبّر الصوت"), "{tree}");
    let mute = node(&a, "phone.mute");
    assert!(pressed(&mut a, mute));
}

#[test]
fn single_output_disables_the_output_button() {
    let mut st = with_calls(vec![call(1, Phase::Active, false)]);
    st.audio.outputs = vec![Output::Earpiece];
    let a = app(st);
    assert!(a.ui_ref_disabled(node(&a, "phone.output")));
}

trait Disabled {
    fn ui_ref_disabled(&self, id: ultar_ui::ui::NodeId) -> bool;
}
impl Disabled for App {
    fn ui_ref_disabled(&self, id: ultar_ui::ui::NodeId) -> bool {
        self.ui_ref().is_disabled(id)
    }
}

#[test]
fn second_incoming_call_and_held_call_banners() {
    let mut a = app(with_calls(vec![
        call(1, Phase::Active, false),
        call(2, Phase::Waiting, false),
    ]));
    assert!(shown(&mut a, "مكالمة واردة أخرى"));
    let mut a = app(with_calls(vec![
        call(1, Phase::Held, false),
        call(2, Phase::Active, false),
    ]));
    assert!(shown(&mut a, "معلّقة:"));
}

#[test]
fn incoming_cellular_call_is_not_called_encrypted() {
    let mut c = call(1, Phase::Ringing, false);
    c.way = Way::Cellular(2);
    c.encrypted = false;
    let mut a = app(with_calls(vec![c]));
    assert!(shown(&mut a, "عبر SIM"));
    assert!(!shown(&mut a, "مشفّرة من طرف إلى طرف"));
}

/// The incoming-call screen above the lock screen is the system dialog service's
/// (`Role::CallScreen`, security rule S-7): the app shows a ringing call in its own window
/// only and has no surface role but its window.
#[test]
fn a_ringing_call_is_shown_in_the_window_only() {
    let a = app(with_calls(vec![call(1, Phase::Ringing, false)]));
    assert_eq!(a.model().screen(), Screen::Incoming(1));
    let a = app(with_calls(vec![call(1, Phase::Active, false)]));
    assert_eq!(a.model().screen(), Screen::InCall(1));
    let window = include_str!("../src/window.rs");
    let code = window.split("#[cfg(test)]").next().unwrap_or_default();
    assert!(
        !code.contains("Role::CallScreen,") && !code.contains("Role::CallScreen)"),
        "the app asks for no call screen"
    );
}

/// Regression (real-input gate, "phone: no answer to Tab 1 … window frozen"): a rebuild of the
/// tree (a new `call.state`, the minute turning, the bus thread's first answer) right after a
/// Tab hid the focus ring (the toolkit forgot that the keyboard was in use when the tree was
/// built again) and took the focus away altogether when it stood on the scrolling dial pad;
/// the ring vanished before a frame showed it and the window looked as if the key had not
/// arrived. Wherever Tab puts the focus, it is still there, with its ring, after a rebuild.
#[test]
fn the_focus_survives_a_rebuild_wherever_tab_put_it() {
    use ultar_ui::event::{Event, Key, Modifiers};
    let state = ultar_bus::messages::call::CallState::default();
    for (w, h) in [
        (1280.0, 800.0),
        (800.0, 660.0),
        (800.0, 420.0),
        (480.0, 320.0),
    ] {
        for with_log in [true, false] {
            let size = ultar_ui::Size { w, h };
            let mut a = app_with(
                ultar_ui::Lang::Ar,
                ultar_ui::tokens::ThemeKind::Dark,
                size,
                state.clone(),
            );
            if !with_log {
                a.set_log(Vec::new()).unwrap();
            }
            for step in 0..60 {
                a.handle(Event::Key {
                    key: Key::Tab,
                    modifiers: Modifiers::default(),
                })
                .unwrap();
                let Some(before) = a.ui_ref().focused() else {
                    panic!("{w}x{h}: Tab {step} left nothing focused");
                };
                let at = a.ui_ref().rect(before).unwrap();
                assert!(
                    a.ui_ref().visual(before).focused,
                    "{w}x{h}: Tab {step}: no ring"
                );
                a.set_state(state.clone(), 1_000 + step).unwrap();
                let after = a.ui_ref().focused();
                let ring = after.is_some_and(|id| a.ui_ref().visual(id).focused);
                assert!(
                    ring,
                    "{w}x{h} log={with_log}: Tab {step}: the rebuild hid the focus ring"
                );
                let kept = after.and_then(|id| a.ui_ref().rect(id));
                assert_eq!(
                    kept,
                    Some(at),
                    "{w}x{h} log={with_log}: Tab {step}: focus at {at:?} lost by a rebuild"
                );
            }
        }
    }
}

/// A 32×24 JPEG of one colour.
fn jpeg() -> Vec<u8> {
    let rgb = [30u8, 140, 60].repeat(32 * 24);
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 90)
        .encode(&rgb, 32, 24, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    out
}

#[test]
fn the_other_sides_picture_shows_in_a_video_call_and_goes_with_it() {
    let mut a = app(with_calls(vec![call(7, Phase::Active, true)]));
    assert!(a.built().remote.is_none(), "no picture before one arrives");
    assert!(!a.set_picture(false, b"garbage").unwrap());
    assert!(a.set_picture(false, &jpeg()).unwrap());
    let node = a.built().remote.expect("picture node");
    assert_eq!(a.ui_ref().picture_size(node), Some((32, 24)));
    // the next picture goes into the same node, no new tree
    assert!(a.set_picture(false, &jpeg()).unwrap());
    assert_eq!(a.built().remote, Some(node));
    // the own camera's picture goes into the small own picture
    assert!(a.set_picture(true, &jpeg()).unwrap());
    let own = a.built().own.expect("own picture node");
    assert!(a.ui_ref().picture_size(own).is_some());
    assert!(a.built().remote.is_some(), "the other side's picture stays");
    // the call ends: the pictures go, and a late one is not shown on the dial pad
    a.set_state(ready(), 210_000).unwrap();
    assert!(a.built().remote.is_none() && a.built().own.is_none());
    assert!(!a.set_picture(false, &jpeg()).unwrap());
    assert_eq!(a.model().pictures, Default::default());
}

/// A call ends, or another one comes, between the press and the release: the click means the call
/// it was pressed for, and then the window shows how things are.
#[test]
fn a_held_button_means_the_call_it_was_pressed_for() {
    use ultar_phone::{Click, Request};
    use ultar_ui::event::{Event, PointerButton};
    let ended = |id: u32, number: &str| {
        let mut last = call(id, Phase::Ended(End::Busy), false);
        last.number = number.into();
        let mut state = ready();
        state.ended = Some(last);
        state
    };
    let mut a = app(ended(9, "UOS-4821-7730"));
    let again = node_of(&a, Click::Again);
    a.ui().layout();
    let pos = a.ui().rect(again).unwrap().center();
    let button = PointerButton::Primary;
    a.handle(Event::PointerDown { pos, button }).unwrap();
    a.set_state(ended(10, "UOS-2290-1184"), 200_100).unwrap();
    a.tick(200_200, NOW_S + 60).unwrap();
    a.handle(Event::PointerUp { pos, button }).unwrap();
    let dialed = |a: &mut App| match a.port().sent.last() {
        Some(Request::Dial(dial)) => dial.number.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(dialed(&mut a), "UOS-4821-7730");
    a.tick(200_300, NOW_S + 60).unwrap();
    let again = node_of(&a, Click::Again);
    click(&mut a, again);
    assert_eq!(dialed(&mut a), "UOS-2290-1184", "the news were kept");
    // a call that rings does not wait until a menu is closed
    let mut a = app(ready());
    let more = node_of(&a, Click::EntryMore(5));
    click(&mut a, more);
    assert!(a.ui().menu_owner().is_some());
    let rings = with_calls(vec![call(3, Phase::Ringing, false)]);
    a.set_state(rings, 200_100).unwrap();
    assert_eq!(a.model().screen(), Screen::Incoming(3));
    assert!(has(&a, Click::Accept(3)) && a.ui().menu_owner().is_none());
}
