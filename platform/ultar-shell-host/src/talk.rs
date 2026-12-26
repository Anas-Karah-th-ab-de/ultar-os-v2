//! The conversation with the helper as both shells keep it (boards HelperSheet, CompactHelper):
//! what the person asked, each step the helper took for it as it happens, and what it answered.
//! Kept while the shell runs; the lasting list is the helper's own (Settings › Assistant).

use std::ops::Deref;
use ultar_bus::messages::agent::{Answer, Brain, Card, CardState, Progress, Step, StepOutcome};
use ultar_bus::messages::agent_words;
use ultar_bus::Text;
use ultar_ui::widgets::FigureMood;

/// Most requests kept.
pub const MAX_TURNS: usize = 20;
/// Longest request in characters (the helper takes 4096 bytes).
pub const MAX_ASK: usize = 1000;

/// How a request ended without an answer of the helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Broke {
    /// The person stopped waiting.
    Stopped,
    /// The helper did not answer.
    Failed,
}

/// One request and what came of it so far.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Turn {
    /// What the person asked (data).
    pub asked: String,
    /// The steps so far, in order.
    pub steps: Vec<Step>,
    /// The tool that waits for the person's confirmation in the system dialog.
    pub waiting: Option<String>,
    /// What the helper says so far, while its model still writes (OFFEN-PLAN 5.1b).
    pub saying: Option<String>,
    /// The answer, or the shell's own words when there was none (`None`: still at it).
    pub said: Option<Text>,
    /// It ended without an answer of the helper.
    pub broke: Option<Broke>,
    /// Where the helper thought for it.
    pub brain: Option<Brain>,
}

/// How a step of the open request stands, as the sheet lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Live {
    /// The helper works on the next step.
    Running,
    /// This tool waits for the person's answer in the system dialog.
    Waiting(String),
}

impl Turn {
    /// The row after the steps while the request runs: working, or waiting for the person.
    pub fn live(&self) -> Option<Live> {
        if self.said.is_some() {
            return None;
        }
        Some(self.waiting.clone().map_or(Live::Running, Live::Waiting))
    }

    /// How the request went as a whole, by its answer ([`agent_words::verdict`]); `None`: it
    /// only answered, or the person stopped waiting.
    pub fn verdict(&self) -> Option<StepOutcome> {
        match self.broke {
            Some(Broke::Stopped) => None,
            Some(Broke::Failed) => Some(StepOutcome::Failed),
            None => agent_words::verdict(self.said.as_ref(), &self.steps),
        }
    }

    fn end(&mut self, said: Text, broke: Option<Broke>) {
        self.waiting = None;
        self.saying = None;
        self.said = Some(said);
        self.broke = broke;
    }
}

/// What a card of a request that was not asked here means for this shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardNote {
    /// Nothing to show.
    Quiet,
    /// The system asks the person now (a request by voice or from another place).
    NeedsYou,
    /// It was answered with this.
    Said(Text),
}

/// The requests of this shell, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Talk {
    turns: Vec<Turn>,
    /// The card of the request asked here (`agent.card`), while it runs.
    own: Option<u64>,
}

impl Deref for Talk {
    type Target = [Turn];
    fn deref(&self) -> &[Turn] {
        &self.turns
    }
}

impl Talk {
    /// The card of the request asked here, while it runs.
    pub fn own(&self) -> Option<u64> {
        self.own
    }

    /// The helper is at a request.
    pub fn busy(&self) -> bool {
        self.turns.last().is_some_and(|t| t.said.is_none())
    }

    fn open(&mut self) -> Option<&mut Turn> {
        self.turns.last_mut().filter(|t| t.said.is_none())
    }

    fn pending(&mut self, asked: &str) -> Option<&mut Turn> {
        self.open().filter(|t| t.asked == asked)
    }

    /// Notes a new request; `None` while another one runs or when there is nothing to ask.
    pub fn ask(&mut self, text: &str) -> Option<String> {
        let asked: String = text.trim().chars().take(MAX_ASK).collect();
        if asked.is_empty() || self.busy() {
            return None;
        }
        self.turns.push(Turn {
            asked: asked.clone(),
            ..Turn::default()
        });
        let over = self.turns.len().saturating_sub(MAX_TURNS);
        self.turns.drain(..over);
        Some(asked)
    }

