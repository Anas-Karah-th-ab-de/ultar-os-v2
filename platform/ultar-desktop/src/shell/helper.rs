//! The helper's sheet (Super+H, the helper's figure, the quick settings' button, a request
//! from the search): ask, ask about the screen (Super+Shift+H), see each step, stop waiting,
//! open what the helper may do.

use super::bar::{launch, SETTINGS};
use super::{Effect, Opening, Outcome, Shell};
use crate::model::helper::{ModelCard, MAX_ASK};
use crate::model::services::Call;
use crate::model::Open;
use ultar_bus::messages::agent::AskMode;

/// The setting of incognito (`ultar_bus::messages::agent_reach::INCOGNITO_KEY`).
pub const INCOGNITO: &str = "assistant.incognito";

/// The Settings page of the helper.
pub const SETTINGS_PAGE: &str = "assistant";

/// Opens or closes the sheet. Without the helper service the sheet says that the helper is
/// off and leads to Settings › Assistant – a key or button that did nothing left the person
/// with no sign that a helper exists.
pub(super) fn toggle(s: &mut Shell) -> Outcome {
    s.toggle(Open::Helper)
}

/// Text typed into the field.
pub(super) fn typed(s: &mut Shell, text: &str) -> Outcome {
    s.d.overview.helper.query = text.chars().take(MAX_ASK).collect();
    Outcome {
        effects: Vec::new(),
        bar: false,
        popup: true,
    }
}

fn ask(s: &mut Shell, text: &str) -> Outcome {
    let mode = s.d.overview.helper.mode;
    ask_as(s, text, mode, false)
}

fn ask_as(s: &mut Shell, text: &str, mode: AskMode, keep: bool) -> Outcome {
    if !s.d.overview.sources.helper {
        return Outcome::none();
    }
    let Some(asked) = s.d.overview.helper.ask_keeping(text, keep) else {
        return Outcome::none();
    };
    let passage = std::mem::take(&mut s.d.overview.helper.passage);
    let call = if mode == AskMode::Clip && !passage.is_empty() {
        Call::AskPassage(asked, passage)
    } else {
        Call::AskHelper(asked, mode)
    };
    let mut out = Outcome::surfaces();
    out.effects.push(Effect::Service(call));
    out
}

/// The key of the question the button and Super+Shift+H ask when the field is empty.
pub const LOOK_QUESTION: &str = "desk.helper.look.question";

/// "What is on the screen?" (the sheet's button, Super+Shift+H): the sheet opens and the
/// helper is asked about the screen – the typed question, or the plain one. The helper looks
/// once, after the system dialog; the compositor blacks out system dialogs, the on-screen
/// keyboard and the shell's sheets (this one too) before anything leaves it.
pub(super) fn look(s: &mut Shell) -> Outcome {
    if !s.d.overview.sources.helper {
        // the sheet says that the helper is off and leads to its settings
        s.d.open = Open::Helper;
        return Outcome::surfaces();
    }
    let typed = s.d.overview.helper.query.trim().to_owned();
    let (question, keep) = if typed.is_empty() {
        (s.tr.t(LOOK_QUESTION).to_string(), true)
    } else {
        (typed, false)
    };
    s.d.open = Open::Helper;
    let mut out = ask_as(s, &question, AskMode::Screen, keep);
    out.popup = true;
    out
}

impl Shell {
    /// The copied text arrived: the passage of the next request, while the tab is still open.
    pub fn on_passage(&mut self, text: &str) -> Outcome {
        let open = self.d.open == Open::Helper;
        if !open || self.d.overview.helper.mode != AskMode::Clip {
            return Outcome::none();
        }
        self.d.overview.helper.take_passage(text);
        Outcome::surfaces()
    }

    /// The helper's figure was clicked: the sheet opens or closes (as Super+H).
    pub fn toggle_helper(&mut self) -> Outcome {
        toggle(self)
    }
}

/// Enter or "Send": the typed request goes to the helper.
pub(super) fn send(s: &mut Shell) -> Outcome {
    let text = s.d.overview.helper.query.clone();
    ask(s, &text)
}

/// "Ask the helper" in the search: the sheet opens and shows the steps; while the helper
/// is still busy the answer comes as a notification.
pub(super) fn ask_from_search(s: &mut Shell, text: &str) -> Outcome {
    s.d.overview.query.clear();
    if s.d.overview.helper.busy() {
        s.d.open = Open::None;
        let ask = Call::AskHelper(text.to_owned(), s.d.overview.helper.mode);
        return Outcome::effect_and_close(Effect::Service(ask));
    }
    s.d.open = Open::Helper;
    ask(s, text)
}

