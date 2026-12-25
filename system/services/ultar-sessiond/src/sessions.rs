//! Who is signed in, without the bus: one person at a time.

use serde::{Deserialize, Serialize};
use ultar_bus::messages::session::{SessionState, MAX_SIGNED_IN};

/// Somebody else's session is in front.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Occupied;

impl std::fmt::Display for Occupied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("somebody else is signed in")
    }
}

impl std::error::Error for Occupied {}

/// Who is signed in (at most [`MAX_SIGNED_IN`]) and in front.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Sessions {
    signed_in: Vec<String>,
    active: Option<String>,
}

impl Sessions {
    /// The bus view.
    pub fn state(&self) -> SessionState {
        SessionState {
            user: self.active.clone(),
            signed_in: self.signed_in.clone(),
        }
    }

    /// The person in front.
    pub fn active(&self) -> Option<&str> {
        self.active.as_deref()
    }

    /// Everybody signed in.
    pub fn signed_in(&self) -> &[String] {
        &self.signed_in
    }

    /// `user` signed in, or came back to their own session. Nobody takes the place of
    /// somebody whose session is in front.
    pub fn sign_in(&mut self, user: &str) -> Result<(), Occupied> {
        if self.active().is_some_and(|front| front != user) {
            return Err(Occupied);
        }
        self.signed_in = vec![user.to_owned()];
        self.active = Some(user.to_owned());
        Ok(())
    }

    /// The session of the person in front ended; who it was.
    pub fn sign_out(&mut self) -> Option<String> {
        self.signed_in.clear();
        self.active.take()
    }

    /// A state read from disk is checked before it is used.
    pub fn is_valid(&self) -> bool {
        self.signed_in.len() <= MAX_SIGNED_IN && self.signed_in.first() == self.active.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_person_at_a_time() {
        let mut s = Sessions::default();
        assert_eq!(s.sign_out(), None);
        s.sign_in("amal").unwrap();
        assert_eq!(s.sign_in("badr"), Err(Occupied), "S-1");
        assert_eq!(s.active(), Some("amal"));
        s.sign_in("amal").unwrap();
        assert_eq!(s.state().signed_in, ["amal"]);
        assert_eq!(s.sign_out().as_deref(), Some("amal"));
        assert_eq!(s.state(), SessionState::default());
        s.sign_in("badr").unwrap();
        assert_eq!(s.signed_in(), ["badr"]);
        assert!(s.is_valid());
    }

    #[test]
    fn a_state_that_cannot_be_is_not_used() {
        let state = |signed_in: &[&str], active: Option<&str>| Sessions {
            signed_in: signed_in.iter().map(|u| (*u).to_owned()).collect(),
            active: active.map(str::to_owned),
        };
        assert!(state(&[], None).is_valid());
        assert!(state(&["a"], Some("a")).is_valid());
        // two people, as a version before this one kept them
        assert!(!state(&["a", "b"], Some("a")).is_valid());
        assert!(!state(&["a"], None).is_valid());
        assert!(!state(&["a"], Some("b")).is_valid());
        assert!(!state(&[], Some("ghost")).is_valid());
        assert!(!Occupied.to_string().is_empty());
    }
}
