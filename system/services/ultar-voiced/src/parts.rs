//! Small parts of the service's state: the microphone stream, the Settings test, the problems
//! the person is told about and the question who is there after a refused voice.

use std::time::{Duration, Instant};
use ultar_bus::messages::voice::{TestResult, VoiceError};
use ultar_svckit::person::InFront;

/// The microphone stream: asked for, delivering.
#[derive(Default)]
pub(crate) struct Mic {
    /// The audio service was told to deliver (chunks that nobody asked for are dropped).
    pub(crate) on: bool,
    pub(crate) asked: Option<Instant>,
    /// Chunks arrive (or the audio service said yes).
    pub(crate) ready: bool,
    pub(crate) last_chunk: Option<Instant>,
}

/// The Settings test of the wake word.
#[derive(Default)]
pub(crate) struct Trial {
    pub(crate) result: TestResult,
    pub(crate) until: Option<Instant>,
}

/// What the person must be told: the last take and the last request went wrong.
#[derive(Default)]
pub(crate) struct Errors {
    pub(crate) take: Option<VoiceError>,
    pub(crate) job: Option<VoiceError>,
}

/// How long the next request may come from another voice after the person confirmed.
const TRUST: Duration = Duration::from_secs(120);
/// After a question that came to nothing, no new one is put on the screen for this long.
const QUIET: Duration = Duration::from_secs(60);

/// Whose voice control it is, and "is it you?" after a refused voice (`sysdialog.owner`).
#[derive(Default)]
pub(crate) struct Owner {
    /// The person in front (`session.state`).
    pub(crate) front: InFront,
    /// The question is on the screen.
    pub(crate) asking: bool,
    /// The person confirmed and has not heard yet that they may speak again.
    pub(crate) thanks: bool,
    quiet_until: Option<Instant>,
    trusted_until: Option<Instant>,
}

impl Owner {
    /// Whether a refused voice may open the question: not over a locked screen (that one asks
    /// for the PIN itself), not twice, and not right after the last one came to nothing.
    pub(crate) fn may_ask(&self, locked: bool, now: Instant) -> bool {
        !locked && !self.asking && self.quiet_until.is_none_or(|t| now >= t)
    }

    /// The question is answered; `yes`: with the right PIN.
    pub(crate) fn answered(&mut self, yes: bool, now: Instant) {
        self.asking = false;
        self.thanks = yes;
        self.trusted_until = yes.then(|| now + TRUST);
        self.quiet_until = (!yes).then(|| now + QUIET);
    }

    /// The confirmation has run out (said once).
    pub(crate) fn lapsed(&mut self, now: Instant) -> bool {
        self.trusted_until.take_if(|t| now >= *t).is_some()
    }

    /// The screen was locked: a confirmation from before does not outlive it.
    pub(crate) fn locked(&mut self) {
        self.thanks = false;
        self.trusted_until = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_comes_once_never_when_locked_and_not_again_at_once() {
        let now = Instant::now();
        let mut owner = Owner::default();
        assert!(owner.may_ask(false, now) && !owner.may_ask(true, now));
        owner.asking = true;
        assert!(!owner.may_ask(false, now), "it is already on the screen");
        owner.answered(false, now);
        assert!(!owner.thanks && !owner.may_ask(false, now));
        assert!(owner.may_ask(false, now + QUIET));
        owner.answered(true, now);
        assert!(owner.thanks && owner.may_ask(false, now));
    }

    #[test]
    fn a_confirmation_holds_for_a_short_while_and_ends_with_the_lock() {
        let now = Instant::now();
        let mut owner = Owner::default();
        assert!(!owner.lapsed(now + TRUST), "nothing was confirmed");
        owner.answered(true, now);
        assert!(!owner.lapsed(now));
        assert!(owner.lapsed(now + TRUST) && !owner.lapsed(now + TRUST));
        owner.answered(true, now);
        owner.locked();
        assert!(!owner.thanks && !owner.lapsed(now + TRUST));
    }
}