    /// The request being answered moved on; `false` when none is running.
    pub fn progress(&mut self, progress: Progress) -> bool {
        let Some(turn) = self.open() else {
            return false;
        };
        match progress {
            Progress::Step(step) => {
                turn.waiting = None;
                turn.saying = None;
                turn.steps.push(step);
            }
            Progress::Waiting(tool) => turn.waiting = Some(tool),
            Progress::Saying(words) => turn.saying = Some(words),
        }
        true
    }

    /// The answer to `asked`; `false` when nobody waits for it here (asked elsewhere, or
    /// the person stopped waiting).
    pub fn answer(&mut self, asked: &str, answer: Answer) -> bool {
        let Some(turn) = self.pending(asked) else {
            return false;
        };
        turn.steps = answer.steps;
        turn.brain = Some(answer.brain);
        turn.end(answer.text, None);
        true
    }

    /// The helper did not answer `asked`: the sheet says `words` (a key of the shell); `false`
    /// when nobody waits for it here.
    pub fn failed(&mut self, asked: &str, words: &str) -> bool {
        let Some(turn) = self.pending(asked) else {
            return false;
        };
        turn.end(Text::key(words), Some(Broke::Failed));
        true
    }

    /// The person stops waiting: what was done stays done and stays listed, the sheet says
    /// `words` (a key of the shell).
    pub fn stop(&mut self, words: &str) -> bool {
        let Some(turn) = self.open() else {
            return false;
        };
        turn.end(Text::key(words), Some(Broke::Stopped));
        true
    }

    /// The requests before the shown ones, newest first (at most `most`).
    pub fn earlier(&self, shown: usize, most: usize) -> impl Iterator<Item = &Turn> {
        let end = self.turns.len().saturating_sub(shown);
        self.turns[..end].iter().rev().take(most)
    }

    /// A card of the helper: the one of the request asked here is only followed, another
    /// one (asked by voice or elsewhere) says what the shell shows for it.
    pub fn card(&mut self, card: &Card) -> CardNote {
        let ended = matches!(card.state, CardState::Done | CardState::Stopped);
        if self.own == Some(card.id) || (self.own.is_none() && self.busy()) {
            self.own = (!ended).then_some(card.id);
            return CardNote::Quiet;
        }
        match card.state {
            CardState::NeedsYou => CardNote::NeedsYou,
            // (a flow that did what it is for and has nothing to tell)
            CardState::Done if card.text.key.is_empty() => CardNote::Quiet,
            CardState::Done => CardNote::Said(agent_words::plain_text(&card.text)),
            CardState::Working | CardState::Stopped => CardNote::Quiet,
        }
    }

    /// The helper can do more than its fixed commands – a model on this device, on a paired one
    /// or in the internet – or a request of the person runs. Without a model its figure stays
    /// away: it promised a helper that was not there (DEMO-1, G1 20.12.2026); the sheet still
    /// opens and says how to get a model.
    pub fn thinks(&self, brain: Option<&Brain>) -> bool {
        matches!(brain, Some(Brain::Local | Brain::Mesh(_) | Brain::Cloud)) || self.busy()
    }

