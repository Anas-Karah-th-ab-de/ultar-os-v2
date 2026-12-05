use super::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use ultar_bus::messages::account_service::{
    AccountService, ChangePassword, Create, Delete, DeviceRemove, PortalStart, SetServer,
    SetService, SignIn,
};

/// An account server in memory: accounts, one device per sign-in, reachable or not.
#[derive(Default)]
struct World {
    up: bool,
    accounts: HashMap<String, String>,
    tokens: HashMap<String, String>,
    devices: Vec<(String, String)>,
    removed: Vec<String>,
    next: u32,
    /// What the portal answers to a question.
    portal: Option<PortalAnswer>,
    /// Accounts from before the portal, switched off until linked.
    unlinked: Vec<String>,
    /// Older account each portal sign-in attached (or created).
    portal_sign_ins: Vec<String>,
    /// Paid functions of every account.
    features: Vec<(String, u64)>,
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<World>>);

impl Fake {
    fn up() -> Self {
        let f = Fake::default();
        f.0.borrow_mut().up = true;
        f
    }
    fn token(&self, user: &str) -> String {
        let mut w = self.0.borrow_mut();
        w.next += 1;
        let t = format!("t{}", w.next);
        w.tokens.insert(t.clone(), user.to_owned());
        t
    }
    fn reach(&self) -> Result<(), LinkError> {
        if self.0.borrow().up {
            Ok(())
        } else {
            Err(LinkError::Unreachable)
        }
    }
    fn user_of(&self, token: &str) -> Result<String, LinkError> {
        self.reach()?;
        self.0
            .borrow()
            .tokens
            .get(token)
            .cloned()
            .ok_or(LinkError::SessionEnded)
    }
}

impl Server for Fake {
    fn health(&self, server: &str) -> Result<(), LinkError> {
        self.reach()?;
        if server == "nobody.example" {
            return Err(LinkError::Unreachable);
        }
        Ok(())
    }
    fn login(&self, _: &str, user: &str, password: &str) -> Result<String, LinkError> {
        self.reach()?;
        if self.0.borrow().accounts.get(user).map(String::as_str) != Some(password) {
            return Err(LinkError::WrongPassword);
        }
        Ok(self.token(user))
    }
    fn register(&self, _: &str, user: &str, password: &str) -> Result<String, LinkError> {
        self.reach()?;
        if self.0.borrow().accounts.contains_key(user) {
            return Err(LinkError::NameTaken);
        }
        self.0
            .borrow_mut()
            .accounts
            .insert(user.to_owned(), password.to_owned());
        Ok(self.token(user))
    }
    fn enroll(&self, _: &str, token: &str, name: &str) -> Result<Enrolled, LinkError> {
        let user = self.user_of(token)?;
        if self.0.borrow().unlinked.contains(&user) {
            return Err(LinkError::PortalRequired);
        }
        let mut w = self.0.borrow_mut();
        if !w.devices.iter().any(|(id, _)| id == "me") {
            w.devices.push(("me".into(), name.into()));
        }
        Ok(Enrolled {
            number: "UOS-AAAA-0001".into(),
            device_token: format!("device-{token}"),
        })
    }
    fn devices(&self, _: &str, token: &str) -> Result<Vec<RemoteDevice>, LinkError> {
        self.user_of(token)?;
        Ok(self
            .0
            .borrow()
            .devices
            .iter()
            .map(|(id, name)| RemoteDevice {
                id: id.clone(),
                name: name.clone(),
                current: id == "me",
                last_seen: 7,
            })
            .collect())
    }
    fn change_password(
        &self,
        _: &str,
        token: &str,
        old: &str,
        new: &str,
    ) -> Result<String, LinkError> {
        let user = self.user_of(token)?;
        if self.0.borrow().accounts.get(&user).map(String::as_str) != Some(old) {
            return Err(LinkError::WrongPassword);
        }
        let mut w = self.0.borrow_mut();
        w.accounts.insert(user.clone(), new.to_owned());
        w.tokens.clear();
        drop(w);
        Ok(self.token(&user))
    }
    fn signal_hello(&self, _: &str) -> Result<String, LinkError> {
        self.reach()?;
        Ok("hello".into())
    }
    fn signal_answer(&self, _: &str, c: &str) -> Result<String, LinkError> {
        self.reach()?;
        Ok(format!("answer:{c}"))
    }
    fn device_key(&self) -> Result<[u8; 32], LinkError> {
        Ok([9; 32])
    }
    fn sign(&self, m: &[u8]) -> Result<Vec<u8>, LinkError> {
        Ok(m.to_vec())
    }
    fn turn(&self, _: &str, token: &str) -> Result<(String, String, String), LinkError> {
        self.user_of(token)?;
        Ok(("194.62.29.64:3478".into(), "1:ab".into(), "pw".into()))
    }
    fn remove_device(&self, _: &str, token: &str, device: &str) -> Result<(), LinkError> {
        self.user_of(token)?;
        let mut w = self.0.borrow_mut();
        w.devices.retain(|(id, _)| id != device);
        w.removed.push(device.to_owned());
        Ok(())
    }
    fn features(&self, _: &str, token: &str) -> Result<Vec<(String, u64)>, LinkError> {
        self.user_of(token)?;
        Ok(self.0.borrow().features.clone())
    }
    fn portal_start(&self, portal: &str, name: &str) -> Result<PortalCode, LinkError> {
        self.reach()?;
        assert_eq!((portal, name), (DEFAULT_PORTAL, "Laptop"));
        Ok(PortalCode {
            device_code: "geheim".into(),
            user_code: "ACDE-FGHJ".into(),
            url: "https://code-craft.tech/portal/ultar-verbinden".into(),
            url_complete: "https://code-craft.tech/portal/ultar-verbinden?code=ACDE-FGHJ".into(),
            expires_in: 600,
            interval: 5,
        })
    }
    fn portal_poll(&self, _: &str, device_code: &str) -> Result<PortalAnswer, LinkError> {
        self.reach()?;
        assert_eq!(device_code, "geheim");
        Ok(self
            .0
            .borrow()
            .portal
            .clone()
            .unwrap_or(PortalAnswer::Pending))
    }
    fn portal_sign_in(
        &self,
        _: &str,
        assertion: &str,
        older_token: Option<&str>,
        user: &str,
        password: &str,
    ) -> Result<(String, String), LinkError> {
        self.reach()?;
        let email = assertion
            .strip_prefix("ok:")
            .ok_or(LinkError::PortalRejected)?;
        let account = match older_token {
            Some(t) => self.user_of(t)?,
            None if !user.is_empty() => {
                if self.0.borrow().accounts.get(user).map(String::as_str) != Some(password) {
                    return Err(LinkError::WrongPassword);
                }
                user.to_owned()
            }
            None => email.to_owned(),
        };
        let mut w = self.0.borrow_mut();
        w.unlinked.retain(|u| *u != account);
        w.portal_sign_ins.push(account.clone());
        drop(w);
        Ok((self.token(&account), email.to_owned()))
    }
}

