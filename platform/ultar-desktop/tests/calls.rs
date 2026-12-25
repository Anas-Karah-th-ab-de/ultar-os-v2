//! Calls of the person's other devices on the desktop (mesh item C2): the banner of an
//! incoming call (a video call says that it is one), its answer and decline, the controls of
//! the call in progress with the switch of the output, and the mirrored notifications naming
//! their device - in Arabic, English and German, dark and light.

mod common;

use common::shots::*;
use common::*;
use ultar_bus::messages::mesh_calls::{CallIncoming, CallPhase, CallProgress, MeshCallState};
use ultar_bus::messages::notify::{Body, Category, Post, Posted, Urgency};
use ultar_bus::{Text, TextArg};
use ultar_desktop::model::calls;
use ultar_desktop::model::services::Call;
use ultar_desktop::shell::Effect;
use ultar_desktop::view::banners;
use ultar_i18n::Lang;
use ultar_ui::audit;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::Role;

fn offer(id: u64) -> CallIncoming {
    CallIncoming {
        id,
        from: "phone".into(),
        from_name: "KM One".into(),
        caller: "Samer".into(),
        video: false,
    }
}

fn video(id: u64) -> CallIncoming {
    CallIncoming {
        video: true,
        ..offer(id)
    }
}

/// Two outputs, the one at `used` in use.
fn outputs(used: usize) -> Vec<(String, String, bool)> {
    [("pch", "HDA Intel PCH"), ("usb", "Jabra Evolve2 65")]
        .iter()
        .enumerate()
        .map(|(i, (id, name))| ((*id).to_owned(), (*name).to_owned(), i == used))
        .collect()
}

fn led(id: u64, muted: bool) -> MeshCallState {
    MeshCallState {
        id: Some(id),
        device: "phone".into(),
        muted,
    }
}

fn services(effects: &[Effect]) -> Vec<Call> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Service(call) => Some(call.clone()),
            _ => None,
        })
        .collect()
}

/// The button `action` of the notice `id`.
fn index(h: &Harness, id: u64, action: &str) -> u8 {
    let note = h.shell.d.notes.list().iter().find(|n| n.id == id).unwrap();
    note.actions.iter().position(|a| a.id == action).unwrap() as u8
}

fn ring_id(h: &Harness) -> u64 {
    h.shell
        .d
        .notes
        .list()
        .iter()
        .find(|n| n.title.key == "desk.call.incoming")
        .unwrap()
        .id
}

#[test]
fn a_call_rings_is_answered_led_muted_and_hung_up_from_the_desktop() {
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    calls::incoming(&mut h.shell.d, offer(5), BOARD_MS);
    assert_eq!(h.shell.d.notes.banners(BOARD_MS).len(), 1, "a banner rings");
    let id = ring_id(&h);
    let answer = h.shell.note_action(id, index(&h, id, "answer"));
    assert_eq!(services(&answer.effects), [Call::CallAnswer(5, true)]);
    assert!(
        h.shell.d.notes.banners(BOARD_MS).is_empty(),
        "answered: no ring"
    );

    // The call service says it leads the call: the controls appear.
    calls::led(&mut h.shell.d, &led(5, false), BOARD_MS);
    let controls = h.shell.d.notes.banners(BOARD_MS);
    assert_eq!(controls.len(), 1);
    assert_eq!(controls[0].urgency, Urgency::High, "it stays");
    let mute = h
        .shell
        .note_action(calls::ACTIVE, index(&h, calls::ACTIVE, "mute"));
    assert_eq!(services(&mute.effects), [Call::CallMute(true)]);
    calls::led(&mut h.shell.d, &led(5, true), BOARD_MS);
    let unmute = h
        .shell
        .note_action(calls::ACTIVE, index(&h, calls::ACTIVE, "unmute"));
    assert_eq!(services(&unmute.effects), [Call::CallMute(false)]);
    let hangup = h
        .shell
        .note_action(calls::ACTIVE, index(&h, calls::ACTIVE, "hangup"));
    assert_eq!(services(&hangup.effects), [Call::CallEnd(5)]);

    // The other end hangs up: the controls go.
    let ended = CallProgress {
        id: 5,
        device: "phone".into(),
        phase: CallPhase::Ended,
    };
    calls::progress(&mut h.shell.d, &ended);
    assert!(h.shell.d.notes.banners(BOARD_MS).is_empty());
}

