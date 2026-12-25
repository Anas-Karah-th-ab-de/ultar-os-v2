//! Calls between the person's devices as the call service sees them: a real bus, the real
//! call service with a fake line and fake sound devices, and a stand-in for the local mesh
//! service that records what the call service asks of it and reports what a mesh would
//! (the two real services together are tested in `tools/calls-e2e`).

mod relay_rig;

use relay_rig::*;
use std::thread;
use std::time::Duration;
use ultar_bus::messages::call::{Answer, Hangup, Others, Phase, Way};
use ultar_bus::messages::mesh_calls::{CallIncoming, CallMeshMute, CallPhase, MeshCallState};
use ultar_call::fake::Command;
use ultar_call::mesh_tap::FRAME;

#[test]
fn a_ring_is_offered_only_to_devices_that_may_carry_it() {
    let r = rig("offer", true);
    r.takes(&["desk", "tablet"]);
    r.driver
        .publish(&state(vec![
            peer("desk", true, true, true),
            peer("tablet", true, true, true),
            peer("norights", true, true, false),
            peer("away", true, false, true),
            peer("stranger", false, true, true),
        ]))
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    ring_ultar(&r);
    until("two offers", || r.offers().len() == 2);
    thread::sleep(Duration::from_millis(100));
    let offers = r.offers();
    assert_eq!(
        offers,
        vec![
            ("desk".to_owned(), "Samer".to_owned()),
            ("tablet".to_owned(), "Samer".to_owned())
        ],
        "only what the phone shows, only to paired, reachable devices with the right"
    );
}

#[test]
fn nothing_is_offered_when_the_mesh_is_off_or_a_mobile_call_cannot_be_carried() {
    let r = rig("noconsent", false);
    r.takes(&["desk"]);
    let mut off = state(vec![peer("desk", true, true, true)]);
    off.enabled = false;
    r.driver.publish(&off).unwrap();
    thread::sleep(Duration::from_millis(100));
    let first = ring_ultar(&r);
    thread::sleep(Duration::from_millis(200));
    assert!(r.offers().is_empty(), "the mesh is off: nothing rings");
    r.app.call(&Hangup { id: first }, WAIT).unwrap();
    // Mesh on, but a mobile call without a modem voice tap would be a silent call.
    r.driver
        .publish(&state(vec![peer("desk", true, true, true)]))
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    r.line.ring(Way::Cellular(1), "0933", None);
    until("the mobile call rings", || r.calls().calls.len() == 1);
    thread::sleep(Duration::from_millis(200));
    assert!(
        r.offers().is_empty(),
        "no voice tap for the SIM: not offered"
    );
}

/// The microphone of the call goes to the tablet in order.
fn the_microphone_goes_to_the_tablet(r: &Rig, tablet_offer: u64) {
    for mark in 1..=4i16 {
        r.ultar.speak(vec![mark; FRAME]);
    }
    until("four frames sent", || r.sent().len() == 4);
    let sent = r.sent();
    assert!(sent
        .iter()
        .all(|(d, id, ..)| d == "tablet" && *id == tablet_offer));
    assert_eq!(
        sent.iter()
            .map(|(_, _, seq, v)| (*seq, *v))
            .collect::<Vec<_>>(),
        [(0, 1), (1, 2), (2, 3), (3, 4)]
    );
}

/// The tablet's voice (one frame lost, one late) plays in order into the call.
fn the_tablets_voice_plays_in_order(r: &Rig, tablet_offer: u64) {
    for (seq, mark) in [(0u64, 11i16), (1, 12), (3, 14), (4, 15), (5, 16), (6, 17)] {
        r.pcm(tablet_offer, seq, mark);
    }
    r.pcm(999, 0, 99); // another call's voice is not played
    until("the voice was heard", || {
        r.ultar
            .heard()
            .iter()
            .filter(|f| f.iter().any(|s| *s != 0))
            .count()
            >= 6
    });
    let heard: Vec<i16> = r
        .ultar
        .heard()
        .iter()
        .filter(|f| f[0] != 0)
        .map(|f| f[0])
        .collect();
    assert_eq!(heard[..2], [11, 12]);
    assert_eq!(
        heard[2], 6,
        "the lost frame repeats the last one at half volume"
    );
    assert!(!heard.contains(&99));
}