struct T {
    dir: tempfile::TempDir,
    fake: Fake,
}

impl T {
    fn new(fake: Fake) -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            fake,
        }
    }
    fn relay(&self) -> PathBuf {
        self.dir.path().join("relay/relay.token")
    }
    fn link(&self) -> Link<Fake> {
        let store = Store::new(self.dir.path(), Some(self.relay()), None);
        Link::open(self.fake.clone(), DEFAULT_SERVER, store, "Laptop", "laptop")
    }
}

fn sign_in(user: &str, password: &str) -> LinkCall {
    LinkCall::SignIn(SignIn {
        user: user.into(),
        password: password.into(),
    })
}

fn key(r: &Reply) -> String {
    r.outcome.clone().unwrap_err().reason.key
}

#[test]
fn creating_an_account_signs_in_registers_the_device_and_hands_the_relay_its_token() {
    let t = T::new(Fake::up());
    let now = Instant::now();
    let mut link = t.link();
    assert_eq!(link.state(now).phase, Phase::SignedOut);
    assert_eq!(link.state(now).server, DEFAULT_SERVER);
    let create = LinkCall::Create(Create {
        user: "anas".into(),
        password: "secret-1".into(),
        email: None,
    });
    let st = link.call(create, now).outcome.unwrap();
    assert_eq!(
        (st.phase, st.user.as_str(), st.number.as_str()),
        (Phase::SignedIn, "anas", "UOS-AAAA-0001")
    );
    assert_eq!(st.devices.len(), 1);
    assert!(st.devices[0].this_device);
    assert_eq!(st.devices[0].kind, "laptop");
    assert_eq!(std::fs::read_to_string(t.relay()).unwrap(), "device-t1");
    // a second start knows the account and asks the server again
    drop(link);
    let mut again = t.link();
    assert_eq!(again.state(now).phase, Phase::Offline);
    again.refresh();
    let st = again.state(now);
    assert_eq!((st.phase, st.user.as_str()), (Phase::SignedIn, "anas"));
    // signing out forgets the token and the relay's token
    let st = again.call(LinkCall::SignOut, now).outcome.unwrap();
    assert_eq!((st.phase, st.user.as_str()), (Phase::SignedOut, ""));
    assert!(!t.relay().exists());
    assert_eq!(t.link().state(now).phase, Phase::SignedOut);
}