#[test]
fn declining_and_a_call_taken_elsewhere_end_the_ring() {
    let mut h = Harness::new(Lang::Ar, ThemeKind::Light);
    calls::incoming(&mut h.shell.d, offer(1), BOARD_MS);
    let id = ring_id(&h);
    let decline = h.shell.note_action(id, index(&h, id, "decline"));
    assert_eq!(services(&decline.effects), [Call::CallAnswer(1, false)]);
    assert!(h.shell.d.notes.banners(BOARD_MS).is_empty());
    calls::incoming(&mut h.shell.d, offer(2), BOARD_MS);
    let taken = CallProgress {
        id: 2,
        device: "phone".into(),
        phase: CallPhase::Ended,
    };
    calls::progress(&mut h.shell.d, &taken);
    assert!(h.shell.d.notes.banners(BOARD_MS).is_empty());
}

/// This desktop takes only the sound of a video call: its banner says that it is one and what
/// answering here means.
#[test]
fn a_video_call_rings_as_a_video_call() {
    let mut h = Harness::new(Lang::De, ThemeKind::Dark);
    calls::incoming(&mut h.shell.d, video(5), BOARD_MS);
    let note = h.shell.d.notes.list()[0].clone();
    assert_eq!(note.title.key, "desk.call.incoming.video");
    let Body::Localized(body) = &note.body else {
        panic!("{:?}", note.body);
    };
    assert_eq!(body.key, "desk.call.incoming.video.body");
    let answer = h.shell.note_action(note.id, index(&h, note.id, "answer"));
    assert_eq!(services(&answer.effects), [Call::CallAnswer(5, true)]);
}

#[test]
fn the_call_goes_to_the_next_output_from_its_banner() {
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    let buttons = |h: &Harness| -> Vec<String> {
        let notes = h.shell.d.notes.list();
        let note = notes.iter().find(|n| n.id == calls::ACTIVE).unwrap();
        note.actions.iter().map(|a| a.id.clone()).collect()
    };
    assert!(!h.shell.d.calls.outputs_due(0), "without a call");
    calls::led(&mut h.shell.d, &led(5, false), BOARD_MS);
    // asked when the call begins, and again while it lasts
    assert!(h.shell.d.calls.outputs_due(1_000));
    assert!(!h.shell.d.calls.outputs_due(5_999));
    assert!(h.shell.d.calls.outputs_due(6_000));
    // one output: nothing to switch to
    h.shell.d.svc.set_outputs(outputs(0)[..1].to_vec());
    calls::outputs_known(&mut h.shell.d, BOARD_MS);
    assert_eq!(buttons(&h), ["mute", "hangup"]);
    // a headset is plugged in
    h.shell.d.svc.set_outputs(outputs(0));
    calls::outputs_known(&mut h.shell.d, BOARD_MS);
    assert_eq!(buttons(&h), ["mute", "hangup", "output"]);
    let press = |h: &mut Harness| {
        let at = index(h, calls::ACTIVE, "output");
        services(&h.shell.note_action(calls::ACTIVE, at).effects)
    };
    let to = |id: &str| [Call::SetOutput(id.to_owned()), Call::Outputs];
    assert_eq!(press(&mut h), to("usb"));
    h.shell.d.svc.set_outputs(outputs(1));
    calls::outputs_known(&mut h.shell.d, BOARD_MS);
    let note = h.shell.d.notes.list()[0].clone();
    let Body::Localized(body) = &note.body else {
        panic!("{:?}", note.body);
    };
    let heard = TextArg::Verbatim("Jabra Evolve2 65".into());
    assert_eq!(body.args.last(), Some(&heard), "the banner names it");
    // muted, the switch stays, and it goes round
    calls::led(&mut h.shell.d, &led(5, true), BOARD_MS);
    assert_eq!(buttons(&h), ["unmute", "hangup", "output"]);
    assert_eq!(press(&mut h), to("pch"));
    // over: nobody asks any more
    calls::led(&mut h.shell.d, &MeshCallState::default(), BOARD_MS);
    assert!(!h.shell.d.calls.outputs_due(60_000));
}

#[test]
fn every_text_of_the_call_banners_exists_in_every_language() {
    for lang in Lang::ALL {
        let tr = ultar_desktop::i18n::translator(lang).unwrap();
        for key in [
            "desk.call.incoming",
            "desk.call.incoming.body",
            "desk.call.incoming.video",
            "desk.call.incoming.video.body",
            "desk.call.answer",
            "desk.call.decline",
            "desk.call.active",
            "desk.call.active.body",
            "desk.call.active.muted",
            "desk.call.active.heard",
            "desk.call.active.muted.heard",
            "desk.call.output",
            "desk.call.mute",
            "desk.call.unmute",
            "desk.call.hangup",
            "desk.note.mirror.title",
            "desk.note.mirror.locked",
        ] {
            assert!(tr.catalog(lang).get(key).is_some(), "{key} in {lang:?}");
        }
    }
}

