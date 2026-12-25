//! Asking the person about a device that wants PCIe ([`crate::external`]): a notification with two buttons, and its
//! answer. A yes counts only from somebody who is signed in with the screen unlocked – else whoever stands in front of a
//! locked computer could plug something in and allow it. What is plugged in meanwhile is asked about after unlocking.

use crate::daemon::Daemon;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::device_external::{ExternalDevice, ExternalDevices};
use ultar_bus::messages::lock::LockStatus;
use ultar_bus::messages::notify::{
    Action, Body, Category, Dismiss, InvokedHint, Post, TakeInvoked, Urgency,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::{BusError, Client, RawEvent, Text, TextArg, Topic};
use ultar_service::log::{Level, Record};
use ultar_sys::Bell;

/// Sender name of the notification (the shell names it).
pub const APP_ID: &str = "org.ultar.devd";
/// The buttons.
pub const ALLOW: &str = "allow";
/// Not this time.
pub const DENY: &str = "deny";
/// How long the notification service may take to answer.
const WAIT: Duration = Duration::from_secs(2);

/// The question about `device`.
pub fn question(device: &ExternalDevice) -> Post {
    let title = match device.name.as_str() {
        "" => Text::key("devd.external.title.unnamed"),
        name => Text::key("devd.external.title").with(TextArg::Verbatim(name.to_owned())),
    };
    let button = |id: &str| Action {
        id: id.to_owned(),
        label: Text::key(&format!("devd.external.{id}")),
    };
    Post {
        urgency: Urgency::Normal,
        category: Category::System,
        app_id: APP_ID.to_owned(),
        title,
        body: Body::Localized(Text::key("devd.external.body")),
        actions: vec![button(ALLOW), button(DENY)],
    }
}

/// The bus side of asking: what the daemon hears, and its bell.
pub struct Asker {
    client: Client,
    heard: Receiver<RawEvent>,
    bell: Arc<Bell>,
    somebody: bool,
    locked: bool,
}

/// Hands everything on `topic` to the daemon's loop until the connection ends.
fn follow(
    client: &Client,
    topic: &str,
    out: Sender<RawEvent>,
    bell: Arc<Bell>,
) -> Result<(), BusError> {
    let events = client.subscribe_pattern(topic)?;
    std::thread::spawn(move || loop {
        let more = match events.recv() {
            Ok(event) => out.send(event).is_ok(),
            // (what was lost was a state that comes again, or a button that is still there to be taken)
            Err(BusError::Lagged(_)) => true,
            Err(_) => false,
        };
        bell.ring();
        if !more {
            return;
        }
    });
    Ok(())
}

impl Asker {
    /// Listens on `client` for answers and for the state of the screen.
    pub fn new(client: Client) -> Result<Self, BusError> {
        let bell = Bell::new().map_err(|e| BusError::Io(std::io::Error::from_raw_os_error(e.0)))?;
        let bell = Arc::new(bell);
        let (out, heard) = std::sync::mpsc::channel();
        for topic in [SessionState::TOPIC, LockStatus::TOPIC, InvokedHint::TOPIC] {
            follow(&client, topic, out.clone(), bell.clone())?;
        }
        Ok(Self {
            client,
            heard,
            bell,
            somebody: false,
            locked: false,
        })
    }

    /// Rings when something was heard.
    pub fn bell(&self) -> &Bell {
        &self.bell
    }

    /// Somebody is signed in and the screen is not locked.
    fn present(&self) -> bool {
        self.somebody && !self.locked
    }

    /// Takes in what was heard; `true`: a button of ours was pressed.
    fn hear(&mut self) -> bool {
        self.bell.quiet();
        let mut pressed = false;
        while let Ok(event) = self.heard.try_recv() {
            if let Ok(state) = event.decode::<SessionState>() {
                self.somebody = state.user.is_some();
            } else if let Ok(state) = event.decode::<LockStatus>() {
                self.locked = state.locked;
            } else if let Ok(hint) = event.decode::<InvokedHint>() {
                pressed |= hint.sender == self.client.identity();
            }
        }
        pressed
    }
}

impl Daemon {
    /// Asks through `client` from now on ([`Daemon::serve`]).
    pub fn ask_through(&mut self, client: Client) -> Result<(), BusError> {
        self.asker = Some(Asker::new(client)?);
        Ok(())
    }

    /// One step: what was heard, what the kernel lists now, what is to be asked. `true`: a question could not be put (the
    /// notification service is not there yet) and is to be tried again soon.
    pub(crate) fn external_step(&mut self) -> bool {
        let Some(mut asker) = self.asker.take() else {
            return false;
        };
        if asker.hear() {
            self.pressed(&asker);
        }
        let changes = self.external.look();
        for id in changes.withdraw {
            let _ = asker.client.call(&Dismiss { id }, WAIT);
        }
        let mut open = false;
        for device in changes.ask.iter().filter(|_| asker.present()) {
            match asker.client.call(&question(device), WAIT) {
                Ok(reply) => self.external.asked(&device.id, reply.id),
                Err(_) => open = true,
            }
        }
        if changes.changed {
            let devices = self.external.list();
            self.sink.external(&ExternalDevices { devices });
        }
        self.asker = Some(asker);
        open
    }

    /// Buttons of the questions were pressed.
    fn pressed(&mut self, asker: &Asker) {
        let taken = asker.client.call(&TakeInvoked {}, WAIT).map(|r| r.invoked);
        for press in taken.unwrap_or_default() {
            let Some(id) = self.external.answered(press.id) else {
                continue;
            };
            let yes = press.action == ALLOW;
            if yes && !asker.present() {
                self.external.ask_again(&id);
                continue;
            }
            let done = !yes || self.external.allow(&id).is_ok();
            let event = if yes {
                "devd.external_allowed"
            } else {
                "devd.external_denied"
            };
            self.log_external(event, &id, done);
        }
    }

    pub(crate) fn log_external(&self, event: &'static str, id: &str, done: bool) {
        let level = if done { Level::Info } else { Level::Warn };
        let record = Record::new(level, event).id_or_invalid("device", id);
        self.logger.emit(record.count("done", u64::from(done)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::device_external::ExternalState;

    #[test]
    fn the_question_names_the_device_as_data_and_offers_yes_and_no() {
        let mut device = ExternalDevice {
            id: "8087578600000001".into(),
            name: "Example Dock".into(),
            hardware: None,
            state: ExternalState::Waiting,
        };
        let post = question(&device);
        assert_eq!(post.title.key, "devd.external.title");
        assert_eq!(post.title.args, [TextArg::Verbatim("Example Dock".into())]);
        let ids: Vec<&str> = post.actions.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, [ALLOW, DENY]);
        device.name.clear();
        assert_eq!(
            question(&device).title,
            Text::key("devd.external.title.unnamed")
        );
    }
}
