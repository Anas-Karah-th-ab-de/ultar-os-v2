//! The phone's system dialogs driven by taps on the built sheet: Accept and Decline answer
//! the offer of another device, the other buttons answer their questions, a question nobody
//! answers gets the safe answer – and a tap on the dimmed part answers nothing.

use ultar_bus::messages::docsign::AskDocSign;
use ultar_bus::messages::mesh::{DeviceKind, Stage};
use ultar_bus::messages::mesh_dialog::{AskHandoff, HandoffDecision};
use ultar_bus::messages::print::{AskPrint, Connection};
use ultar_bus::messages::settings::SettingValue;
use ultar_bus::messages::sysdialog::{AskPermission, Decision, Permission, ANSWER_WITHIN_MS};
use ultar_dialog_core::{Answer, DialogEffect, Dialogs, Question};
use ultar_mobile::dialog::{build, choose, Choice, DialogClick};
use ultar_ui::event::{ActionKind, Event, PointerButton};
use ultar_ui::geom::{Point, Size};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Lang;

/// "Yes" or "no" to an offer of another device.
fn offer_answer(accept: bool) -> Answer {
    Answer::Handoff(HandoffDecision::plain(accept))
}

fn offer() -> Question {
    Question::Handoff(AskHandoff {
        from_name: "ultar-pc".into(),
        from_kind: DeviceKind::Desktop,
        title: "notes.txt".into(),
        app: "editor".into(),
        size: Some(1_200_000),
        stage: Stage::State,
        draft: false,
    })
}

fn permission() -> Question {
    Question::Permission(AskPermission {
        app_id: "org.ultar.files".into(),
        app_name: "Files".into(),
        permission: Permission::Camera,
        reason: None,
    })
}

/// Taps at `pos` on the built sheet of `d` and runs what the tap means.
fn tap_at(
    d: &mut Dialogs,
    pos: impl Fn(&Ui, &ultar_mobile::dialog::DialogBuilt) -> Point,
) -> Vec<DialogEffect> {
    let tr = ultar_mobile::i18n::translator(Lang::En).unwrap();
    let env = PaintEnv::new(Lang::En, ThemeKind::Dark);
    let mut ui = Ui::new(env, InputMode::Touch, Size::new(360.0, 760.0), tr).unwrap();
    let built = build(&mut ui, d, 0).unwrap().unwrap();
    ui.layout();
    let pos = pos(&ui, &built);
    let button = PointerButton::Primary;
    let mut actions = ui.handle(Event::PointerMove { pos }).actions;
    actions.extend(ui.handle(Event::PointerDown { pos, button }).actions);
    actions.extend(ui.handle(Event::PointerUp { pos, button }).actions);
    let mut effects = Vec::new();
    for a in actions.iter().filter(|a| a.kind == ActionKind::Activated) {
        if let Some(click) = built.click(a.node) {
            match choose(d, click, 0) {
                Choice::Effects(e) => effects.extend(e),
                Choice::Submit => panic!("no password asked"),
            }
        }
    }
    effects
}

fn tap(d: &mut Dialogs, click: DialogClick) -> Vec<DialogEffect> {
    tap_at(d, |ui, built| {
        let node = built.node(click).unwrap_or_else(|| panic!("no {click:?}"));
        ui.rect(node).unwrap().center()
    })
}

#[test]
fn accept_and_decline_answer_the_offer() {
    let mut d = Dialogs::default();
    d.ask(1, offer(), 0);
    assert_eq!(
        tap(&mut d, DialogClick::Accept),
        vec![DialogEffect::Reply(1, offer_answer(true))]
    );
    d.ask(2, offer(), 0);
    assert_eq!(
        tap(&mut d, DialogClick::Safe),
        vec![DialogEffect::Reply(2, offer_answer(false))]
    );
    assert!(d.current().is_none());
}

#[test]
fn an_unanswered_offer_is_declined_and_the_dimmed_part_answers_nothing() {
    let mut d = Dialogs::default();
    d.ask(3, offer(), 0);
    let effects = tap_at(&mut d, |_, _| Point::new(180.0, 100.0));
    assert!(effects.is_empty(), "a tap above the sheet: {effects:?}");
    assert_eq!(d.current().map(|e| e.id), Some(3));
    assert!(d.tick(ANSWER_WITHIN_MS - 1).is_empty());
    assert_eq!(
        d.tick(ANSWER_WITHIN_MS),
        vec![DialogEffect::Reply(3, offer_answer(false))],
        "nobody answered: nothing is taken"
    );
}

