//! What the person starts on the phone takes the compositor's sign of their tap along: the app's
//! window comes to the front with the keyboard, not behind the app that is open
//! (docs/archiv/integration/ultar-compositor.md). And the phone's door for those who start something
//! for a person who asked in another way (`shell.sign`, [`ultar_shell_host::sign`]).

use super::ShellProgram;
use crate::app::Effect;
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use ultar_bus::{Client, ErrorCode};
use ultar_shell_host::sign::Signs;

/// How long a start waits for its sign.
const SIGN_WAIT: Duration = Duration::from_millis(300);

/// The starts that wait for their sign, and the door.
#[derive(Debug, Default)]
pub(super) struct Starts {
    /// In the order they were asked for, with the time each goes without.
    waiting: VecDeque<(Effect, Instant)>,
    pub(super) signs: Signs,
}

/// `effect` opens an app.
pub(super) fn opens_app(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Launch(_)
            | Effect::Settings(_)
            | Effect::Camera
            | Effect::Open(_)
            | Effect::Store(..)
            | Effect::Emergency
            | Effect::Voice
    )
}

impl Starts {
    /// Offers the shell's service on the phone's bus (`None`: there is none).
    pub(super) fn new(bus: Option<&Client>) -> Starts {
        Starts {
            waiting: VecDeque::new(),
            signs: bus.map(Signs::offer).unwrap_or_default(),
        }
    }

    /// The first start whose time to wait is over at `now`.
    fn overdue(&mut self, now: Instant) -> Option<Effect> {
        let due = self.waiting.front().is_some_and(|(_, until)| *until <= now);
        due.then(|| self.waiting.pop_front()).flatten().map(|s| s.0)
    }
}

impl ShellProgram {
    /// Starts the app of `effect` as soon as the sign of the person's tap came.
    pub(super) fn start_signed(&mut self, effect: &Effect) {
        let asked = self.host.request_activation().is_ok_and(|asked| asked);
        let wait = if asked { SIGN_WAIT } else { Duration::ZERO };
        let until = Instant::now() + wait;
        self.starts.waiting.push_back((effect.clone(), until));
    }

    /// A sign came: the start that waited longest takes it. `false`: the model stays as it is.
    pub(super) fn signed(&mut self, token: u64) -> bool {
        let start = self.starts.waiting.pop_front();
        if let (Some((effect, _)), Some(link)) = (start, &self.link) {
            link.run(&effect, Some(token).filter(|token| *token != 0));
        }
        false
    }

    /// Serves the door, and starts what waited long enough for its sign.
    pub(super) fn serve_starts(&mut self) {
        for other in self.starts.signs.serve(&mut self.host) {
            let _ = other.fail(ErrorCode::UnknownMethod);
        }
        while let Some(effect) = self.starts.overdue(Instant::now()) {
            self.link.iter().for_each(|link| link.run(&effect, None));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_goes_without_its_sign_when_it_does_not_come() {
        let now = Instant::now();
        let mut starts = Starts::default();
        let start = |id: &str| Effect::Launch(id.to_owned());
        starts.waiting.push_back((start("a"), now));
        starts.waiting.push_back((start("b"), now + SIGN_WAIT));
        assert_eq!(starts.overdue(now), Some(start("a")));
        assert_eq!(starts.overdue(now), None, "b still waits");
        assert_eq!(starts.overdue(now + SIGN_WAIT), Some(start("b")));
    }

    #[test]
    fn what_opens_an_app_takes_the_sign_along() {
        for effect in [Effect::Camera, Effect::Settings(None), Effect::Emergency] {
            assert!(opens_app(&effect), "{effect:?}");
        }
        for effect in [Effect::LockNow, Effect::Volume(3), Effect::Dismiss(1)] {
            assert!(!opens_app(&effect), "{effect:?}");
        }
    }
}