/// A call led here with a second output to switch to.
fn led_with_outputs(h: &mut Harness) {
    calls::incoming(&mut h.shell.d, video(5), BOARD_MS);
    h.shell.d.svc.set_outputs(outputs(1));
    calls::led(&mut h.shell.d, &led(5, true), BOARD_MS);
}

/// No text is cut off and no button is outside the card, in any language.
#[test]
fn the_call_banners_fit_in_every_language() {
    let ring = |h: &mut Harness| calls::incoming(&mut h.shell.d, video(5), BOARD_MS);
    let fills: [&dyn Fn(&mut Harness); 2] = [&ring, &led_with_outputs];
    for lang in Lang::ALL {
        for fill in fills {
            let mut h = Harness::new(lang, ThemeKind::Dark);
            fill(&mut h);
            let tr = ultar_desktop::i18n::translator(lang).unwrap();
            let now = (BOARD_MS, 0);
            let built = banners::build(&h.shell.d, now, h.look, SCREEN, &tr);
            let (mut v, place) = built.unwrap().unwrap();
            let (_, drawn) = audit::record(|| render(&mut v, place.surface));
            let problems = audit::problems(&drawn);
            assert!(problems.is_empty(), "{lang:?}: {problems:?}");
            let start = place.start.points();
            let left = if lang.direction().is_rtl() {
                place.surface.w - start - banners::WIDTH
            } else {
                start
            };
            let nodes = v.ui.a11y_tree();
            let buttons: Vec<_> = nodes.iter().filter(|n| n.role == Role::Button).collect();
            assert!(buttons.len() >= 3, "{lang:?}: {}", buttons.len());
            for node in buttons {
                let inside = node.rect.x > left && node.rect.right() < left + banners::WIDTH;
                assert!(inside, "{lang:?}: {:?} {:?}", node.name, node.rect);
            }
        }
    }
}

/// The banners over the desktop's ground, as the compositor would draw them.
fn shot(
    name: &str,
    lang: Lang,
    theme: ThemeKind,
    fill: impl Fn(&mut Harness),
    p: &mut Vec<String>,
) {
    let mut h = Harness::new(lang, theme);
    fill(&mut h);
    let mut img = blank_of(theme, SCREEN);
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    let built = banners::build(&h.shell.d, (BOARD_MS, 0), h.look, SCREEN, &tr);
    let (mut v, place) = built.unwrap().unwrap();
    // The banners are a popup of the bar: their place is counted from the bar's top.
    let bar_top = (SCREEN.h - 56.0) as i32;
    over(
        &mut img,
        &mut v,
        place.surface,
        (place.offset.0, bar_top + place.offset.1),
    );
    check(name, lang, theme, &img, p);
}

fn mirrored(h: &mut Harness) {
    let post = |title: Text, body: Body| Post {
        urgency: Urgency::Normal,
        category: Category::App,
        app_id: "mesh.tech.code-craft.phone".into(),
        title,
        body,
        actions: Vec::new(),
    };
    let shown = post(
        Text::key("desk.note.mirror.title")
            .with(TextArg::Verbatim("KM One".into()))
            .with(TextArg::Verbatim("Samer".into())),
        Body::Verbatim("hello".into()),
    );
    let hidden = post(
        Text::key("desk.note.mirror.locked").with(TextArg::Verbatim("KM One".into())),
        Body::Empty,
    );
    for (id, post) in [(1, shown), (2, hidden)] {
        let posted = Posted {
            id,
            timestamp_ms: BOARD_MS,
            sender: "mesh".into(),
            post,
            show: Default::default(),
        };
        h.shell.d.notes.add(posted);
        h.shell.d.notes.show_banner(id, BOARD_MS);
    }
}

#[test]
fn the_call_banners_look_as_designed_in_both_languages_and_themes() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        shot(
            "call-incoming",
            lang,
            theme,
            |h| calls::incoming(&mut h.shell.d, offer(5), BOARD_MS),
            &mut problems,
        );
        shot(
            "call-active",
            lang,
            theme,
            |h| {
                calls::incoming(&mut h.shell.d, offer(5), BOARD_MS);
                calls::led(&mut h.shell.d, &led(5, true), BOARD_MS);
            },
            &mut problems,
        );
        shot(
            "call-incoming-video",
            lang,
            theme,
            |h| calls::incoming(&mut h.shell.d, video(5), BOARD_MS),
            &mut problems,
        );
        shot(
            "call-active-output",
            lang,
            theme,
            led_with_outputs,
            &mut problems,
        );
        shot("note-mirrored", lang, theme, mirrored, &mut problems);
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
