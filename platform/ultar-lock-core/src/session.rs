//! Whose session this is (`docs/archiv/architecture/adr-personen.md`, review security S-1). A right
//! password alone never lifts the lock: the session service is asked who may come in. It lets
//! nobody take the place of somebody whose session is in front, and has the person's files put
//! in place before it says yes. Without an answer only the person comes back whose session is
//! in front (`session.state`).

use crate::{LockEffect, LockState, SignInError, Stage};
use ultar_bus::messages::auth::UserInfo;
use ultar_bus::messages::session::SessionOutcome;

impl LockState {
    /// `user` is who they say (the password was right, or a fresh start signs them in by
    /// itself): the session service is asked, and nothing else can be tried meanwhile.
    pub fn opens(&mut self, user: String) -> LockEffect {
        self.stage = Stage::Opening;
        self.error = None;
        self.checking = Some(user.clone());
        LockEffect::SignIn { user }
    }

    /// The answer of the session service (`None`: it did not answer).
    pub fn came(&mut self, outcome: Option<SessionOutcome>) -> Option<LockEffect> {
        if self.stage != Stage::Opening {
            return None;
        }
        let user = self.checking.take()?;
        let own = self.owner.as_ref() == Some(&user);
        self.error = match outcome {
            Some(SessionOutcome::Done) => None,
            None if own => None,
            Some(SessionOutcome::Occupied) => Some(SignInError::OtherUser),
            Some(SessionOutcome::Files) => Some(SignInError::Files),
            Some(SessionOutcome::Refused) if self.prefs.parental => Some(SignInError::OutsideHours),
            _ => Some(SignInError::NoService),
        };
        if self.error.is_some() {
            self.stage = Stage::SignIn;
            return None;
        }
        // (still `Opening`: nothing can be typed until the lock is lifted)
        self.owner = Some(user);
        Some(LockEffect::Unlock)
    }

    /// Whether the lock may lift for the person who was let in: the shell shows their desktop
    /// (`shown`, as `shell.person` said last). One that does not come must not keep them out, so
    /// a `late` one is not waited for – unless it still shows the desktop of somebody else.
    pub fn may_lift(&self, shown: Option<&str>, late: bool) -> bool {
        shown == self.owner.as_deref() || (late && shown.is_none())
    }

    /// Who is in front now (`session.state`); the person whose session just ended.
    pub fn in_front(&mut self, front: Option<&str>) -> Option<String> {
        let before = std::mem::replace(&mut self.owner, front.map(str::to_owned));
        before.filter(|_| front.is_none())
    }

    /// The session of `left` ended: whoever comes next signs in. Where several people have an
    /// account their cards show at once, one of the others chosen (whoever chose one already
    /// keeps it).
    pub fn next_person(&mut self, before: &str) {
        if self.users.len() < 2 || !self.prefs.list_on_login || self.busy() {
            return;
        }
        if self.user.as_ref().is_none_or(|u| u.name == before) {
            self.user = self.users.iter().find(|u| u.name != before).cloned();
        }
        self.show_sign_in();
    }

    /// Whether the sign-in offers the accounts to choose from: only while nobody is signed in –
    /// a locked session is its owner's, nobody else could come in.
    pub fn offers_people(&self) -> bool {
        self.owner.is_none() && self.users.len() > 1 && self.prefs.list_on_login
    }

    /// Whether the sign-in asks for a name: nobody is signed in, several people have an account,
    /// and the accounts are not to be listed (`users.list_on_login`).
    pub fn asks_name(&self) -> bool {
        self.owner.is_none() && self.users.len() > 1 && !self.prefs.list_on_login
    }

    /// Whoever signs in typed `name`: their account's, or the one that is shown for it. A name
    /// that nobody has is checked all the same, and answered like a wrong password.
    pub fn name_typed(&mut self, name: &str) {
        let account = name.to_lowercase();
        let known = |u: &&UserInfo| u.name == account || u.display_name == name;
        let user = self.users.iter().find(known).cloned();
        self.user = Some(user.unwrap_or_else(|| UserInfo {
            name: account.clone(),
            display_name: name.to_owned(),
            has_pin: false,
            admin: false,
        }));
    }

    /// Whether a PIN is offered beside the password. Where a name is typed it always is: the
    /// screen does not say which account has one.
    pub fn offers_pin(&self) -> bool {
        self.asks_name() || self.user.as_ref().is_some_and(|u| u.has_pin)
    }

    /// Whether other people have an account here who wait for the person in front to sign out.
    pub fn others_wait(&self) -> bool {
        self.owner.is_some() && self.users.len() > 1
    }