#[test]
fn only_a_wrong_password_uses_up_attempts_and_then_sign_in_waits() {
    let t = T::new(Fake::default());
    let now = Instant::now();
    let mut link = t.link();
    // server away: no attempt used
    let r = link.call(sign_in("anas", "x"), now);
    assert_eq!(key(&r), "accountd.link.unreachable");
    assert_eq!(link.state(now).attempts_remaining, SIGN_IN_ATTEMPTS);
    t.fake.0.borrow_mut().up = true;
    t.fake
        .0
        .borrow_mut()
        .accounts
        .insert("anas".into(), "right".into());
    for left in (1..SIGN_IN_ATTEMPTS).rev() {
        let r = link.call(sign_in("anas", "wrong"), now);
        assert_eq!(key(&r), "accountd.link.wrong_password");
        assert_eq!(link.state(now).attempts_remaining, left);
    }
    link.call(sign_in("anas", "wrong"), now);
    let st = link.state(now);
    assert_eq!((st.phase, st.locked_minutes), (Phase::Locked, LOCK_MINUTES));
    assert_eq!(
        key(&link.call(sign_in("anas", "right"), now)),
        "accountd.link.locked"
    );
    let later = now + Duration::from_secs(u64::from(LOCK_MINUTES) * 60 + 1);
    let st = link.call(sign_in("anas", "right"), later).outcome.unwrap();
    assert_eq!(
        (st.phase, st.attempts_remaining),
        (Phase::SignedIn, SIGN_IN_ATTEMPTS)
    );
}

#[test]
fn services_and_the_server_follow_the_rules() {
    let t = T::new(Fake::up());
    let now = Instant::now();
    let mut link = t.link();
    let calls = LinkCall::SetService(SetService {
        service: AccountService::Calls,
        on: true,
    });
    assert_eq!(
        key(&link.call(calls.clone(), now)),
        "accountd.link.needs_account"
    );
    // another server: checked before it is kept
    let bad = LinkCall::SetServer(SetServer {
        server: "nobody.example".into(),
    });
    assert_eq!(key(&link.call(bad, now)), "accountd.link.unreachable");
    let odd = LinkCall::SetServer(SetServer {
        server: "a b".into(),
    });
    assert_eq!(key(&link.call(odd, now)), "accountd.link.rejected");
    let own = LinkCall::SetServer(SetServer {
        server: "Cloud.Example".into(),
    });
    assert_eq!(link.call(own, now).outcome.unwrap().server, "cloud.example");
    t.fake
        .0
        .borrow_mut()
        .accounts
        .insert("anas".into(), "old".into());
    link.call(sign_in("anas", "old"), now).outcome.unwrap();
    assert_eq!(
        key(&link.call(sign_in("anas", "old"), now)),
        "accountd.link.signed_in"
    );
    // calls are bought in the portal: not yet, then bought
    assert_eq!(
        key(&link.call(calls.clone(), now)),
        "accountd.link.not_purchased"
    );
    t.fake.0.borrow_mut().features = vec![("calls".into(), u64::MAX)];
    link.refresh();
    let st = link.call(calls, now).outcome.unwrap();
    assert_eq!(st.services, vec![AccountService::Calls]);
}

#[test]
fn the_password_and_the_devices_change_on_the_server() {
    let t = T::new(Fake::up());
    let now = Instant::now();
    let mut link = t.link();
    t.fake
        .0
        .borrow_mut()
        .accounts
        .insert("anas".into(), "old".into());
    link.call(sign_in("anas", "old"), now).outcome.unwrap();
    // the password: a wrong old one changes nothing; the new one keeps the device signed in
    let wrong = LinkCall::ChangePassword(ChangePassword {
        old: "nope".into(),
        new: "new".into(),
    });
    assert_eq!(key(&link.call(wrong, now)), "accountd.link.wrong_password");
    let right = LinkCall::ChangePassword(ChangePassword {
        old: "old".into(),
        new: "new".into(),
    });
    assert_eq!(
        link.call(right, now).outcome.unwrap().phase,
        Phase::SignedIn
    );
    assert!(std::fs::read_to_string(t.relay())
        .unwrap()
        .starts_with("device-"));
    // another device goes; this one leaves only by signing out
    t.fake
        .0
        .borrow_mut()
        .devices
        .push(("tab".into(), "Tablet".into()));
    let gone = LinkCall::DeviceRemove(DeviceRemove {
        device: "tab".into(),
    });
    link.refresh();
    assert_eq!(link.state(now).devices.len(), 2);
    assert_eq!(link.call(gone, now).outcome.unwrap().devices.len(), 1);
    let me = LinkCall::DeviceRemove(DeviceRemove {
        device: "me".into(),
    });
    assert_eq!(key(&link.call(me, now)), "accountd.link.not_offered");
    let delete = LinkCall::Delete(Delete {
        password: "new".into(),
    });
    assert_eq!(key(&link.call(delete, now)), "accountd.link.not_offered");
}