/// An example request: it goes into the field; the person sends it.
pub(super) fn suggest(s: &mut Shell, i: usize) -> Outcome {
    let Some(key) = crate::view::helper::SUGGESTIONS.get(i) else {
        return Outcome::none();
    };
    let text = s.tr.t(key).to_string();
    typed(s, &text)
}

/// "Stop": the person no longer waits; what was done stays done.
pub(super) fn stop(s: &mut Shell) -> Outcome {
    if s.d.overview.helper.stop() {
        // the helper itself stops too: no further tool is used for the request
        let mut out = Outcome::surfaces();
        out.effects.push(Effect::Service(Call::StopHelper));
        out
    } else {
        Outcome::none()
    }
}

/// The gear: what the helper reaches and did, in Settings.
pub(super) fn settings(s: &mut Shell) -> Outcome {
    launch(s, SETTINGS, Opening::settings_page(SETTINGS_PAGE))
}

/// A tab of the quick question: how the next request is meant.
pub(super) fn mode(s: &mut Shell, index: usize) -> Outcome {
    if !s.d.overview.helper.choose(index) {
        return Outcome::none();
    }
    let mut out = Outcome::surfaces();
    s.d.overview.helper.passage.clear();
    if s.d.overview.helper.mode == AskMode::Clip {
        // what the person copied, read now that they chose to ask about it – never before
        out.effects.push(Effect::ReadPassage);
    }
    out
}

/// Incognito on or off (Super+Shift+P, the switch of the sheet): the setting is the truth,
/// the sheet shows the new state at once.
pub(super) fn incognito(s: &mut Shell) -> Outcome {
    if !s.d.overview.sources.helper {
        return Outcome::none();
    }
    let on = !s.d.overview.helper.incognito;
    s.d.overview.helper.incognito = on;
    let mut out = Outcome::surfaces();
    let value = ultar_bus::messages::settings::SettingValue::Flag(on);
    out.effects
        .push(Effect::Setting(INCOGNITO.to_owned(), value));
    out
}

/// Esc in the sheet: a running request stops first, the sheet closes on the next Esc.
pub(super) fn escape(s: &mut Shell) -> Outcome {
    if s.d.overview.helper.busy() {
        stop(s)
    } else {
        s.close()
    }
}

/// The model card (board HelperModelSheet): the person chose size `i` (the packs in the order
/// of the card; one that does not fit cannot be chosen).
pub(super) fn model_tier(s: &mut Shell, i: usize) -> Outcome {
    let card = &mut s.d.overview.helper.model;
    let pick = card
        .packs()
        .get(i)
        .filter(|p| ModelCard::fits(p) && !p.installed)
        .map(|p| p.id.clone());
    match pick {
        Some(id) => {
            card.chosen = Some(id);
            Outcome::surfaces()
        }
        None => Outcome::none(),
    }
}

/// "Install": the model-pack service asks an administrator in the system dialog, then loads,
/// checks and sets up the signed pack; its progress comes with `model.state`.
pub(super) fn model_install(s: &mut Shell) -> Outcome {
    let card = &s.d.overview.helper.model;
    if card.busy() {
        return Outcome::none();
    }
    let Some(id) = card.choice().map(|p| p.id.clone()) else {
        return Outcome::none();
    };
    let mut out = Outcome::surfaces();
    let ask = Call::ModelInstall(id, s.tr.lang());
    out.effects.push(Effect::Service(ask));
    out
}

/// "Remove": the service asks first, shared files stay.
pub(super) fn model_remove(s: &mut Shell) -> Outcome {
    let card = &s.d.overview.helper.model;
    if card.busy() {
        return Outcome::none();
    }
    let Some(id) = card.installed().map(|p| p.id.clone()) else {
        return Outcome::none();
    };
    let mut out = Outcome::surfaces();
    let ask = Call::ModelRemove(id, s.tr.lang());
    out.effects.push(Effect::Service(ask));
    out
}

/// "Later": the card closes while the shell runs; the helper answers from the handbook.
pub(super) fn model_later(s: &mut Shell) -> Outcome {
    s.d.overview.helper.model.later = true;
    Outcome::surfaces()
}

/// The text the field holds after the handbook asked about `section` (board ManualReader).
pub const ASK_ABOUT: &str = "desk.helper.ask_about";

impl Shell {
    /// The handbook's "Ask the helper about this": the sheet opens with the question about the
    /// section in the field, in the shell's own words with the section's id – the person reads
    /// and sends it (nothing is asked by itself).
    pub fn ask_about(&mut self, section: &str) -> Outcome {
        let text = self
            .tr
            .t_args(ASK_ABOUT, &[("section", ultar_i18n::Arg::Str(section))]);
        self.d.overview.helper.query = text.chars().take(MAX_ASK).collect();
        self.d.open = Open::Helper;
        Outcome::surfaces()
    }
}
