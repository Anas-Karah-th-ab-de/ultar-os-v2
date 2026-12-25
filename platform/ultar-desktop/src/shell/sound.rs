//! qs.output: the sound page of the quick settings – opened from the volume row's output
//! button in the same sheet, an output chosen there, and the microphone's level watched only
//! while the page is open and something records (`audio.watch_level`, renewed within its
//! lease, stopped when the page goes).

use super::sheets::service;
use super::{Effect, Outcome, Shell};
use crate::model::services::Call;
use crate::model::{Open, QuickPage};
use crate::view::Target;
use ultar_bus::messages::audio::LEVEL_LEASE_SECS;
use ultar_ui::event::ActionKind;

/// The watch is renewed this long before its lease ends (milliseconds).
const RENEW_BEFORE_MS: u64 = 4_000;

/// A click of the sound page or its button; `None`: not one of them.
pub(super) fn on_popup(s: &mut Shell, target: &Target, kind: &ActionKind) -> Option<Outcome> {
    Some(match (target, kind) {
        (Target::Output, ActionKind::Activated) => {
            s.d.open = Open::Quick(QuickPage::Sound);
            service(Some(Call::Outputs))
        }
        (Target::OutputChoice(id), ActionKind::Activated) => use_output(id),
        _ => return None,
    })
}

/// The sound goes to the output `id`; the list is asked for again.
fn use_output(id: &str) -> Outcome {
    let mut out = service(Some(Call::SetOutput(id.to_owned())));
    out.effects.push(Effect::Service(Call::Outputs));
    out
}

/// The button of the call's banner: the output after the one in use.
pub(super) fn next_output(s: &Shell) -> Outcome {
    let other = crate::model::calls::other_output(&s.d.svc.more.outputs);
    other.map_or_else(Outcome::none, |(_, next)| use_output(next))
}

impl Shell {
    /// Whether the microphone's level must be watched now: on the sound page while
    /// something records, renewed before the lease ends; stopped once the page went. The
    /// app asks after every look at the bus; `now` is the clock's time.
    pub fn level_watch(&mut self, now: u64) -> Option<Effect> {
        let svc = &mut self.d.svc;
        let wanted = self.d.open == Open::Quick(QuickPage::Sound) && svc.signs.mic.in_use;
        let lease = u64::from(LEVEL_LEASE_SECS) * 1000;
        match (wanted, svc.more.level_watched) {
            (true, Some(at)) if now.saturating_sub(at) + RENEW_BEFORE_MS < lease => None,
            (true, _) => {
                svc.more.level_watched = Some(now);
                Some(Effect::Service(Call::WatchLevel(true)))
            }
            (false, Some(_)) => {
                svc.more.level_watched = None;
                svc.more.mic_level = None;
                Some(Effect::Service(Call::WatchLevel(false)))
            }
            (false, None) => None,
        }
    }
}
