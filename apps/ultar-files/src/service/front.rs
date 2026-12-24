//! What the person opens from a Files window comes up with the keyboard: the start carries the
//! compositor's activation token for the click or key (`UiWindow::activation_token`). Without one
//! the editor, a player or the Store opened inactive, and the keys stayed with Files.

use super::{LauncherPort, PortError};

/// A launcher port that buys a token with the person's last action when it starts an app.
pub struct Fronted<L, B> {
    launcher: L,
    buy: B,
    /// Bought for a start that failed: still good for what is opened in its place (the Store's
    /// page of an app that is not installed). One action buys one token.
    unused: Option<u64>,
}

impl<L: LauncherPort, B: FnMut() -> Option<u64>> Fronted<L, B> {
    /// `buy` asks the window for a token (`None`: refused, the app opens inactive).
    pub fn new(launcher: L, buy: B) -> Fronted<L, B> {
        Fronted {
            launcher,
            buy,
            unused: None,
        }
    }

    fn token(&mut self) -> Option<u64> {
        (self.buy)().or_else(|| self.unused.take())
    }

    fn done(&mut self, token: Option<u64>, end: Result<(), PortError>) -> Result<(), PortError> {
        self.unused = token.filter(|_| end.is_err());
        end
    }
}

impl<L: LauncherPort, B: FnMut() -> Option<u64>> LauncherPort for Fronted<L, B> {
    fn resolve(&mut self, uri: &str) -> Result<Option<String>, PortError> {
        self.launcher.resolve(uri)
    }

    fn open(&mut self, app: &str, uri: &str, token: Option<u64>) -> Result<(), PortError> {
        let token = token.or_else(|| self.token());
        let end = self.launcher.open(app, uri, token);
        self.done(token, end)
    }

    fn start(&mut self, app: &str, token: Option<u64>) -> Result<(), PortError> {
        let token = token.or_else(|| self.token());
        let end = self.launcher.start(app, token);
        self.done(token, end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Knows no app but the Store; remembers what was started with which token.
    #[derive(Default)]
    struct OnlyStore(Vec<(String, Option<u64>)>);

    impl LauncherPort for OnlyStore {
        fn resolve(&mut self, _: &str) -> Result<Option<String>, PortError> {
            Ok(None)
        }

        fn open(&mut self, app: &str, _: &str, token: Option<u64>) -> Result<(), PortError> {
            self.start(app, token)
        }

        fn start(&mut self, app: &str, token: Option<u64>) -> Result<(), PortError> {
            self.0.push((app.to_owned(), token));
            if app == "store" {
                Ok(())
            } else {
                Err(PortError::NotInstalled)
            }
        }
    }

    /// One action, one token: the app that is not installed does not use it up, the Store's page
    /// opened in its place gets it; the next action buys its own.
    #[test]
    fn a_start_carries_the_token_of_the_persons_action() {
        let mut actions = vec![None, Some(8), None, Some(7)];
        let buy = || actions.pop().flatten();
        let mut port = Fronted::new(OnlyStore::default(), buy);
        let open = |port: &mut Fronted<_, _>, app| LauncherPort::open(port, app, "files://a", None);
        assert_eq!(open(&mut port, "editor"), Err(PortError::NotInstalled));
        assert_eq!(open(&mut port, "store"), Ok(()));
        assert_eq!(port.start("store", None), Ok(()));
        // refused, and nothing is left over from before
        assert_eq!(open(&mut port, "store"), Ok(()));
        let seen = [
            ("editor", Some(7)),
            ("store", Some(7)),
            ("store", Some(8)),
            ("store", None),
        ];
        let seen = seen.map(|(app, token)| (app.to_owned(), token));
        assert_eq!(port.launcher.0, seen);
    }
}
