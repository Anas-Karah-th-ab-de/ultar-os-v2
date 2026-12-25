//! The helper's own surface (boards HelperSheet, HelperConfirm): what the person asked,
//! each step the helper took for it as it happens, and what it answered. Kept while the
//! shell runs; the lasting list is the helper's own (Settings › Assistant).

use ultar_bus::messages::agent::{
    Answer, AskMode, Brain, Card, CardState, Progress, Step, StepOutcome, MAX_ATTACH,
};
use ultar_bus::messages::agent_words;
use ultar_bus::Text;

/// The shell as the sender of its own notifications.
pub(crate) const SHELL: &str = "org.ultar.shell";

/// What the shell says itself when the person stopped waiting, and when no answer came.
const STOPPED: &str = "desk.helper.stopped";
const FAILED: &str = "desk.helper.failed";

/// Most requests kept.
pub const MAX_TURNS: usize = 20;
/// Longest request in characters (the helper takes 4096 bytes).
pub const MAX_ASK: usize = 1000;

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
    /// The answer (`None`: the helper is still at it).
    pub said: Option<Text>,
    /// Where the helper thought for it.
    pub brain: Option<Brain>,
}

/// The figure as the person set it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Figure {
    /// The person hid it (`assistant.figure` off).
    pub hidden: bool,
    /// Where the person moved it (top-left corner, screen points); `None`: its corner
    /// ([`crate::model::figure::place`]).
    pub at: Option<(i32, i32)>,
}

/// The conversation and the text being typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Helper {
    /// The requests, oldest first.
    pub turns: Vec<Turn>,
    /// The text in the field.
    pub query: String,
    /// Where the helper thinks right now (`agent.state`; `None`: no helper).
    pub brain: Option<Brain>,
    /// Name of the lending device while it thinks there (`agent.state`, data).
    pub lender: String,
    /// This device's model is being loaded (`agent.state`): the next answer waits for it.
    pub loading: bool,
    /// The person let the helper act (`assistant.act`; `None`: not known – treated as off).
    pub acts: Option<bool>,
    /// The tab of the quick question (how the next request is meant).
    pub mode: AskMode,
    /// The passage the next request is about (the tab [`AskMode::Clip`]): what the person had
    /// copied when they chose the tab. Data, never part of the request.
    pub passage: String,
    /// Incognito (`assistant.incognito`): nothing of the requests is kept.
    pub incognito: bool,
    /// The card of the request asked here (`agent.card`), while it runs.
    pub own: Option<u64>,
    /// The small figure on the desktop (board HelperFigure).
    pub figure: Figure,
    /// The language model on the sheet (board HelperModelSheet).
    pub model: ModelCard,
    /// The handbook asked about this section (`shell.ask_about`): the sheet opens with the
    /// question in the field, the person sends it.
    pub about: Option<String>,
    /// The number of what the helper proposes now (`agent.suggestion`, `model/suggest.rs`).
    pub suggestion: Option<u64>,
    /// Whether the edges of the screen glow (board HelperGlow).
    pub glow: ultar_shell_host::helper::Glowing,
}

/// The model card of the sheet: the packs as the model-pack service reports them, the size
/// the person chose, and "Later".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModelCard {
    /// `model.state` (`None`: no model-pack service on this device).
    pub state: Option<ultar_bus::messages::model::ModelState>,
    /// The id of the pack the person chose (`None`: the one the service marks best).
    pub chosen: Option<String>,
    /// "Later": the card stays closed while the shell runs.
    pub later: bool,
}

impl ModelCard {
    /// The packs the card offers: whole models (an addition such as seeing is never alone),
    /// in the service's order (installed first, then by tier, largest first).
    pub fn packs(&self) -> Vec<&ultar_bus::messages::model::Pack> {
        use ultar_bus::messages::model::Fit;
        let all = self.state.iter().flat_map(|s| &s.packs);
        all.filter(|p| p.fit != Fit::Addition).collect()
    }

    /// Whether the pack fits this device (it can be chosen).
    pub fn fits(pack: &ultar_bus::messages::model::Pack) -> bool {
        use ultar_bus::messages::model::Fit;
        matches!(pack.fit, Fit::Best | Fit::Fits)
    }

    /// The installed pack, if any.
    pub fn installed(&self) -> Option<&ultar_bus::messages::model::Pack> {
        self.packs().into_iter().find(|p| p.installed)
    }

    /// The pack "Install" installs: the chosen one, else the best that fits and is not
    /// installed.
    pub fn choice(&self) -> Option<&ultar_bus::messages::model::Pack> {
        let offered: Vec<_> = self.packs().into_iter().filter(|p| !p.installed).collect();
        let chosen = self.chosen.as_deref();
        let by_choice = chosen.and_then(|c| offered.iter().find(|p| p.id == c && Self::fits(p)));
        let best = || {
            use ultar_bus::messages::model::Fit;
            let fit = offered.iter().filter(|p| Self::fits(p));
            fit.clone()
                .find(|p| p.fit == Fit::Best)
                .or_else(|| fit.clone().next())
        };
        by_choice.or_else(best).copied()
    }