#[test]
fn a_session_the_server_ended_signs_the_device_out_with_the_reason() {
    let t = T::new(Fake::up());
    let now = Instant::now();
    let mut link = t.link();
    t.fake
        .0
        .borrow_mut()
        .accounts
        .insert("anas".into(), "pw".into());
    link.call(sign_in("anas", "pw"), now).outcome.unwrap();
    t.fake.0.borrow_mut().tokens.clear();
    link.refresh();
    let st = link.state(now);
    assert_eq!(st.phase, Phase::SignedOut);
    assert_eq!(st.error.unwrap().key, "accountd.link.session_ended");
    assert!(!t.relay().exists());
    // server away while signed in: offline, nothing lost
    link.call(sign_in("anas", "pw"), now).outcome.unwrap();
    t.fake.0.borrow_mut().up = false;
    link.refresh();
    let st = link.state(now);
    assert_eq!((st.phase, st.user.as_str()), (Phase::Offline, "anas"));
    assert!(t.relay().exists());
}

#[test]
fn every_link_method_is_known() {
    for m in [
        "status",
        "sign_in",
        "sign_out",
        "create",
        "set_server",
        "set_service",
        "change_password",
        "delete",
        "device_sign_out",
        "device_remove",
        "portal_start",
        "portal_cancel",
    ] {
        assert!(is_link_method(m), "{m}");
    }
    assert!(!is_link_method("user_create"));
}

#[test]
fn the_call_service_gets_proofs_and_signatures_never_the_key() {
    use ultar_bus::messages::account_device::{DeviceAnswer, CALL_SIGN_LABEL};
    let t = T::new(Fake::up());
    let now = Instant::now();
    let mut link = t.link();
    let refused = link.device(DeviceCall::Key).outcome.unwrap_err();
    assert_eq!(refused.reason.key, "accountd.link.needs_account");
    t.fake
        .0
        .borrow_mut()
        .accounts
        .insert("anas".into(), "pw".into());
    link.call(sign_in("anas", "pw"), now).outcome.unwrap();
    assert_eq!(
        link.device(DeviceCall::Key).outcome,
        Ok(DeviceAnswer::Key([9; 32]))
    );
    // what gets signed is always the call label and the 32-byte hash
    let Ok(DeviceAnswer::Signature(signed)) = link.device(DeviceCall::SignCall([7; 32])).outcome
    else {
        panic!("no signature")
    };
    assert_eq!(signed, [CALL_SIGN_LABEL, &[7; 32]].concat());
    assert_eq!(
        link.device(DeviceCall::Answer("c".into())).outcome,
        Ok(DeviceAnswer::Frame("answer:c".into()))
    );
    let long = DeviceCall::Answer("x".repeat(5000));
    assert_eq!(
        link.device(long).outcome.unwrap_err().reason.key,
        "accountd.link.rejected"
    );
    let turn = link.device(DeviceCall::Turn).outcome.unwrap();
    assert!(matches!(turn, DeviceAnswer::Turn { ref server, .. } if server == "194.62.29.64:3478"));
    assert!(is_device_method("device_sign_call") && !is_device_method("sign_in"));
}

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
    assert_eq!(link.next_wake(), None);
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

#[test]
fn vpn_and_calls_switch_on_only_while_bought_and_the_vpn_starts_off() {
    let t = T::new(Fake::up());
    let now = Instant::now();
    let mut link = t.link();
    t.fake
        .0
        .borrow_mut()
        .accounts
        .insert("anas".into(), "pw".into());
    link.call(sign_in("anas", "pw"), now).outcome.unwrap();
    let st = link.state(now);
    assert!(
        st.services.is_empty(),
        "nothing on after sign-in, VPN included"
    );
    let vpn = |on| {
        LinkCall::SetService(SetService {
            service: AccountService::Vpn,
            on,
        })
    };
    assert_eq!(
        key(&link.call(vpn(true), now)),
        "accountd.link.not_purchased"
    );
    // bought: the refresh brings the function, now it can be switched on
    let far = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3600;
    t.fake.0.borrow_mut().features = vec![("vpn".into(), far)];
    link.refresh();
    link.call(vpn(true), now).outcome.unwrap();
    let st = link.state(now);
    assert_eq!(st.services, vec![AccountService::Vpn]);
    assert!(st.has_feature("vpn", far - 10));
    // ran out: the VPN counts as off even though it was switched on
    t.fake.0.borrow_mut().features = vec![("vpn".into(), 1)];
    link.refresh();
    assert!(link.state(now).services.is_empty());
}