#[test]
fn the_permission_buttons_and_its_safe_answer() {
    let mut d = Dialogs::default();
    for (id, click, decision) in [
        (1, DialogClick::AllowAlways, Decision::AllowAlways),
        (2, DialogClick::AllowOnce, Decision::AllowOnce),
        (3, DialogClick::Safe, Decision::Deny),
    ] {
        d.ask(id, permission(), 0);
        assert_eq!(
            tap(&mut d, click),
            vec![DialogEffect::Reply(id, Answer::Permission(decision))]
        );
    }
    d.ask(4, permission(), 0);
    assert_eq!(
        d.tick(ANSWER_WITHIN_MS),
        vec![DialogEffect::Reply(4, Answer::Permission(Decision::Deny))]
    );
}

#[test]
fn keep_more_time_and_revert() {
    let mut d = Dialogs::default();
    let keep = Question::Keep {
        key: "display.mode".into(),
        value: SettingValue::Text("mirror".into()),
    };
    d.ask(1, keep.clone(), 0);
    assert_eq!(
        tap(&mut d, DialogClick::MoreTime),
        vec![DialogEffect::Again(
            "display.mode".into(),
            SettingValue::Text("mirror".into())
        )]
    );
    assert_eq!(
        tap(&mut d, DialogClick::Keep),
        vec![DialogEffect::Confirm("display.mode".into())]
    );
    d.ask(2, keep, 0);
    assert_eq!(
        tap(&mut d, DialogClick::Safe),
        vec![DialogEffect::Revert("display.mode".into())]
    );
}

#[test]
fn a_button_of_another_question_does_nothing() {
    let mut d = Dialogs::default();
    d.ask(1, offer(), 0);
    assert_eq!(
        choose(&mut d, DialogClick::Keep, 0),
        Choice::Effects(Vec::new())
    );
    assert_eq!(
        choose(&mut d, DialogClick::AllowAlways, 0),
        Choice::Effects(Vec::new())
    );
    assert_eq!(
        choose(&mut d, DialogClick::Authenticate, 0),
        Choice::Effects(Vec::new())
    );
    assert_eq!(d.current().map(|e| e.id), Some(1));
}

#[test]
fn signing_a_document_needs_the_tap_on_sign_and_nobody_answering_is_no() {
    let ask = || {
        Question::DocSign(AskDocSign {
            app_name: "app.pdf".into(),
            document: "Vertrag.pdf".into(),
            signer: "anas".into(),
        })
    };
    let mut d = Dialogs::default();
    d.ask(1, ask(), 0);
    assert_eq!(
        tap(&mut d, DialogClick::Accept),
        vec![DialogEffect::Reply(1, Answer::DocSign(true))]
    );
    d.ask(2, ask(), 0);
    assert_eq!(
        tap(&mut d, DialogClick::Safe),
        vec![DialogEffect::Reply(2, Answer::DocSign(false))]
    );
    d.ask(3, ask(), 0);
    assert_eq!(
        d.tick(ANSWER_WITHIN_MS),
        vec![DialogEffect::Reply(3, Answer::DocSign(false))]
    );
}

#[test]
fn adding_a_printer_and_printing_need_the_tap_and_nobody_answering_is_no() {
    let add = || {
        Question::Print(AskPrint {
            app_name: "app.pdf".into(),
            address: "192.168.178.20:631".into(),
            ..AskPrint::default()
        })
    };
    let job = || {
        Question::Print(AskPrint {
            app_name: "app.pdf".into(),
            printer: "Büro".into(),
            address: "192.168.178.20:631".into(),
            document: Some("Brief.pdf".into()),
            pages: 2,
            copies: 1,
            connection: Connection::Encrypted,
        })
    };
    let mut d = Dialogs::default();
    d.ask(1, add(), 0);
    assert_eq!(
        tap(&mut d, DialogClick::Accept),
        vec![DialogEffect::Reply(1, Answer::Print(true))]
    );
    d.ask(2, job(), 0);
    assert_eq!(
        tap(&mut d, DialogClick::Safe),
        vec![DialogEffect::Reply(2, Answer::Print(false))]
    );
    d.ask(3, job(), 0);
    assert_eq!(
        d.tick(ANSWER_WITHIN_MS),
        vec![DialogEffect::Reply(3, Answer::Print(false))]
    );
    // a printer that shows another key: the same two answers
    let key = || {
        Question::Print(AskPrint {
            printer: "Büro".into(),
            connection: Connection::NewKey,
            ..AskPrint::default()
        })
    };
    for (id, click, trusted) in [
        (4, DialogClick::Safe, false),
        (5, DialogClick::Accept, true),
    ] {
        d.ask(id, key(), 0);
        assert_eq!(
            tap(&mut d, click),
            vec![DialogEffect::Reply(id, Answer::Print(trusted))]
        );
    }
}

