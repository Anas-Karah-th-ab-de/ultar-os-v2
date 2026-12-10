//! The link's sign-in through the company portal, against the fake server of `link_tests.rs`
//! (split off from it).

use super::*;

fn portal_start() -> LinkCall {
    LinkCall::PortalStart(PortalStart::default())
}

#[test]
fn portal_sign_in_shows_the_code_until_confirmed_then_signs_in() {
    let t = T::new(Fake::up());
    let now = Instant::now();
    let mut link = t.link();
    link.call(portal_start(), now).outcome.unwrap();
    let st = link.state(now);
    assert_eq!(st.phase, Phase::Pairing);
    let p = st.pairing.unwrap();
    assert_eq!((p.code.as_str(), p.minutes_remaining), ("ACDE-FGHJ", 10));
    assert!(p.url_complete.ends_with("?code=ACDE-FGHJ"));
    assert_eq!(link.next_wake(), Some(now + Duration::from_secs(5)));
    // not yet time, then not yet confirmed
    assert!(!link.tick(now + Duration::from_secs(1)));
    assert!(!link.tick(now + Duration::from_secs(5)));
    assert_eq!(link.state(now).phase, Phase::Pairing);
    t.fake.0.borrow_mut().portal = Some(PortalAnswer::Approved("ok:kunde@example.org".into()));
    assert!(link.tick(now + Duration::from_secs(10)));
    let st = link.state(now);
    assert_eq!(
        (st.phase, st.user.as_str()),
        (Phase::SignedIn, "kunde@example.org")
    );
    assert_eq!(st.number, "UOS-AAAA-0001");
    assert!(st.pairing.is_none());
    assert!(t.relay().exists());
    // no portal code waits any more; signed in, the device asks for the portal's commands at once
    assert!(link.next_wake().is_some_and(|at| at <= Instant::now()));
    // signed in: a second portal sign-in needs a sign-out first
    assert_eq!(
        key(&link.call(portal_start(), now)),
        "accountd.link.signed_in"
    );
}

#[test]
fn a_declined_or_expired_code_ends_the_wait_with_the_reason() {
    let t = T::new(Fake::up());
    let now = Instant::now();
    let mut link = t.link();
    link.call(portal_start(), now).outcome.unwrap();
    t.fake.0.borrow_mut().portal = Some(PortalAnswer::Denied);
    assert!(link.tick(now + Duration::from_secs(5)));
    let st = link.state(now);
    assert_eq!(
        (st.phase, st.error.unwrap().key.as_str()),
        (Phase::SignedOut, "accountd.link.portal_denied")
    );

    link.call(portal_start(), now).outcome.unwrap();
    t.fake.0.borrow_mut().portal = None;
    // the portal away for a moment keeps the code
    t.fake.0.borrow_mut().up = false;
    assert!(!link.tick(now + Duration::from_secs(5)));
    assert_eq!(link.state(now).phase, Phase::Pairing);
    t.fake.0.borrow_mut().up = true;
    assert!(link.tick(now + Duration::from_secs(601)));
    assert_eq!(
        link.state(now).error.unwrap().key,
        "accountd.link.portal_expired"
    );
    // cancel
    link.call(portal_start(), now).outcome.unwrap();
    link.call(LinkCall::PortalCancel, now).outcome.unwrap();
    assert_eq!(link.state(now).phase, Phase::SignedOut);
}

#[test]
fn an_older_account_is_switched_off_until_the_portal_attaches_it() {
    let t = T::new(Fake::up());
    let now = Instant::now();
    let mut link = t.link();
    t.fake
        .0
        .borrow_mut()
        .accounts
        .insert("anas".into(), "pw".into());
    link.call(sign_in("anas", "pw"), now).outcome.unwrap();
    t.fake.0.borrow_mut().unlinked.push("anas".into());
    link.refresh();
    let st = link.state(now);
    assert_eq!(st.phase, Phase::LinkRequired);
    assert_eq!(st.error.unwrap().key, "accountd.link.portal_required");
    // the portal sign-in attaches the account this device is signed in to
    link.call(portal_start(), now).outcome.unwrap();
    t.fake.0.borrow_mut().portal = Some(PortalAnswer::Approved("ok:anas@example.org".into()));
    assert!(link.tick(now + Duration::from_secs(5)));
    let st = link.state(now);
    assert_eq!(
        (st.phase, st.user.as_str()),
        (Phase::SignedIn, "anas@example.org")
    );
    assert_eq!(t.fake.0.borrow().portal_sign_ins, vec!["anas".to_string()]);
}

#[test]
fn an_older_account_on_another_device_is_attached_by_name_and_password() {
    let t = T::new(Fake::up());
    let now = Instant::now();
    let mut link = t.link();
    t.fake
        .0
        .borrow_mut()
        .accounts
        .insert("anas".into(), "pw".into());
    let start = LinkCall::PortalStart(PortalStart {
        user: "anas".into(),
        password: "pw".into(),
    });
    link.call(start, now).outcome.unwrap();
    t.fake.0.borrow_mut().portal = Some(PortalAnswer::Approved("ok:anas@example.org".into()));
    assert!(link.tick(now + Duration::from_secs(5)));
    assert_eq!(link.state(now).phase, Phase::SignedIn);
    assert_eq!(t.fake.0.borrow().portal_sign_ins, vec!["anas".to_string()]);
}