    /// Whether the service is busy with a job (asking, copying, assembling).
    pub fn busy(&self) -> bool {
        use ultar_bus::messages::model::Phase;
        self.state.as_ref().is_some_and(|s| {
            matches!(
                s.phase,
                Phase::Confirming | Phase::Copying | Phase::Assembling
            )
        })
    }

    /// The card is on the sheet: the service offers packs, the person did not say "Later",
    /// and the helper does not think with a model of its own on this device yet (or a job
    /// runs).
    pub fn shown(&self, brain: Option<&Brain>) -> bool {
        let local = matches!(brain, Some(Brain::Local)) && self.installed().is_some();
        !self.later && !self.packs().is_empty() && (!local || self.busy())
    }
}

impl Helper {
    /// Takes a new `model.state`; a chosen pack that is gone is forgotten.
    pub fn set_models(&mut self, state: ultar_bus::messages::model::ModelState) {
        let chosen = self.model.chosen.take();
        self.model.state = Some(state);
        self.model.chosen = chosen.filter(|c| self.model.packs().iter().any(|p| &p.id == c));
    }
}

/// The tabs of the quick question, in the order shown. "On the screen" looks once, after the
/// system dialog (HL-1); "about the selection" is about the text the person copied (5.2a).
pub const MODES: [AskMode; 5] = [
    AskMode::Auto,
    AskMode::General,
    AskMode::Screen,
    AskMode::Clip,
    AskMode::Act,
];

/// How a step of the open request stands, as the sheet lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Live {
    /// The helper works on the next step.
    Running,
    /// This tool waits for the person's answer in the system dialog.
    Waiting(String),
}