    /// How the running helper is, as its figure shows it.
    pub fn mood(&self, incognito: bool) -> FigureMood {
        match self.turns.last().and_then(Turn::live) {
            Some(Live::Waiting(_)) => FigureMood::Waiting,
            Some(Live::Running) => FigureMood::Working,
            None if incognito => FigureMood::Incognito,
            None => FigureMood::Rest,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::agent::Area;

    const STOPPED: &str = "shell.stopped";
    const FAILED: &str = "shell.failed";

    #[test]
    fn a_turn_fills_step_by_step_and_takes_only_its_own_answer() {
        let mut h = Talk::default();
        assert_eq!(h.ask("  "), None);
        assert_eq!(h.ask(" restart "), Some("restart".to_owned()));
        assert!(h.busy() && h.ask("more").is_none(), "one at a time");
        assert!(h.progress(Progress::Waiting("restart".into())));
        assert_eq!(h[0].waiting.as_deref(), Some("restart"));
        let step = Step::new("restart", StepOutcome::NotConfirmed, Area::Power);
        assert!(h.progress(Progress::Step(step.clone())));
        assert_eq!((h[0].steps.len(), &h[0].waiting), (1, &None));
        assert!(!h.answer("something else", Answer::default()));
        let answer = Answer {
            steps: vec![step],
            ..Answer::default()
        };
        assert!(h.answer("restart", answer));
        assert!(!h.busy() && !h.progress(Progress::Waiting("x".into())));
        // the words so far (5.1b): the last ones count, a step or the answer ends them
        h.ask("a story");
        h.progress(Progress::Saying("Once".into()));
        h.progress(Progress::Saying("Once upon".into()));
        assert_eq!(h[1].saying.as_deref(), Some("Once upon"));
        assert!(h.answer("a story", Answer::default()));
        assert_eq!(h[1].saying, None);
        assert!(!h.progress(Progress::Saying("late".into())));
        // stopping: the late answer is not taken
        h.ask("again");
        assert!(h.stop(STOPPED) && !h.stop(STOPPED));
        assert!(!h.answer("again", Answer::default()));
        assert_eq!(h[2].said.as_ref().map(|t| t.key.as_str()), Some(STOPPED));
        for i in 0..30 {
            h.ask(&format!("q{i}"));
            assert!(h.failed(&format!("q{i}"), FAILED));
        }
        assert_eq!(h.len(), MAX_TURNS);
        let long = h.ask(&"a".repeat(MAX_ASK + 5));
        assert_eq!(long.map(|t| t.len()), Some(MAX_ASK));
    }

    #[test]
    fn the_open_request_runs_or_waits_and_ends_with_its_answer() {
        let mut h = Talk::default();
        h.ask("five steps");
        assert_eq!(h[0].live(), Some(Live::Running));
        assert_eq!(h.mood(false), FigureMood::Working);
        h.progress(Progress::Waiting("send_text".into()));
        assert_eq!(h[0].live(), Some(Live::Waiting("send_text".into())));
        assert_eq!(h.mood(true), FigureMood::Waiting);
        assert!(h.thinks(Some(&Brain::Minimal)), "a request runs");
        let ok = Step::new("open_app", StepOutcome::Done, Area::Apps);
        let no = Step::new("send_text", StepOutcome::NotConfirmed, Area::Apps);
        let fail = Step::new("file_read", StepOutcome::Failed, Area::Documents);
        let went = |broke: Option<Broke>, steps: &[Step]| {
            let turn = Turn {
                steps: steps.to_vec(),
                said: Some(Text::key("agent.says")),
                broke,
                ..Turn::default()
            };
            turn.verdict()
        };
        assert_eq!(went(None, &[]), None);
        // a step on the way that failed is no failed request
        let steps = [fail, ok.clone()];
        assert_eq!(went(None, &steps), Some(StepOutcome::Done));
        assert_eq!(went(None, &[ok, no]), Some(StepOutcome::NotConfirmed));
        assert_eq!(went(Some(Broke::Failed), &[]), Some(StepOutcome::Failed));
        assert_eq!(went(Some(Broke::Stopped), &steps), None);
        h.stop(STOPPED);
        assert_eq!(h[0].live(), None, "nothing runs after Stop");
        assert_eq!(h.mood(true), FigureMood::Incognito);
        assert_eq!(h.mood(false), FigureMood::Rest);
        assert!(!h.thinks(Some(&Brain::Minimal)) && !h.thinks(None));
        assert!(h.thinks(Some(&Brain::Local)));
        for i in 0..4 {
            h.ask(&format!("q{i}"));
            h.failed(&format!("q{i}"), FAILED);
        }
        let older: Vec<&str> = h.earlier(2, 2).map(|t| t.asked.as_str()).collect();
        assert_eq!(older, ["q1", "q0"]);
    }

    #[test]
    fn a_card_of_a_request_asked_elsewhere_is_told_the_own_one_only_followed() {
        let card = |id: u64, state: CardState| Card {
            id,
            state,
            text: Text::key("agent.says"),
            ..Card::default()
        };
        let mut h = Talk::default();
        assert_eq!(h.card(&card(1, CardState::Working)), CardNote::Quiet);
        assert_eq!(h.card(&card(1, CardState::NeedsYou)), CardNote::NeedsYou);
        assert!(matches!(
            h.card(&card(1, CardState::Done)),
            CardNote::Said(_)
        ));
        // a flow that has nothing to tell does not ring
        let silent = Card {
            text: Text::default(),
            ..card(1, CardState::Done)
        };
        assert_eq!(h.card(&silent), CardNote::Quiet);
        h.ask("mine");
        assert_eq!(h.card(&card(2, CardState::NeedsYou)), CardNote::Quiet);
        assert_eq!(h.own(), Some(2));
        assert_eq!(h.card(&card(3, CardState::NeedsYou)), CardNote::NeedsYou);
        assert_eq!(h.card(&card(2, CardState::Done)), CardNote::Quiet);
        assert_eq!(h.own(), None);
    }
}
