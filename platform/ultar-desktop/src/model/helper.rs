//! The helper's own surface (boards HelperSheet, HelperConfirm): what the person asked,
//! each step the helper took for it as it happens, and what it answered. Kept while the
//! shell runs; the lasting list is the helper's own (Settings › Assistant).

use super::Open;
use ultar_bus::messages::agent::{
    Answer, AskMode, Brain, Card, CardState, Progress, StepOutcome, MAX_ATTACH,
};
use ultar_shell_host::talk::Talk;
pub use ultar_shell_host::talk::{CardNote, Live, Turn, MAX_ASK, MAX_TURNS};

/// The shell as the sender of its own notifications.
pub(crate) const SHELL: &str = "org.ultar.shell";

/// What the shell says itself when the person stopped waiting, and when no answer came.
const STOPPED: &str = "desk.helper.stopped";
const FAILED: &str = "desk.helper.failed";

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
    pub turns: Talk,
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

/// How a request went as a whole ([`Turn::verdict`]).
pub fn verdict(turn: &Turn) -> Option<StepOutcome> {
    turn.verdict()
}

impl Helper {
    /// The row after the steps of `turn` while it runs: working, or waiting for the person.
    pub fn live(turn: &Turn) -> Option<Live> {
        turn.live()
    }

    /// The requests before the shown ones, newest first (at most `most`).
    pub fn earlier(&self, shown: usize, most: usize) -> impl Iterator<Item = &Turn> {
        self.turns.earlier(shown, most)
    }

    /// Acting is switched on (`assistant.act`); unknown counts as off.
    pub fn may_act(&self) -> bool {
        self.acts == Some(true)
    }

    /// The helper is at a request.
    pub fn busy(&self) -> bool {
        self.turns.busy()
    }

    /// Notes a new request; `None` while another one runs or when there is nothing to ask.
    pub fn ask(&mut self, text: &str) -> Option<String> {
        self.ask_keeping(text, false)
    }

    /// Like [`Helper::ask`]; `keep` leaves the typed text in the field (a question about the
    /// screen asked with the button, while the field held something else).
    pub fn ask_keeping(&mut self, text: &str, keep: bool) -> Option<String> {
        let asked = self.turns.ask(text)?;
        if !keep {
            self.query.clear();
        }
        Some(asked)
    }

    /// The request being answered moved on; `false` when none is running.
    pub fn progress(&mut self, progress: Progress) -> bool {
        self.turns.progress(progress)
    }

    /// The answer to `asked`; `false` when nobody waits for it here (asked elsewhere, or
    /// the person stopped waiting).
    pub fn answer(&mut self, asked: &str, answer: Answer) -> bool {
        self.turns.answer(asked, answer)
    }

    /// The helper did not answer `asked`; `false` when nobody waits for it here.
    pub fn failed(&mut self, asked: &str) -> bool {
        self.turns.failed(asked, FAILED)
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
        self.turns.card(&card)
    }

    /// The person stops waiting: what was done stays done and stays listed.
    pub fn stop(&mut self) -> bool {
        self.turns.stop(STOPPED)
    }
}

/// The request asked here moved on. When it waits for the person in another window – the system
/// dialog, the choice of a file to send – the sheet makes room: it lay over that window and kept
/// the keyboard. The figure says that the helper waits; the sheet comes back with Super+H, the
/// answer as a banner.
pub fn moved_on(d: &mut crate::model::Desktop, progress: Progress) {
    let waits = matches!(progress, Progress::Waiting(_));
    if d.overview.helper.progress(progress) && waits && d.open == Open::Helper {
        d.open = Open::None;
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

    /// (the rules of the conversation itself: `ultar_shell_host::talk`)
    #[test]
    fn a_sent_request_empties_the_field_unless_it_was_the_buttons() {
        let mut h = Helper {
            query: "typed".into(),
            ..Helper::default()
        };
        assert_eq!(
            h.ask_keeping("the screen", true).as_deref(),
            Some("the screen")
        );
        assert_eq!(h.query, "typed");
        assert!(h.stop() && !h.stop());
        assert_eq!(h.turns[0].said.as_ref().unwrap().key, STOPPED);
        assert_eq!(h.ask("typed").as_deref(), Some("typed"));
        assert!(h.query.is_empty() && h.failed("typed"));
        assert_eq!(h.turns[1].said.as_ref().unwrap().key, FAILED);
        assert_eq!(verdict(&h.turns[1]), Some(StepOutcome::Failed));
        assert!(!h.may_act(), "unknown is off");
    }
}