#[test]
fn the_first_device_that_answers_takes_the_call_and_the_voice_flows_in_order() {
    let r = rig("first", true);
    r.takes(&["desk", "tablet"]);
    r.driver
        .publish(&state(vec![
            peer("desk", true, true, true),
            peer("tablet", true, true, true),
        ]))
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    let call = ring_ultar(&r);
    until("two offers", || r.offers().len() == 2);
    let (desk_offer, tablet_offer) = (101, 102);
    // The tablet is first; the desk answers a moment later and is turned away.
    r.progress(tablet_offer, "tablet", CallPhase::Accepted);
    until("the phone answered", || {
        r.calls().calls[0].phase == Phase::Active
    });
    assert!(r
        .line
        .commands()
        .iter()
        .any(|c| matches!(c, Command::Answer(_))));
    until("the other offer ended", || r.ended().contains(&desk_offer));
    r.progress(desk_offer, "desk", CallPhase::Accepted);
    until("the late answer is refused", || {
        r.ended().iter().filter(|e| **e == desk_offer).count() >= 2
    });
    let answers = r
        .line
        .commands()
        .iter()
        .filter(|c| matches!(c, Command::Answer(_)))
        .count();
    assert_eq!(answers, 1, "a call is answered once");
    assert_eq!(r.calls().calls[0].id, call);
    assert_eq!(r.ultar.calls().0, 1, "the voice is bridged");

    the_microphone_goes_to_the_tablet(&r, tablet_offer);
    the_tablets_voice_plays_in_order(&r, tablet_offer);
}

/// The person answers a video call on the desk: the desk takes the voice, and nobody is in
/// front of the phone. Its camera is off before the call is answered.
#[test]
fn a_video_call_answered_elsewhere_keeps_the_phones_camera_off() {
    let r = rig("video", true);
    r.takes(&["desk"]);
    r.driver
        .publish(&state(vec![peer("desk", true, true, true)]))
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    r.line.ring_video("UOS-5555-6666", Some("Samer"));
    until("offer", || r.offers().len() == 1);
    r.progress(101, "desk", CallPhase::Accepted);
    until("active", || {
        r.calls().calls.first().map(|c| c.phase) == Some(Phase::Active)
    });
    let done: Vec<&str> = (r.line.commands().iter())
        .filter_map(|c| match c {
            Command::Media(_, m) => Some(if m.camera_on {
                "camera on"
            } else {
                "camera off"
            }),
            Command::Answer(_) => Some("answer"),
            _ => None,
        })
        .collect();
    assert_eq!(done, ["camera off", "answer"]);
    let media = r.calls().calls[0].media;
    assert!(media.video_call && !media.camera_on);
    // answered on the phone itself the camera goes on with the call
    let r = rig("video-here", true);
    r.line.ring_video("UOS-5555-6666", None);
    until("the call rings", || r.calls().calls.len() == 1);
    let answer = Answer {
        id: r.calls().calls[0].id,
        others: Others::Hold,
    };
    r.app.call(&answer, WAIT).unwrap();
    assert!(r.calls().calls[0].media.camera_on);
}

#[test]
fn hanging_up_on_either_side_ends_the_call_everywhere() {
    // The desk hangs up: the phone's call ends.
    let r = rig("desk-hangs-up", true);
    r.takes(&["desk"]);
    r.driver
        .publish(&state(vec![peer("desk", true, true, true)]))
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    ring_ultar(&r);
    until("offer", || r.offers().len() == 1);
    r.progress(101, "desk", CallPhase::Accepted);
    until("active", || {
        r.calls().calls.first().map(|c| c.phase) == Some(Phase::Active)
    });
    r.progress(101, "desk", CallPhase::Ended);
    until("the phone's call ended", || r.calls().calls.is_empty());
    assert!(r
        .line
        .commands()
        .iter()
        .any(|c| matches!(c, Command::Release(_))));
    until("the tap let go", || r.ultar.calls() == (1, 1));

    // The phone hangs up: the desk is told.
    let r = rig("phone-hangs-up", true);
    r.takes(&["desk"]);
    r.driver
        .publish(&state(vec![peer("desk", true, true, true)]))
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    let call = ring_ultar(&r);
    until("offer", || r.offers().len() == 1);
    r.progress(101, "desk", CallPhase::Accepted);
    until("active", || {
        r.calls().calls.first().map(|c| c.phase) == Some(Phase::Active)
    });
    r.app.call(&Hangup { id: call }, WAIT).unwrap();
    until("the desk was told", || r.ended().contains(&101));
    until("the tap let go", || r.ultar.calls() == (1, 1));
}

