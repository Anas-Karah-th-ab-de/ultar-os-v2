//! The sign of the person's own wish for a window (`shell.sign`, `ultar_bus::messages::shell_sign`),
//! as both shells hand it out: for the helper and the remote control of the developer access
//! (the bus policy lets them ask), and for an app right after the person pressed a button of its
//! notification. The compositor makes it ([`Host::sign_for`]); the shell only vouches.

use crate::{Host, Tree};
use std::time::{Duration, Instant};
use ultar_bus::messages::shell_places::SERVICE;
use ultar_bus::messages::shell_sign::{Sign, SignReply};
use ultar_bus::{BusError, Client, ErrorCode, IncomingRequest, ServiceEndpoint};
use ultar_surface::proto::{Event, Request};

/// How long after the press on its notification's button an app may ask.
const PRESSED: Duration = Duration::from_secs(10);
/// How the bus identity of an app begins.
const APP: &str = "app.";
/// Tries for the service's name while the shell of the person before still has it, one every
/// [`NAME_WAIT`].
const NAME_TRIES: u32 = 20;
/// Between two tries.
const NAME_WAIT: Duration = Duration::from_millis(25);
/// How long after a question the shell looks at the bus often: who asks once asks again (the
/// helper opens "your usual", app by app).
const LATELY: Duration = Duration::from_secs(1);
/// How often then.
const OFTEN: Duration = Duration::from_millis(20);

/// Whose notification the person pressed last (the bus identity), until it asked or its time is
/// over.
#[derive(Debug, Default)]
struct Pressed(Option<(String, Instant)>);

impl Pressed {
    /// Whether `caller` (its bus identity) gets a sign: a part of the system always, an app
    /// once, after a press on its notification.
    fn allows(&mut self, caller: &str, now: Instant) -> bool {
        let fits = |(pressed, at): &mut (String, Instant)| {
            pressed == caller && now.saturating_duration_since(*at) < PRESSED
        };
        !caller.starts_with(APP) || self.0.take_if(fits).is_some()
    }
}

/// The shell's service on the bus and who may have a sign now.
#[derive(Default)]
pub struct Signs {
    endpoint: Option<ServiceEndpoint>,
    pressed: Pressed,
    /// When somebody asked last.
    asked: Option<Instant>,
}

impl std::fmt::Debug for Signs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Signs").finish_non_exhaustive()
    }
}

impl Signs {
    /// Offers the service `shell` (`Default`: a bus that refuses it, nobody is answered). The
    /// shell of the person before may still have the name for a moment: its connection was
    /// closed just now.
    pub fn offer(client: &Client) -> Signs {
        let mut endpoint = client.register(SERVICE);
        for _ in 0..NAME_TRIES {
            if !matches!(endpoint, Err(BusError::Remote(ErrorCode::NameTaken))) {
                break;
            }
            std::thread::sleep(NAME_WAIT);
            endpoint = client.register(SERVICE);
        }
        Signs {
            endpoint: endpoint.ok(),
            ..Signs::default()
        }
    }

    /// How long the shell's loop may rest before it looks at the bus, if it would rest `wait`.
    pub fn rest(&self, wait: Duration) -> Duration {
        match self.asked {
            Some(at) if at.elapsed() < LATELY => wait.min(OFTEN),
            _ => wait,
        }
    }

    /// The person pressed a button of a notification of `sender` (its bus identity): what it
    /// opens for that comes to the front.
    pub fn pressed(&mut self, sender: String) {
        self.pressed.0 = Some((sender, Instant::now()));
    }

    /// Takes what was asked: a sign is asked of the compositor on the way, the shell's other
    /// calls are handed back.
    pub fn serve<T: Tree>(&mut self, host: &mut Host<T>) -> Vec<IncomingRequest> {
        let mut others = Vec::new();
        while let Some(Ok(Some(request))) = self.endpoint.as_ref().map(|e| e.try_recv()) {
            self.asked = Some(Instant::now());
            if request.decode::<Sign>().is_err() {
                others.push(request);
            } else if self.pressed.allows(request.caller(), Instant::now()) {
                host.sign_for(request);
            } else {
                let _ = request.reply(&SignReply::default());
            }
        }
        others
    }
}

impl<T: Tree> Host<T> {
    /// Asks for a token for the caller of `shell.sign`, who gets the answer: the shell vouches
    /// that the person asked for a window (only with the shell right).
    pub fn sign_for(&mut self, caller: IncomingRequest) {
        let vouched = Request::RequestActivation { serial: 0 };
        if self.client.send(&vouched).is_ok() {
            self.tokens.push_back(Some(caller));
        }
    }

    /// An activation token came: `true` when it was a caller's on the bus.
    pub(crate) fn handed_on(&mut self, event: &Event) -> bool {
        let Event::ActivationToken { token } = *event else {
            return false;
        };
        let Some(Some(caller)) = self.tokens.pop_front() else {
            return false;
        };
        let token = Some(token).filter(|token| *token != 0);
        let _ = caller.reply(&SignReply { token });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_gets_a_sign_once_after_a_press_on_its_notification() {
        let now = Instant::now();
        let mut pressed = Pressed::default();
        for system in ["system.agentd", "system.shell"] {
            assert!(pressed.allows(system, now), "{system}");
        }
        assert!(!pressed.allows("app.store", now), "nobody pressed anything");
        pressed.0 = Some(("app.store".to_owned(), now));
        assert!(!pressed.allows("app.files", now), "another app's");
        assert!(pressed.allows("app.store", now));
        assert!(!pressed.allows("app.store", now), "one press, one window");
        pressed.0 = Some(("app.store".to_owned(), now));
        assert!(!pressed.allows("app.store", now + PRESSED), "too late");
    }
}
