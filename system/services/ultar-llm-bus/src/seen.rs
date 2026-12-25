//! What the model service can do now, for `llm.state` – and what is known of it while it does
//! not answer: loading a large model takes the whole disk, and for a minute or two even a look
//! at the list of models gets no answer in time (Gerätelauf 24.12.2026: the helper's sign fell
//! from "local" to "fixed commands only" while the model loaded). A model service that is there
//! and only slow is not gone.

use crate::backend::{class_of, model_list, pick_class, Backend};
use serde_json::Value;
use std::time::Instant;
use ultar_bus::messages::llm::{LlmState, ModelClass, Trouble, LOAD_TIME};

/// One look at the model service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// It answered: this is what it can do (nothing, when it is not there).
    Now(LlmState),
    /// It is there, but did not answer all of it in time.
    Busy {
        /// It says itself that it loads a model.
        loading: bool,
    },
}

/// The model service says that it loads a model.
fn loads(health: &Value) -> bool {
    health["engine"].as_str() == Some("loading")
}

/// Ready when a model is installed; the class is that of the largest one of the wanted class
/// (`assistant.model`), else of the model in use, else of the largest installed one.
fn state_of(health: &Value, models: &Value, want: Option<ModelClass>) -> LlmState {
    let list = model_list(models);
    let loaded = health["model"].as_str().unwrap_or("");
    let in_use = || {
        list.iter()
            .find(|(id, _)| !loaded.is_empty() && id == loaded)
    };
    let chosen = want
        .and_then(|class| pick_class(&list, class))
        .or_else(in_use)
        .or_else(|| list.iter().max_by_key(|(_, bytes)| *bytes));
    chosen.map_or_else(LlmState::default, |(id, bytes)| LlmState {
        ready: true,
        model: id.chars().take(96).collect(),
        class: class_of(*bytes),
        loading: loads(health),
    })
}

impl Backend {
    /// Looks at the model service; `want` is the size the person chose.
    pub fn look(&self, want: Option<ModelClass>) -> Seen {
        let health = self.asked("/health");
        let models = self.asked("/v1/models");
        let slow = |looked: &Result<Value, Trouble>| matches!(looked, Err(Trouble::Slow));
        if slow(&health) || slow(&models) {
            let loading = health.is_ok_and(|health| loads(&health));
            return Seen::Busy { loading };
        }
        Seen::Now(match (health, models) {
            (Ok(health), Ok(models)) => state_of(&health, &models, want),
            _ => LlmState::default(),
        })
    }

    /// What the model service can do now, without a choice of the size.
    pub fn state(&self) -> LlmState {
        self.state_with(None)
    }

    /// Like [`Backend::state`] for the size `want`; nothing while it does not answer.
    pub fn state_with(&self, want: Option<ModelClass>) -> LlmState {
        match self.look(want) {
            Seen::Now(state) => state,
            Seen::Busy { .. } => LlmState::default(),
        }
    }
}

/// What is known of the model service: its last answer, and for how long that still counts.
#[derive(Debug, Default)]
pub struct Known {
    state: LlmState,
    /// When it last answered.
    at: Option<Instant>,
}

impl Known {
    /// What counts after this look. A service that is there but slow is what it was, at most for
    /// the time a model may take to load ([`LOAD_TIME`]); one that says it loads has a model.
    pub fn after(&mut self, seen: Seen) -> LlmState {
        match seen {
            Seen::Now(state) => {
                self.at = Some(Instant::now());
                self.state = state;
            }
            Seen::Busy { loading } => {
                let since = *self.at.get_or_insert_with(Instant::now);
                if since.elapsed() > LOAD_TIME {
                    self.state = LlmState::default();
                } else if loading {
                    self.state.ready = true;
                    self.state.loading = true;
                }
            }
        }
        self.state.clone()
    }

    #[cfg(test)]
    fn answered(ago: std::time::Duration, state: LlmState) -> Self {
        let at = Instant::now().checked_sub(ago);
        Self { state, at }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;

    fn ready() -> LlmState {
        LlmState {
            ready: true,
            model: "big".into(),
            class: ModelClass::Large,
            loading: false,
        }
    }

    #[test]
    fn a_slow_model_service_is_what_it_was_for_as_long_as_a_model_may_load() {
        let mut known = Known::default();
        assert_eq!(known.after(Seen::Now(ready())), ready());
        // no answer in time: still the same model; when it says so, it loads
        assert_eq!(known.after(Seen::Busy { loading: false }), ready());
        let loads = LlmState {
            loading: true,
            ..ready()
        };
        assert_eq!(known.after(Seen::Busy { loading: true }), loads);
        assert_eq!(known.after(Seen::Busy { loading: false }), loads);
        assert_eq!(known.after(Seen::Now(ready())), ready(), "loaded");
        // gone is gone at once, and slow does not count for ever
        assert_eq!(
            known.after(Seen::Now(LlmState::default())),
            LlmState::default()
        );
        let long = LOAD_TIME + Duration::from_secs(1);
        let mut old = Known::answered(long, ready());
        assert_eq!(old.after(Seen::Busy { loading: true }), LlmState::default());
    }

    #[test]
    fn a_service_that_loads_from_its_start_on_has_a_model() {
        let mut known = Known::default();
        assert!(!known.after(Seen::Busy { loading: false }).ready);
        let state = known.after(Seen::Busy { loading: true });
        assert!(state.ready && state.loading);
    }

    #[test]
    fn the_state_says_whether_the_model_loads() {
        let models = json!({ "data": [
            { "id": "small", "meta": { "bytes": 1_000 } },
            { "id": "big", "meta": { "bytes": 9_000_000_000u64 } }
        ]});
        let health = |engine: &str| json!({ "engine": engine, "model": "small" });
        let state = state_of(&health("loading"), &models, None);
        assert_eq!((state.model.as_str(), state.loading), ("small", true));
        let state = state_of(&health("idle"), &models, Some(ModelClass::Large));
        assert_eq!((state.model.as_str(), state.loading), ("big", false));
        assert!(!state_of(&health("loading"), &json!({}), None).ready);
    }
}
