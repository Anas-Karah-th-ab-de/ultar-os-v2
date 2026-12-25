//! The clicks of the helper's page: the conversation (board CompactHelper, OFFEN-PLAN 5.4), what it
//! proposes by itself, and the model card (board CompactHelperModel) with the handbook's question
//! (board CompactManual).

use crate::app::Effect;
use crate::click::Click;
use crate::model::assistant::Question;
use crate::model::helper::{self, EXAMPLES};
use crate::model::{Mobile, Screen};
use ultar_i18n::Translator;

/// The Settings page of the helper.
const SETTINGS: &str = "assistant";

/// Carries out a click of the helper's page; `None` for every other click.
pub fn click(m: &mut Mobile, click: &Click, effects: &mut Vec<Effect>) -> Option<bool> {
    let card = &mut m.status.assistant;
    Some(match click {
        // without a model of its own the helper's page begins with the model card
        Click::Voice if card.wanted() => {
            m.go(Screen::Helper);
            true
        }
        Click::Helper => {
            card.question = Question::default();
            m.go(Screen::Helper);
            true
        }
        Click::ModelTier(i) => card.choose(*i),
        Click::ModelInstall => {
            if let Some(p) = card.choice().filter(|_| !card.busy()) {
                effects.push(Effect::ModelInstall(p.id.clone()));
            }
            false
        }
        Click::AskSend => {
            let q = &mut card.question;
            if q.section.is_some() && !q.sent {
                q.sent = true;
                effects.push(Effect::AskHelper(q.text.clone()));
            }
            true
        }
        Click::ModelLater => {
            card.later = true;
            m.go(Screen::Home);
            true
        }
        _ => return talk(m, click, effects),
    })
}

/// The clicks of the conversation.
fn talk(m: &mut Mobile, click: &Click, effects: &mut Vec<Effect>) -> Option<bool> {
    let helper = &mut m.status.helper;
    Some(match click {
        Click::HelperSend => match helper.send() {
            Some(asked) => {
                effects.push(Effect::AskHelper(asked));
                true
            }
            None => false,
        },
        // the person no longer waits, and the helper itself uses no further tool
        Click::HelperStop => {
            let stopped = helper.talk.stop(helper::STOPPED);
            effects.extend(stopped.then_some(Effect::StopHelper));
            stopped
        }
        Click::HelperProposal(id, yes) => match helper.proposed.take_if(|p| p.0 == *id) {
            Some((id, _)) => {
                effects.push(Effect::AnswerProposal(id, *yes));
                true
            }
            None => false,
        },
        Click::HelperSettings => {
            effects.push(Effect::Settings(Some(SETTINGS)));
            m.go(Screen::Home);
            true
        }
        _ => return None,
    })
}

/// An example was tapped: it goes into the field, in the person's language; they send it.
pub fn example(m: &mut Mobile, i: usize, tr: &Translator) -> bool {
    let Some(key) = EXAMPLES.get(i) else {
        return false;
    };
    let words = tr.t(key).into_owned();
    m.status.helper.typed(&words);
    true
}
