use super::*;
use ultar_bus::messages::sysdialog::Permission;

fn perm() -> Question {
    Question::Permission(AskPermission {
        app_id: "org.x".into(),
        app_name: "X".into(),
        permission: Permission::Camera,
        reason: None,
    })
}

#[test]
fn an_app_is_named_by_its_bus_identity_not_by_its_words() {
    let mut ask = AskPermission {
        app_id: "settings".into(),
        app_name: "Ultar Settings".into(),
        permission: Permission::Camera,
        reason: None,
    };
    let shown = permission_from(ask.clone(), "app.browser");
    assert_eq!(
        (shown.app_id.as_str(), shown.app_name.as_str()),
        ("browser", "app.browser")
    );
    ask.app_name = "app.camera".into();
    let service = permission_from(ask.clone(), "system.camerad");
    assert_eq!(service, ask, "a service names the app it asks for");
    let admin = Authenticate {
        app_id: "launcher".into(),
        app_name: "System".into(),
        action: ultar_bus::Text::key("x"),
        subject: None,
    };
    let shown = authenticate_from(admin, "app.store");
    assert_eq!(shown.app_name, "app.store");
}

#[test]
fn questions_queue_and_unanswered_ones_are_denied() {
    let mut d = Dialogs::default();
    assert!(d.ask(1, perm(), 0).is_empty());
    assert!(d.ask(2, perm(), 10).is_empty());
    assert_eq!(d.current().unwrap().id, 1);
    assert_eq!(
        d.answer(Answer::Permission(Decision::AllowOnce)),
        vec![DialogEffect::Reply(
            1,
            Answer::Permission(Decision::AllowOnce)
        )]
    );
    assert_eq!(d.next_deadline(), Some(10 + ANSWER_WITHIN_MS));
    assert_eq!(
        d.tick(10 + ANSWER_WITHIN_MS),
        vec![DialogEffect::Reply(2, Answer::Permission(Decision::Deny))]
    );
    for i in 0..MAX_QUEUED as u64 {
        d.ask(i, perm(), 0);
    }
    assert_eq!(
        d.ask(99, perm(), 0),
        vec![DialogEffect::Reply(99, Answer::Permission(Decision::Deny))],
        "full queue: denied at once"
    );
    assert_eq!(
        d.dismiss(),
        vec![DialogEffect::Reply(0, Answer::Permission(Decision::Deny))]
    );
}

#[test]
fn keep_reverts_unless_kept_and_more_time_restarts() {
    let mut d = Dialogs::default();
    let keep = Question::Keep {
        key: "display.mode".into(),
        value: SettingValue::Text("mirror".into()),
    };
    d.ask(0, keep.clone(), 0);
    assert!(d.tick(14_999).is_empty());
    assert_eq!(
        d.more_time(10_000),
        vec![DialogEffect::Again(
            "display.mode".into(),
            SettingValue::Text("mirror".into())
        )]
    );
    assert!(d.tick(20_000).is_empty());
    assert_eq!(
        d.tick(25_000),
        vec![DialogEffect::Revert("display.mode".into())]
    );
    d.ask(0, keep.clone(), 0);
    d.ask(0, keep.clone(), 0);
    assert_eq!(d.queue.len(), 1, "one question per key");
    assert_eq!(
        d.answer(Answer::Keep(true)),
        vec![DialogEffect::Confirm("display.mode".into())]
    );
    d.ask(0, keep, 0);
    d.resolved("display.mode");
    assert!(d.current().is_none());
}

#[test]
fn authentication_checks_the_administrator() {
    let mut d = Dialogs::default();
    let ask = Question::Authenticate(Authenticate {
        app_id: "org.ultar.settings".into(),
        app_name: "S".into(),
        action: ultar_bus::Text::key("a"),
        subject: None,
    });
    d.ask(7, ask, 0);
    assert!(
        d.submit_password(Secret::new("pw".into()), 0).is_empty(),
        "no admin known"
    );
    d.admin = Some(UserInfo {
        name: "anas".into(),
        display_name: "A".into(),
        has_pin: false,
        admin: true,
    });
    assert!(d.submit_password(Secret::default(), 0).is_empty());
    let effects = d.submit_password(Secret::new("pw".into()), 0);
    assert!(matches!(&effects[0], DialogEffect::Verify { user, .. } if user == "anas"));
    assert!(
        d.answer(Answer::Authenticate(AuthenticateReply::plain(
            AuthResult::Authorized
        )))
        .is_empty(),
        "busy"
    );
    assert!(d
        .verified(
            Some(AuthOutcome::Denied {
                retry_after_ms: 1000
            }),
            0
        )
        .is_empty());
    assert!(
        d.submit_password(Secret::new("pw".into()), 500).is_empty(),
        "waiting"
    );
    d.submit_password(Secret::new("pw".into()), 1000);
    assert_eq!(
        d.verified(Some(AuthOutcome::Granted), 1000),
        vec![DialogEffect::Reply(
            7,
            Answer::Authenticate(AuthenticateReply::plain(AuthResult::Authorized))
        )]
    );
    assert_eq!(d.method(), Method::Password);
}