/// How a request went as a whole, by its answer ([`agent_words::verdict`]); `None`: it only
/// answered, or the person stopped waiting.
pub fn verdict(turn: &Turn) -> Option<StepOutcome> {
    match turn.said.as_ref().map(|said| said.key.as_str()) {
        Some(STOPPED) => None,
        Some(FAILED) => Some(StepOutcome::Failed),
        _ => agent_words::verdict(turn.said.as_ref(), &turn.steps),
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

impl Helper {
    /// The row after the steps of `turn` while it runs: working, or waiting for the person.
    pub fn live(turn: &Turn) -> Option<Live> {
        if turn.said.is_some() {
            return None;
        }
        Some(turn.waiting.clone().map_or(Live::Running, Live::Waiting))
    }

    /// The requests before the shown ones, newest first (at most `most`).
    pub fn earlier(&self, shown: usize, most: usize) -> impl Iterator<Item = &Turn> {
        let end = self.turns.len().saturating_sub(shown);
        self.turns[..end].iter().rev().take(most)
    }

    /// Acting is switched on (`assistant.act`); unknown counts as off.
    pub fn may_act(&self) -> bool {
        self.acts == Some(true)
    }

    /// The helper is at a request.
    pub fn busy(&self) -> bool {
        self.turns.last().is_some_and(|t| t.said.is_none())
    }

    fn pending(&mut self, asked: &str) -> Option<&mut Turn> {
        let last = self.turns.last_mut()?;
        (last.said.is_none() && last.asked == asked).then_some(last)
    }

    /// Notes a new request; `None` while another one runs or when there is nothing to ask.
    pub fn ask(&mut self, text: &str) -> Option<String> {
        self.ask_keeping(text, false)
    }

    /// Like [`Helper::ask`]; `keep` leaves the typed text in the field (a question about the
    /// screen asked with the button, while the field held something else).
    pub fn ask_keeping(&mut self, text: &str, keep: bool) -> Option<String> {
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
        if !keep {
            self.query.clear();
        }
        Some(asked)
    }

    /// The request being answered moved on; `false` when none is running.
    pub fn progress(&mut self, progress: Progress) -> bool {
        let Some(turn) = self.turns.last_mut().filter(|t| t.said.is_none()) else {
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
        turn.waiting = None;
        turn.saying = None;
        turn.brain = Some(answer.brain);
        turn.said = Some(answer.text);
        true
    }

    /// The helper did not answer `asked`; `false` when nobody waits for it here.
    pub fn failed(&mut self, asked: &str) -> bool {
        let Some(turn) = self.pending(asked) else {
            return false;
        };
        turn.waiting = None;
        turn.saying = None;
        turn.said = Some(Text::key(FAILED));
        true
    }

    /// Takes the passage the next request is about (as much of it as the helper takes).
    pub fn take_passage(&mut self, text: &str) {
        let text = text.trim();
        let end = (0..=text.len().min(MAX_ATTACH))
            .rev()
            .find(|i| text.is_char_boundary(*i));
        self.passage = text[..end.unwrap_or(0)].to_owned();
    }

    /// The tab `index` of [`MODES`]; `false` when it is the one in use or none.
    pub fn choose(&mut self, index: usize) -> bool {
        match MODES.get(index) {
            Some(mode) if *mode != self.mode => {
                self.mode = *mode;
                true
            }
            _ => false,
        }
    }

    /// A card of the helper: the one of the request asked here is only followed, another
    /// one (asked by voice or elsewhere) says what the shell shows for it.
    pub fn card(&mut self, card: Card) -> CardNote {
        let ended = matches!(card.state, CardState::Done | CardState::Stopped);
        if self.own == Some(card.id) || (self.own.is_none() && self.busy()) {
            self.own = (!ended).then_some(card.id);
            return CardNote::Quiet;
        }
        match card.state {
            CardState::NeedsYou => CardNote::NeedsYou,
            CardState::Done => CardNote::Said(agent_words::plain_text(&card.text)),
            CardState::Working | CardState::Stopped => CardNote::Quiet,
        }
    }

    /// The person stops waiting: what was done stays done and stays listed.
    pub fn stop(&mut self) -> bool {
        let Some(turn) = self.turns.last_mut().filter(|t| t.said.is_none()) else {
            return false;
        };
        turn.waiting = None;
        turn.saying = None;
        turn.said = Some(Text::key(STOPPED));
        true
    }
}

/// A card of the helper reached this shell: one of a request asked elsewhere (by voice, from
/// another program) becomes a notification of the shell – the person sees that the system
/// asks, or what was answered.
pub fn show(d: &mut crate::model::Desktop, card: Card, now: u64) {
    let runs = matches!(card.state, CardState::Working | CardState::NeedsYou);
    d.overview.helper.glow.request(card.id, runs, now);
    match d.overview.helper.card(card) {
        CardNote::Quiet => {}
        CardNote::NeedsYou => d.notes.post_notice(SHELL, "desk.helper.needs_you", now),
        CardNote::Said(text) => d.notes.post_said(SHELL, "desk.helper.title", text, now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::agent::Area;

    #[test]
    fn a_turn_fills_step_by_step_and_takes_only_its_own_answer() {
        let mut h = Helper::default();
        assert_eq!(h.ask("  "), None);
        assert_eq!(h.ask(" restart "), Some("restart".to_owned()));
        assert!(h.busy() && h.ask("more").is_none(), "one at a time");
        assert!(h.progress(Progress::Waiting("restart".into())));
        assert_eq!(h.turns[0].waiting.as_deref(), Some("restart"));
        let step = Step::new("restart", StepOutcome::NotConfirmed, Area::Power);
        assert!(h.progress(Progress::Step(step.clone())));
        assert_eq!((h.turns[0].steps.len(), &h.turns[0].waiting), (1, &None));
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
        assert_eq!(h.turns[1].saying.as_deref(), Some("Once upon"));
        assert!(h.answer("a story", Answer::default()));
        assert_eq!(h.turns[1].saying, None);
        assert!(!h.progress(Progress::Saying("late".into())));
        // stopping: the late answer is not taken
        h.ask("again");
        assert!(h.stop() && !h.stop());
        assert!(!h.answer("again", Answer::default()));
        assert_eq!(h.turns[2].said.as_ref().unwrap().key, "desk.helper.stopped");
        for i in 0..30 {
            h.ask(&format!("q{i}"));
            h.failed(&format!("q{i}"));
        }
        assert_eq!(h.turns.len(), MAX_TURNS);
    }

    #[test]
    fn the_open_request_runs_or_waits_and_ends_with_its_answer() {
        let mut h = Helper::default();
        h.ask("five steps");
        assert_eq!(Helper::live(&h.turns[0]), Some(Live::Running));
        h.progress(Progress::Waiting("send_text".into()));
        let waiting = Some(Live::Waiting("send_text".into()));
        assert_eq!(Helper::live(&h.turns[0]), waiting);
        let ok = Step::new("open_app", StepOutcome::Done, Area::Apps);
        let no = Step::new("send_text", StepOutcome::NotConfirmed, Area::Apps);
        let fail = Step::new("file_read", StepOutcome::Failed, Area::Documents);
        let went = |key: &str, steps: &[Step]| {
            verdict(&Turn {
                steps: steps.to_vec(),
                said: Some(Text::key(key)),
                ..Turn::default()
            })
        };
        assert_eq!(went("agent.says", &[]), None);
        // a step on the way that failed is no failed request
        let steps = [fail, ok.clone()];
        assert_eq!(went("agent.says", &steps), Some(StepOutcome::Done));
        assert_eq!(went("agent.says", &[ok, no]), Some(StepOutcome::NotConfirmed));
        assert_eq!(went(FAILED, &[]), Some(StepOutcome::Failed));
        assert_eq!(went(STOPPED, &steps), None);
        h.stop();
        assert_eq!(Helper::live(&h.turns[0]), None, "nothing runs after Stop");
        for i in 0..4 {
            h.ask(&format!("q{i}"));
            h.failed(&format!("q{i}"));
        }
        let older: Vec<&str> = h.earlier(2, 2).map(|t| t.asked.as_str()).collect();
        assert_eq!(older, ["q1", "q0"]);
        assert!(!h.may_act(), "unknown is off");
    }
}