/// Board CompactCameraMic (OFFEN-PLAN 4.1c): the microphone for the sound of a video has two
/// answers – "Allow" (kept) and "Don't allow: video without sound" – and no "this time".
#[test]
fn the_cameras_microphone_question_has_two_answers() {
    use ultar_bus::messages::sysdialog::REASON_VIDEO_SOUND;
    let mic = || {
        Question::Permission(AskPermission {
            app_id: "camera".into(),
            app_name: "app.camera".into(),
            permission: Permission::Microphone,
            reason: Some(ultar_bus::Text::key(REASON_VIDEO_SOUND)),
        })
    };
    let mut d = Dialogs::default();
    d.ask(1, mic(), 0);
    let tr = ultar_mobile::i18n::translator(Lang::En).unwrap();
    let env = PaintEnv::new(Lang::En, ThemeKind::Dark);
    let mut ui = Ui::new(env, InputMode::Touch, Size::new(360.0, 760.0), tr).unwrap();
    let built = build(&mut ui, &d, 0).unwrap().unwrap();
    assert!(
        built.node(DialogClick::AllowOnce).is_none(),
        "no \"this time\""
    );
    let names: Vec<String> = ui
        .a11y_tree()
        .into_iter()
        .filter_map(|n| n.name.map(|l| l.resolve(ui.translator()).into_owned()))
        .collect();
    assert!(names.iter().any(|n| n == "Allow"), "{names:?}");
    assert!(
        names
            .iter()
            .any(|n| n == "Don't allow: video without sound"),
        "{names:?}"
    );
    assert!(
        names
            .iter()
            .any(|n| n.starts_with("Record sound with the video")),
        "{names:?}"
    );
    assert_eq!(
        tap(&mut d, DialogClick::AllowAlways),
        vec![DialogEffect::Reply(
            1,
            Answer::Permission(Decision::AllowAlways)
        )]
    );
    d.ask(2, mic(), 0);
    assert_eq!(
        tap(&mut d, DialogClick::Safe),
        vec![DialogEffect::Reply(2, Answer::Permission(Decision::Deny))]
    );
}

/// The browser wants to open an address in the home network (OFFEN-PLAN 2.10b): the question
/// names it and offers "this time".
#[test]
fn the_browsers_question_for_an_address_at_home_has_three_answers() {
    use ultar_bus::messages::sysdialog::REASON_LOCAL_SITE;
    use ultar_bus::{Text, TextArg};
    let site = TextArg::Verbatim("192.168.0.1".into());
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let mut d = Dialogs::default();
        let question = Question::Permission(AskPermission {
            app_id: "browser".into(),
            app_name: "app.browser".into(),
            permission: Permission::LocalNetwork,
            reason: Some(Text::key(REASON_LOCAL_SITE).with(site.clone())),
        });
        d.ask(1, question, 0);
        let tr = ultar_mobile::i18n::translator(lang).unwrap();
        let env = PaintEnv::new(lang, ThemeKind::Dark);
        let mut ui = Ui::new(env, InputMode::Touch, Size::new(360.0, 760.0), tr).unwrap();
        let built = build(&mut ui, &d, 0).unwrap().unwrap();
        assert!(built.node(DialogClick::AllowOnce).is_some(), "{lang:?}");
        let names = ui.a11y_tree().into_iter().filter_map(|n| n.name);
        let names = names.map(|l| l.resolve(ui.translator()).into_owned());
        let said = names.collect::<Vec<_>>().join("\n");
        assert!(said.contains("192.168.0.1"), "{lang:?}: {said}");
        assert!(!said.contains("local_site"), "{lang:?}: a key: {said}");
        let once = Answer::Permission(Decision::AllowOnce);
        let reply = vec![DialogEffect::Reply(1, once)];
        assert_eq!(tap(&mut d, DialogClick::AllowOnce), reply);
    }
}

