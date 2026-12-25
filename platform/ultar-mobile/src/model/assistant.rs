//! The model card of the phone's helper sheet (board CompactHelperModel; OFFEN-PLAN 5.14b): the
//! packs as the model-pack service reports them (`model.state`), the size the person chose, and
//! "Later". Installing asks in the system dialog of the model-pack service.

use ultar_bus::messages::agent::Progress;
use ultar_bus::messages::agent_words::Block;
use ultar_bus::messages::model::{Fit, ModelState, Pack, Phase};

/// The card's state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModelCard {
    /// `model.state` (`None`: no model-pack service on this phone).
    pub state: Option<ModelState>,
    /// The id of the pack the person chose (`None`: the one the service marks best).
    pub chosen: Option<String>,
    /// "Later": the card stays closed while the shell runs.
    pub later: bool,
    /// The handbook's question about a section, shown above the card.
    pub question: Question,
}

/// "Ask the assistant about this" of the handbook (`shell.ask_about`, board CompactManual): the
/// app names only the section; the shell words the question itself, shows it in the sheet and
/// sends it only when the person taps "Send".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Question {
    /// The section's id (`None`: no question).
    pub section: Option<String>,
    /// The question in the shell's words (its catalogue, the id as data).
    pub text: String,
    /// The person sent it.
    pub sent: bool,
    /// What the helper says so far, while its model still writes (OFFEN-PLAN 5.1b).
    pub saying: Option<String>,
    /// The helper's answer in its parts (`Some(None)`: it could not be asked).
    pub answer: Option<Option<Vec<Block>>>,
}

impl Question {
    /// A new question about `section` (an id of the handbook's shape) worded as `text`.
    pub fn about(section: String, text: String) -> Question {
        Question {
            section: Some(section),
            text,
            ..Question::default()
        }
    }

    /// The helper moved on; `false` when nothing asked here waits for it.
    pub fn progress(&mut self, progress: Progress) -> bool {
        if !self.sent || self.answer.is_some() {
            return false;
        }
        self.saying = match progress {
            Progress::Saying(words) => Some(words),
            Progress::Step(_) | Progress::Waiting(_) => None,
        };
        true
    }
}

impl ModelCard {
    /// Whole models (an addition is never alone) that are not installed, in the service's
    /// order: the sizes the card offers.
    pub fn offered(&self) -> Vec<&Pack> {
        let all = self.state.iter().flat_map(|s| &s.packs);
        all.filter(|p| p.fit != Fit::Addition && !p.installed)
            .collect()
    }

    /// Whether `pack` fits this phone (it can be chosen).
    pub fn fits(pack: &Pack) -> bool {
        matches!(pack.fit, Fit::Best | Fit::Fits)
    }

    /// The pack "Install" installs: the chosen one, else the best that fits.
    pub fn choice(&self) -> Option<&Pack> {
        let offered = self.offered();
        let chosen = self.chosen.as_deref();
        let by_choice = chosen.and_then(|c| offered.iter().find(|p| p.id == c && Self::fits(p)));
        let best = || {
            let fit = || offered.iter().filter(|p| Self::fits(p));
            fit().find(|p| p.fit == Fit::Best).or_else(|| fit().next())
        };
        by_choice.or_else(best).copied()
    }

    /// Chooses offered size `i`; `false` when it does not fit.
    pub fn choose(&mut self, i: usize) -> bool {
        let pick = self
            .offered()
            .get(i)
            .filter(|p| Self::fits(p))
            .map(|p| p.id.clone());
        match pick {
            Some(id) => {
                self.chosen = Some(id);
                true
            }
            None => false,
        }
    }

    /// The service is busy with a job.
    pub fn busy(&self) -> bool {
        self.state.as_ref().is_some_and(|s| {
            matches!(
                s.phase,
                Phase::Confirming | Phase::Copying | Phase::Assembling
            )
        })
    }

    /// The card is offered: the service offers a size and nothing is installed yet (or a job
    /// runs), and the person did not say "Later".
    pub fn wanted(&self) -> bool {
        let installed = self
            .state
            .iter()
            .flat_map(|s| &s.packs)
            .any(|p| p.installed);
        !self.later && !self.offered().is_empty() && (!installed || self.busy())
    }

    /// Takes a new `model.state`; a chosen pack that is gone is forgotten.
    pub fn set(&mut self, state: ModelState) {
        self.state = Some(state);
        let chosen = self.chosen.take();
        self.chosen = chosen.filter(|c| self.offered().iter().any(|p| &p.id == c));
    }
}
