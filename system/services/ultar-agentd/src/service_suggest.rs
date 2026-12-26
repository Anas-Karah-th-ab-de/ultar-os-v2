//! The helper proposes something (OFFEN-PLAN 5.3b, `assistant.suggest`, off until the person
//! switches it on): what they often ask for at this time of the day ([`crate::habits`]), as one
//! card with "Do it" and "Not now" (`agent.suggestion`). It comes only while the helper may act
//! and has nothing else to do, the session is open and the person is not incognito; at most one
//! an hour. "Do it" is a request of the person (origin `suggestion` in the audit log), so its
//! one harmless step asks nothing more; the counters never leave this device.

use super::AgentService;
use crate::habits::{Habit, Habits};
use crate::origin::Origin;
use crate::session;
use crate::toolbox::BusTools;
use crate::tools::{self, Call};
use std::sync::atomic::Ordering;
use ultar_bus::messages::agent::{Answer, AskMode, Card, CardState, Step, StepOutcome};
use ultar_bus::messages::agent_suggest::{Suggestion, SuggestionAnswer, SuggestionTaken};
use ultar_bus::{Call as _, ErrorCode, IncomingRequest, Text, TextArg};
use ultar_svckit::Bus;

/// How often it looks whether something is due.
const LOOK: u64 = 60;
/// Between one card and the next, and how long a card stays.
const GAP: u64 = 3_600;

/// What the helper proposes now.
#[derive(Default)]
pub(super) struct Suggest {
    /// The person switched it on.
    on: bool,
    open: Option<Open>,
    /// Nothing is looked for before this time.
    next_look: u64,
}

/// A card that waits for its answer.
struct Open {
    id: u64,
    habit: Habit,
    until: u64,
}

/// The words of the card.
fn words(habit: &Habit) -> Text {
    let key = match (habit.tool.as_str(), habit.value.as_str()) {
        ("mute", "false") => return Text::key("agent.suggest.unmute"),
        ("mute", _) => return Text::key("agent.suggest.mute"),
        (tool, _) => format!("agent.suggest.{tool}"),
    };
    Text::key(&key).with(TextArg::Verbatim(habit.value.clone()))
}

impl AgentService {
    fn habits(&self) -> Option<Habits> {
        self.kept.as_ref().map(|kept| kept.habits.clone())
    }

    /// `assistant.suggest` has this value now; off deletes what was counted, and the pause
    /// between two cards with it: switched on again it starts anew.
    pub(super) fn suggest_switched(&mut self, on: bool, bus: &Bus<'_, Self>) {
        self.suggest.on = on;
        if !on {
            self.take_suggestion_back(bus);
            self.habits().iter().for_each(Habits::clear);
            self.suggest.next_look = 0;
        }
    }

    /// Counts what a request of the person did.
    pub(super) fn count_habits(&self, steps: &[Step]) {
        let Some(habits) = self
            .habits()
            .filter(|_| self.suggest.on && !self.incognito.on)
        else {
            return;
        };
        for step in steps.iter().filter(|s| s.outcome == StepOutcome::Done) {
            habits.note(&step.tool, &step.detail, super::now());
        }
    }

    /// The card goes: its time is over, or it may not stand there any more.
    pub(super) fn take_suggestion_back(&mut self, bus: &Bus<'_, Self>) {
        if self.suggest.open.take().is_some() {
            bus.publish(&Suggestion::default());
        }
    }

    /// Whether something may be proposed now.
    fn may_suggest(&self) -> bool {
        self.suggest.on && !self.incognito.on && self.flow_may_start() && self.asking.is_empty()
    }

    /// Looks for something to propose, and takes back what has stood long enough.
    pub(super) fn suggest_due(&mut self, bus: &Bus<'_, Self>) {
        let now = super::now();
        if self
            .suggest
            .open
            .as_ref()
            .is_some_and(|open| now >= open.until)
        {
            self.take_suggestion_back(bus);
        }
        if !self.may_suggest() || self.suggest.open.is_some() || now < self.suggest.next_look {
            return;
        }
        self.suggest.next_look = now + LOOK;
        let Some(habits) = self.habits() else {
            return;
        };
        let offset = ultar_i18n::tz::offset(&self.zone, i64::try_from(now).unwrap_or(0));
        let Some(habit) = habits.due(now, offset) else {
            return;
        };
        habits.proposed(&habit, now);
        self.next += 1;
        bus.publish(&Suggestion {
            id: self.next,
            text: words(&habit),
        });
        self.suggest.next_look = now + GAP;
        self.suggest.open = Some(Open {
            id: self.next,
            habit,
            until: now + GAP,
        });
    }