    /// A password is checked, or the person's files are put in place: nothing can be tried.
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Checking | Stage::Opening)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::auth::{Outcome as AuthOutcome, Secret, UserInfo};

    fn user(name: &str) -> UserInfo {
        UserInfo {
            name: name.into(),
            display_name: name.into(),
            has_pin: false,
            admin: name == "anas",
        }
    }

    /// Locked, `leila` typed her right password.
    fn right_password(owner: Option<&str>) -> LockState {
        let mut s = LockState {
            user: Some(user("leila")),
            users: vec![user("anas"), user("leila")],
            owner: owner.map(str::to_owned),
            ..LockState::default()
        };
        s.locked();
        s.show_sign_in();
        assert!(s.submit(Secret::new("pw".into()), 0, 720).is_some());
        let asked = s.verified(Some(AuthOutcome::Granted), 0);
        let who = "leila".to_owned();
        assert_eq!(asked, Some(LockEffect::SignIn { user: who }));
        assert_eq!(s.stage, Stage::Opening, "the lock is not lifted yet");
        s
    }

    #[test]
    fn the_session_service_decides_and_nothing_else() {
        for (outcome, error) in [
            (SessionOutcome::Occupied, SignInError::OtherUser),
            (SessionOutcome::Files, SignInError::Files),
            (SessionOutcome::Unavailable, SignInError::NoService),
            (SessionOutcome::Unknown, SignInError::NoService),
            (SessionOutcome::Refused, SignInError::NoService),
            (SessionOutcome::Invalid, SignInError::NoService),
        ] {
            let mut s = right_password(None);
            assert_eq!(s.came(Some(outcome)), None, "{outcome:?}");
            assert_eq!((s.stage, s.error), (Stage::SignIn, Some(error)));
            assert_eq!(s.owner, None);
        }
        let mut s = right_password(None);
        assert_eq!(s.came(Some(SessionOutcome::Done)), Some(LockEffect::Unlock));
        assert_eq!(s.owner.as_deref(), Some("leila"));
        assert_eq!(s.stage, Stage::Opening, "nothing to type any more");
        assert_eq!(s.came(Some(SessionOutcome::Done)), None, "asked once");
        // her own window is closed (`users.parental`)
        let mut s = right_password(None);
        s.prefs.parental = true;
        assert_eq!(s.came(Some(SessionOutcome::Refused)), None);
        assert_eq!(s.error, Some(SignInError::OutsideHours));
    }

    /// Without the session service only the person comes back whose session it is.
    #[test]
    fn without_an_answer_only_the_owner_comes_back() {
        for (owner, back) in [(Some("leila"), true), (Some("anas"), false), (None, false)] {
            let mut s = right_password(owner);
            let effect = s.came(None);
            assert_eq!(effect, back.then_some(LockEffect::Unlock), "{owner:?}");
            assert_eq!(s.error.is_none(), back);
        }
    }

    #[test]
    fn the_lock_never_lifts_over_the_desktop_of_somebody_else() {
        let mut s = right_password(None);
        assert!(s.came(Some(SessionOutcome::Done)).is_some());
        for late in [false, true] {
            assert!(s.may_lift(Some("leila"), late));
            assert!(!s.may_lift(Some("anas"), late), "his is still there");
            assert_eq!(s.may_lift(None, late), late, "a shell that does not come");
        }
    }

    /// `users.list_on_login` off: everybody with an account still comes in, by name, and the
    /// screen says nothing about the accounts.
    #[test]
    fn where_the_accounts_are_not_listed_the_name_is_typed() {
        let mut s = LockState {
            users: vec![user("anas"), user("leila")],
            ..LockState::default()
        };
        s.users[1].display_name = "ليلى".into();
        assert!(!s.asks_name(), "they are listed");
        s.prefs.list_on_login = false;
        s.prefs.parental = true;
        s.locked();
        s.show_sign_in();
        assert!(s.asks_name() && s.offers_pin() && !s.offers_people());
        let night = 23 * 60;
        for (typed, account) in [("Leila", "leila"), ("ليلى", "leila"), ("samer", "samer")] {
            s.name_typed(typed);
            let checked = s.submit(Secret::new("pw".into()), 0, night);
            let Some(LockEffect::Verify { user, .. }) = checked else {
                panic!("{typed}: {checked:?}");
            };
            assert_eq!(user, account);
            assert_eq!(s.verified(None, 0), None);
        }
        // a session is its owner's, and one account needs no name
        s.owner = Some("anas".into());
        assert!(!s.asks_name() && !s.offers_pin());
        s.owner = None;
        s.users.truncate(1);
        assert!(!s.asks_name());
    }

    #[test]
    fn after_a_session_ended_the_others_are_offered() {
        let mut s = LockState {
            users: vec![user("anas"), user("leila")],
            ..LockState::default()
        };
        assert_eq!(s.in_front(Some("anas")), None);
        assert_eq!(s.owner.as_deref(), Some("anas"));
        s.locked();
        assert_eq!(s.in_front(None).as_deref(), Some("anas"));
        s.next_person("anas");
        assert_eq!(s.stage, Stage::SignIn);
        assert_eq!(s.user.as_ref().map(|u| u.name.as_str()), Some("leila"));
        assert_eq!(s.in_front(None), None, "said once");
        assert!(s.offers_people() && !s.others_wait());
        s.in_front(Some("leila"));
        assert!(!s.offers_people() && s.others_wait(), "her session");
        // one account: the cover, as at a start
        let mut one = LockState {
            users: vec![user("anas")],
            ..LockState::default()
        };
        one.locked();
        one.next_person("anas");
        assert_eq!(one.stage, Stage::Cover);
        // somebody is signing in already: not disturbed
        let mut busy = right_password(None);
        busy.next_person("anas");
        assert_eq!(busy.stage, Stage::Opening);
    }
}
