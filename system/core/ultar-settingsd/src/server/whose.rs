//! Whose values a caller reads and changes (OFFEN-PLAN 1.6). The values in effect are those of
//! the person in front ([`crate::core::Core::set_person`]), and so are the ones every service and
//! every app with a window on the screen reads: whoever sits there uses them. An app that goes on
//! in the background for somebody else who is signed in – the launcher says which and for whom
//! (`launcher.owners`) – reads and changes the values of its own person: it neither learns nor
//! changes what the person in front set.

use super::{spawn, Input};
use std::sync::mpsc::SyncSender;
use ultar_bus::messages::launcher::Owners;
use ultar_bus::messages::session::SessionState;
use ultar_bus::{BusError, Client, Topic};

/// What the services told about the people and their apps.
#[derive(Debug, Default)]
pub(super) struct Whose {
    /// Who is signed in and in front.
    pub(super) session: SessionState,
    /// The apps in the background and whom each runs for.
    pub(super) owners: Owners,
}

impl Whose {
    /// The person not in front whose values count for the bus identity `caller`; `None`: the
    /// values in effect.
    pub(super) fn behind(&self, caller: &str) -> Option<&str> {
        let person = self.owners.of(caller.strip_prefix("app.")?)?;
        let in_front = self.session.user.as_deref() == Some(person);
        let here = self.session.signed_in.iter().any(|p| p == person);
        (here && !in_front).then_some(person)
    }
}

/// Hands every report of topic `T` to the service thread. Without the right to follow it (an
/// older policy) nothing is known of it, and every caller gets the values in effect.
pub(super) fn follow<T: Topic + Send + 'static>(
    bus: &Client,
    name: &str,
    forward: SyncSender<Input>,
    input: fn(T) -> Input,
) -> Result<(), BusError> {
    let Ok(reports) = bus.subscribe::<T>() else {
        return Ok(());
    };
    spawn(name, move || loop {
        match reports.recv() {
            Ok(report) => {
                if forward.send(input(report)).is_err() {
                    break;
                }
            }
            Err(BusError::Lagged(_) | BusError::Malformed | BusError::MessageVersion { .. }) => {}
            Err(_) => break,
        }
    })
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::launcher::AppOwner;

    #[test]
    fn only_a_background_app_of_somebody_signed_in_reads_the_values_behind() {
        let own = |app: &str, person: &str| AppOwner {
            app: app.into(),
            person: person.into(),
        };
        let mut whose = Whose {
            session: SessionState {
                user: Some("bert".into()),
                signed_in: vec!["anna".into(), "bert".into()],
            },
            owners: Owners {
                apps: vec![own("store", "anna"), own("files", "bert"), own("mail", "eva")],
            },
        };
        assert_eq!(whose.behind("app.store"), Some("anna"));
        assert_eq!(whose.behind("app.files"), None, "Bert's own app");
        assert_eq!(whose.behind("app.mail"), None, "Eva signed out");
        assert_eq!(whose.behind("app.editor"), None, "nobody said whose it is");
        assert_eq!(whose.behind("system.shell"), None, "a service of the system");
        // the sign-in screen: Anna's app goes on with her values
        whose.session.user = None;
        assert_eq!(whose.behind("app.store"), Some("anna"));
    }
}