    /// Answers `agent.suggestion_answer`; any other request comes back unanswered.
    pub(super) fn suggestion_request(
        &mut self,
        request: IncomingRequest,
        bus: &Bus<'_, Self>,
    ) -> Option<IncomingRequest> {
        if request.method() != SuggestionAnswer::METHOD {
            return Some(request);
        }
        let Ok(answer) = request.decode::<SuggestionAnswer>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return None;
        };
        let open = self.suggest.open.take_if(|open| open.id == answer.id);
        let taken = open.is_some();
        let _ = request.reply(&SuggestionTaken { taken });
        if let Some(Open { habit, .. }) = open {
            if let Some(habits) = self.habits() {
                habits.answered(&habit, answer.yes, super::now());
            }
            if answer.yes {
                self.do_suggested(habit, bus);
            }
        }
        None
    }

    /// Does what was proposed, in a worker; how it went is a card and in the list.
    fn do_suggested(&mut self, habit: Habit, bus: &Bus<'_, Self>) {
        let Some(tool) = tools::find(&habit.tool).filter(|tool| tool.args.len() == 1) else {
            return;
        };
        let (id, limits) = self.begin(Origin::Suggestion, AskMode::Act);
        let (flows, memory) = (self.flows(), self.memory());
        let (audit, undo) = (self.guard.audit.clone(), self.guard.undo.clone());
        let gone = self.front.gone.clone();
        let _ = bus.later(move |client| {
            let toolbox = BusTools {
                client,
                reach: String::new(),
                lately: String::new(),
                now: None,
                id,
                shown: String::new(),
                limits: limits.clone(),
                flows,
                memory,
                stop: gone.clone(),
                audit,
                undo: Some(undo),
                sofar: Default::default(),
            };
            let call = Call::new(tool.name, &[(tool.args[0], habit.value.as_str())]);
            let mut steps = Vec::new();
            let (outcome, _) = session::run(&call, &toolbox, &limits, &mut steps);
            let answer = Answer {
                text: Text::key(session::outcome_key(outcome)),
                steps,
                ..Answer::default()
            };
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                // (the person it was done for may have left)
                if !gone.load(Ordering::SeqCst) {
                    service.suggested_done(id, &answer, bus);
                }
            })
        });
    }

    fn suggested_done(&mut self, id: u64, answer: &Answer, bus: &Bus<'_, Self>) {
        self.count_habits(&answer.steps);
        // done is seen by itself; what did not work is said
        let done = answer.steps.iter().all(|s| s.outcome == StepOutcome::Done);
        if !done {
            bus.publish(&Card {
                id,
                state: CardState::Done,
                request: String::new(),
                text: answer.text.clone(),
            });
        }
        if !self.incognito.on {
            let asked = answer.steps.first().map_or("", |s| s.detail.as_str());
            self.log.note(asked, answer, super::now(), false);
            bus.retain(self.log.list());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::habits::COUNTED;

    /// Every card has its sentence in each language, and names what it is about.
    #[test]
    fn every_habit_has_its_words() {
        for lang in ["ar", "en", "de"] {
            let mut tr = ultar_i18n::Translator::new(ultar_i18n::Lang::parse(lang).unwrap());
            tr.add_part(&ultar_bus::messages::agent::PART).unwrap();
            for tool in COUNTED {
                for value in ["true", "false", "Work"] {
                    let text = words(&Habit::of(tool, value));
                    assert!(tr.has(&text.key), "{lang} {}", text.key);
                    let names = !text.args.is_empty();
                    assert_eq!(names, tool != "mute", "{tool}");
                    let shown = tr.t(&text.key).into_owned();
                    assert_eq!(shown.contains("{arg0}"), names, "{lang} {shown}");
                }
            }
        }
    }
}
