//! Whose session this is, and signing out (`docs/archiv/architecture/adr-personen.md`): one person at
//! a time, so signing out ends the person's apps; the open ones are named first.

use super::Mobile;

/// What the session and the account service said, and the question before signing out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Session {
    /// Who is in front (`session.state`; `None`: the service has not said).
    pub front: Option<Option<String>>,
    /// How many people have an account (`account.users`).
    pub accounts: usize,
    /// "Sign out?" stands in the power menu.
    pub asks: bool,
}

impl Session {
    /// Whether the power menu offers "Sign out": somebody is signed in, and somebody else has
    /// an account to sign in with.
    pub fn offers_sign_out(&self) -> bool {
        matches!(self.front, Some(Some(_))) && self.accounts > 1
    }
}

/// The apps that show a window, each once (their identifiers).
pub fn open_apps(m: &Mobile) -> Vec<&str> {
    let mut open: Vec<&str> = Vec::new();
    for window in &m.windows {
        if !open.contains(&window.app.as_str()) {
            open.push(&window.app);
        }
    }
    open
}

/// "Sign out" was tapped: `true` when it happens now, `false` when the open apps are named
/// first.
pub fn sign_out(m: &mut Mobile) -> bool {
    let ask = !m.status.session.asks && !open_apps(m).is_empty();
    m.status.session.asks = ask;
    m.power_menu = ask;
    !ask
}