#[test]
fn a_confirmed_action_gets_a_fresh_grant_bound_to_what_was_shown() {
    use ultar_bus::messages::sysdialog::ActionSubject;
    let subject = ActionSubject::new("send_text", &[("number", "+966 5"), ("text", "نعم")]);
    let ask = Authenticate {
        app_id: "org.ultar.helper".into(),
        app_name: "helper".into(),
        action: ultar_bus::Text::key("agent.action.power_off"),
        subject: Some(subject.clone()),
    };
    let mut d = Dialogs {
        admin: Some(UserInfo {
            name: "anas".into(),
            display_name: "A".into(),
            has_pin: false,
            admin: true,
        }),
        ..Dialogs::default()
    };
    let mut grants = Vec::new();
    for id in [1, 2] {
        d.ask(id, Question::Authenticate(ask.clone()), 0);
        d.submit_password(Secret::new("pw".into()), 0);
        let effects = d.verified(Some(AuthOutcome::Granted), 0);
        let Some(DialogEffect::Reply(got, Answer::Authenticate(reply))) = effects.first() else {
            panic!("no answer: {effects:?}");
        };
        assert_eq!((*got, reply.result), (id, AuthResult::Authorized));
        grants.push(reply.grant.expect("a grant"));
    }
    assert!(grants.iter().all(|g| g.digest == subject.digest()));
    assert_ne!(
        grants[0].nonce, grants[1].nonce,
        "every grant its own nonce"
    );
    // a grant passed in by whoever answers is not taken over; cancelling gives none
    d.ask(3, Question::Authenticate(ask), 0);
    let forged = AuthenticateReply {
        result: AuthResult::Cancelled,
        grant: Some(grants[0]),
    };
    assert_eq!(
        d.answer(Answer::Authenticate(forged)),
        vec![DialogEffect::Reply(
            3,
            Answer::Authenticate(AuthenticateReply::plain(AuthResult::Cancelled))
        )]
    );
}

/// `sysdialog.consent`: the person allows the helper's ordinary step without a password – with a
/// grant for exactly that step; "deny", closing and nobody's answer give none. Only the helper
/// may ask this way: an app whose action needs an administrator never gets the easier question.
#[test]
fn an_ordinary_step_of_the_helper_needs_a_yes_and_no_password() {
    let open = ActionSubject::new("open_app", &[("app", "editor")]);
    let ask = || {
        Question::Consent(AskConsent {
            app_id: "org.ultar.helper".into(),
            app_name: "helper".into(),
            subject: open.clone(),
            why: None,
        })
    };
    let reply = |effects: Vec<DialogEffect>| match effects.as_slice() {
        [DialogEffect::Reply(_, Answer::Authenticate(reply))] => *reply,
        other => panic!("{other:?}"),
    };
    let mut d = Dialogs::default();
    d.ask(1, ask(), 0);
    let yes = reply(d.answer(Answer::Consent(true)));
    assert_eq!(yes.result, AuthResult::Authorized);
    assert_eq!(yes.grant.unwrap().digest, open.digest());
    let denied = AuthenticateReply::plain(AuthResult::Cancelled);
    d.ask(2, ask(), 0);
    assert_eq!(reply(d.dismiss()), denied);
    d.ask(3, ask(), 0);
    assert_eq!(reply(d.tick(ANSWER_WITHIN_MS)), denied);
    // an answer of another kind is no yes
    d.ask(4, ask(), 0);
    assert_eq!(reply(d.answer(Answer::Permission(Decision::AllowAlways))), denied);
    assert!(may_ask_consent("system.agentd"));
    for other in ["system.mesh", "system.shell", "app.settings", "app.store"] {
        assert!(!may_ask_consent(other), "{other}");
    }
}