#[test]
fn answering_or_declining_on_the_phone_ends_the_offers() {
    let r = rig("local", true);
    r.takes(&["desk"]);
    r.driver
        .publish(&state(vec![peer("desk", true, true, true)]))
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    let call = ring_ultar(&r);
    until("offer", || r.offers().len() == 1);
    r.app
        .call(
            &Answer {
                id: call,
                others: Others::Hold,
            },
            WAIT,
        )
        .unwrap();
    until("the desk's ring ended", || r.ended() == vec![101]);
    // The call stays on the phone alone: no bridge.
    assert_eq!(r.ultar.calls(), (0, 0));
}

#[test]
fn a_lost_link_leaves_the_call_on_the_phone() {
    let r = rig("link", true);
    r.takes(&["desk"]);
    r.driver
        .publish(&state(vec![peer("desk", true, true, true)]))
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    ring_ultar(&r);
    until("offer", || r.offers().len() == 1);
    r.progress(101, "desk", CallPhase::Accepted);
    until("bridged", || r.ultar.calls().0 == 1);
    r.progress(101, "desk", CallPhase::Failed);
    until("the tap let go", || r.ultar.calls() == (1, 1));
    assert_eq!(
        r.calls().calls[0].phase,
        Phase::Active,
        "the phone keeps its call"
    );
}

/// The desk's microphone goes to the phone; muted, nothing leaves.
fn the_desks_microphone_can_be_muted(
    r: &Rig,
    state_sub: &ultar_bus::TypedSubscription<MeshCallState>,
    led: &mut Option<MeshCallState>,
) {
    // The desk's microphone goes to the phone.
    r.guest.speak(vec![5; FRAME]);
    until("a frame sent", || r.sent().len() == 1);
    assert_eq!(r.sent()[0], ("phone".to_owned(), 7, 0, 5));
    // Mute: the microphone is read but nothing goes out.
    let ok = r.app.call(&CallMeshMute { on: true }, WAIT).unwrap();
    assert!(ok.ok);
    until("muted is announced", || {
        while let Ok(Some(s)) = state_sub.try_recv() {
            *led = Some(s);
        }
        led.as_ref().is_some_and(|s| s.muted)
    });
    r.guest.speak(vec![6; FRAME]);
    thread::sleep(Duration::from_millis(150));
    assert_eq!(r.sent().len(), 1, "muted: nothing leaves the desk");
    r.app.call(&CallMeshMute { on: false }, WAIT).unwrap();
    r.guest.speak(vec![7; FRAME]);
    until("unmuted", || r.sent().len() == 2);
}

#[test]
fn a_guest_carries_the_voice_mutes_and_lets_go() {
    let r = rig("guest", true);
    let state_sub = r.app.subscribe::<MeshCallState>().unwrap();
    // The phone offers a call here; the person answered (the shell's `mesh.call_answer`).
    r.driver
        .publish(&CallIncoming {
            id: 7,
            from: "phone".into(),
            from_name: "Phone".into(),
            caller: "Samer".into(),
            video: false,
        })
        .unwrap();
    thread::sleep(Duration::from_millis(100));
    r.progress(7, "phone", CallPhase::Accepted);
    until("the guest tap began", || r.guest.calls().0 == 1);
    let mut led = None;
    until("the call is announced", || {
        while let Ok(Some(s)) = state_sub.try_recv() {
            led = Some(s);
        }
        led.as_ref().is_some_and(|s| s.id == Some(7))
    });
    assert_eq!(
        led.as_ref().map(|s| (s.device.as_str(), s.muted)),
        Some(("phone", false))
    );

    the_desks_microphone_can_be_muted(&r, &state_sub, &mut led);
    // The phone's voice plays on the desk's speaker.
    for seq in 0..5u64 {
        r.pcm(7, seq, 20 + seq as i16);
    }
    until("heard", || {
        r.guest.heard().iter().filter(|f| f[0] != 0).count() >= 5
    });
    // The phone hangs up.
    r.progress(7, "phone", CallPhase::Ended);
    until("the card was let go", || r.guest.calls() == (1, 1));
    until("the call is over", || {
        while let Ok(Some(s)) = state_sub.try_recv() {
            led = Some(s);
        }
        led.as_ref().is_some_and(|s| s.id.is_none())
    });
    // Without a call there is nothing to mute.
    let none = r.app.call(&CallMeshMute { on: true }, WAIT).unwrap();
    assert!(!none.ok);
    assert_eq!(r.cellular.calls(), (0, 0));
}