/// Forgetting what the helper keeps (board CompactHelperMemory) needs the tap; "Cancel" and
/// nobody answering keep it. Only Settings may ask.
#[test]
fn forgetting_needs_the_tap_and_only_settings_may_ask() {
    use ultar_bus::messages::agent_memory::AskForget;
    let one = || {
        Question::Forget(AskForget {
            entry: Some("call the bank".into()),
        })
    };
    let mut d = Dialogs::default();
    d.ask(1, one(), 0);
    assert_eq!(
        tap(&mut d, DialogClick::Accept),
        vec![DialogEffect::Reply(1, Answer::Forget(true))]
    );
    d.ask(2, Question::Forget(AskForget { entry: None }), 0);
    assert_eq!(
        tap(&mut d, DialogClick::Safe),
        vec![DialogEffect::Reply(2, Answer::Forget(false))]
    );
    d.ask(3, one(), 0);
    assert_eq!(
        d.tick(ANSWER_WITHIN_MS),
        vec![DialogEffect::Reply(3, Answer::Forget(false))]
    );
    assert!(ultar_dialog_core::may_ask_forget("app.settings"));
    for other in ["system.agentd", "system.mesh", "app.notes", "system.shell"] {
        assert!(!ultar_dialog_core::may_ask_forget(other), "{other}");
    }
}

/// An ordinary step of the helper (`sysdialog.consent`): "Allow" is a yes with a grant for it,
/// "Deny" and the dimmed part are none, and there is no password field.
#[test]
fn the_helpers_step_is_allowed_or_denied_with_a_tap() {
    use ultar_bus::messages::sysdialog::{ActionSubject, AskConsent, AuthResult};
    let step = ActionSubject::new("open_app", &[("app", "editor")]);
    let ask = Question::Consent(AskConsent {
        app_id: "org.ultar.helper".into(),
        app_name: "helper".into(),
        subject: step.clone(),
        why: None,
    });
    let mut d = Dialogs::default();
    for (click, result) in [
        (DialogClick::Accept, AuthResult::Authorized),
        (DialogClick::Safe, AuthResult::Cancelled),
    ] {
        d.ask(1, ask.clone(), 0);
        let effects = tap(&mut d, click);
        let [DialogEffect::Reply(1, Answer::Authenticate(reply))] = effects.as_slice() else {
            panic!("{effects:?}");
        };
        assert_eq!(reply.result, result);
        let digest = reply.grant.map(|g| g.digest);
        assert_eq!(
            digest,
            (click == DialogClick::Accept).then(|| step.digest())
        );
    }
}

/// "Was that you?" (`sysdialog.owner`): "Confirm" hands over what was typed as the PIN of the
/// person in front, the rest of the sheet says that nobody was there.
#[test]
fn was_that_you_checks_the_pin_of_the_person_in_front() {
    use ultar_bus::messages::auth::{Method, Outcome, Secret, UserInfo};
    use ultar_bus::messages::sysdialog::{AskOwner, AuthResult, AuthenticateReply, Doubt};
    let ask = || {
        Question::Owner(AskOwner {
            doubt: Doubt::Voice,
        })
    };
    let answer = |id, result| {
        let reply = AuthenticateReply::plain(result);
        vec![DialogEffect::Reply(id, Answer::Authenticate(reply))]
    };
    let mut d = Dialogs {
        owner: Some(UserInfo {
            name: "sara".into(),
            display_name: "Sara".into(),
            has_pin: true,
            admin: false,
        }),
        ..Dialogs::default()
    };
    d.ask(1, ask(), 0);
    assert_eq!(
        choose(&mut d, DialogClick::Authenticate, 0),
        Choice::Submit,
        "the program takes the PIN out of the field"
    );
    let effects = d.submit_password(Secret::new("4711".into()), 0);
    assert!(matches!(
        effects.as_slice(),
        [DialogEffect::Verify { user, method: Method::Pin, .. }] if user == "sara"
    ));
    assert_eq!(
        d.verified(Some(Outcome::Granted), 0),
        answer(1, AuthResult::Authorized)
    );
    d.ask(2, ask(), 0);
    assert_eq!(
        tap(&mut d, DialogClick::Safe),
        answer(2, AuthResult::Cancelled)
    );
}
