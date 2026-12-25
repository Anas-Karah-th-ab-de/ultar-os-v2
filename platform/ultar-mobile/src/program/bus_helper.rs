//! What the helper and voice control report to the phone's shell (OFFEN-PLAN 5.4): where it
//! thinks, how far a request is, its cards, what it proposes, and whether a request is heard.

use super::bus::CALL;
use super::bus_map::text_of;
use crate::app::Effect;
use crate::model::{helper, Mobile};
use ultar_bus::messages::agent::{AgentState, Cancel, Card, Progress};
use ultar_bus::messages::agent_suggest::{Suggestion, SuggestionAnswer};
use ultar_bus::messages::voice::VoiceState;
use ultar_bus::{Client, Text, Topic, TypedSubscription};
use ultar_i18n::Translator;

/// The helper's topics.
pub struct HelperTopics {
    state: Option<TypedSubscription<AgentState>>,
    progress: Option<TypedSubscription<Progress>>,
    cards: Option<TypedSubscription<Card>>,
    proposed: Option<TypedSubscription<Suggestion>>,
    voice: Option<TypedSubscription<VoiceState>>,
}

fn next<T: Topic>(sub: &Option<TypedSubscription<T>>) -> Option<T> {
    sub.as_ref()?.try_recv().ok().flatten()
}

impl HelperTopics {
    /// Subscribes to each topic.
    pub fn subscribe(client: &Client) -> HelperTopics {
        HelperTopics {
            state: client.subscribe().ok(),
            progress: client.subscribe().ok(),
            cards: client.subscribe().ok(),
            proposed: client.subscribe().ok(),
            voice: client.subscribe().ok(),
        }
    }

    /// Takes what arrived; `true` when something shown changed.
    pub fn poll(&self, m: &mut Mobile, tr: &Translator) -> bool {
        let mut changed = false;
        while let Some(state) = next(&self.state) {
            m.status.helper.state = Some(state);
            changed = true;
        }
        while let Some(p) = next(&self.progress) {
            changed |= m.status.assistant.question.progress(p.clone());
            changed |= m.status.helper.talk.progress(p);
        }
        while let Some(card) = next(&self.cards) {
            let say = |t: &Text| text_of(t, tr).unwrap_or_default();
            helper::card(m, &card, &say);
            changed = true;
        }
        while let Some(card) = next(&self.proposed) {
            helper::propose(m, card);
            changed = true;
        }
        // (only the glow follows it: nothing of the shell is built again)
        while let Some(voice) = next(&self.voice) {
            m.status.helper.glow.set_voice(voice.phase);
        }
        changed
    }
}

/// Carries out "Stop" and the answer to a proposal (best effort).
pub fn run(client: &Client, effect: &Effect) {
    let _ = match effect {
        Effect::StopHelper => client.call(&Cancel {}, CALL).map(|_| ()),
        Effect::AnswerProposal(id, yes) => {
            let (id, yes) = (*id, *yes);
            client.call(&SuggestionAnswer { id, yes }, CALL).map(|_| ())
        }
        _ => Ok(()),
    };
}
