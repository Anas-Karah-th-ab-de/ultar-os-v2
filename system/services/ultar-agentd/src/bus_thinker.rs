//! The model the helper thinks with, on the system bus: this device's (`llm`, its words shown
//! while it writes), a cloud model of the person, or one a paired device lends (`mesh.think`).

use crate::model::{Thinker, MAX_TOKENS, WORKSHOP_TOKENS};
use crate::toolbox::CALL_TIME;
use std::time::Duration;
use ultar_bus::messages::agent::Brain;
use ultar_bus::messages::llm::{self, Complete, CompleteStream, Completion, Piece, Trouble};
use ultar_bus::messages::llm_cloud::CloudComplete;
use ultar_bus::messages::mesh_model::{self, Think};
use ultar_bus::{BusError, Client, ErrorCode, TypedSubscription};

/// How long a cloud model may take for one answer, and for a long one in the workshop.
const CLOUD_TIME: Duration = Duration::from_secs(125);
const CLOUD_LONG_TIME: Duration = Duration::from_secs(450);
/// How long the helper waits for the next words before it looks whether the answer is there.
const PIECE_WAIT: Duration = Duration::from_millis(40);

/// How long the answer is waited for: this device's model, and one that a paired device lends,
/// may have to load first (OFFEN-PLAN 11.24 a).
fn wait(brain: &Brain, max_tokens: u32) -> Duration {
    match brain {
        Brain::Local => llm::answer_time(max_tokens),
        Brain::Mesh(_) => mesh_model::answer_time(max_tokens) + CALL_TIME,
        _ if max_tokens > MAX_TOKENS => CLOUD_LONG_TIME,
        _ => CLOUD_TIME,
    }
}

/// A number for one answer that no other caller of the model is likely to use.
fn next_stream() -> u64 {
    static NEXT: std::sync::OnceLock<std::sync::atomic::AtomicU64> = std::sync::OnceLock::new();
    let first = || u64::from_str_radix(&crate::untrusted::nonce(), 16).unwrap_or_default();
    let next = NEXT.get_or_init(|| first().into());
    next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The model on the bus: this device's, or a paired device's through the mesh.
pub struct BusThinker<'a> {
    /// The helper's connection.
    pub client: &'a Client,
    /// Where to think.
    pub brain: Brain,
    /// Why the last answer did not come.
    trouble: std::cell::Cell<Trouble>,
    /// The words of answers being written (`llm.piece`), followed from the first one on.
    pieces: std::cell::OnceCell<Option<TypedSubscription<Piece>>>,
}

impl Thinker for BusThinker<'_> {
    fn think(&self, system: &str, prompt: &str) -> Option<String> {
        self.ask(system, prompt, MAX_TOKENS)
    }

    fn think_long(&self, system: &str, prompt: &str) -> Option<String> {
        self.ask(system, prompt, WORKSHOP_TOKENS)
    }

    fn think_shown(
        &self,
        system: &str,
        prompt: &str,
        long: bool,
        show: &mut dyn FnMut(&str),
    ) -> Option<String> {
        let max_tokens = if long { WORKSHOP_TOKENS } else { MAX_TOKENS };
        if self.brain != Brain::Local {
            return self.ask(system, prompt, max_tokens);
        }
        let ask = CompleteStream {
            system: system.to_owned(),
            prompt: prompt.to_owned(),
            max_tokens,
            stream: next_stream(),
        };
        self.heard(self.streamed(&ask, wait(&self.brain, max_tokens), show))
    }

    fn trouble(&self) -> Trouble {
        self.trouble.get()
    }
}

impl<'a> BusThinker<'a> {
    /// The model at `brain`.
    pub fn new(client: &'a Client, brain: Brain) -> Self {
        Self {
            client,
            brain,
            trouble: Default::default(),
            pieces: Default::default(),
        }
    }

    /// Asks this device's model and shows its words while it writes. The answer is the reply of
    /// the call; a piece that is missing only ends the showing.
    fn streamed(
        &self,
        ask: &CompleteStream,
        wait: Duration,
        show: &mut dyn FnMut(&str),
    ) -> Result<Completion, BusError> {
        let client = self.client;
        let pieces = self.pieces.get_or_init(|| client.subscribe().ok());
        let Some(pieces) = pieces else {
            return client.call(ask, wait);
        };
        std::thread::scope(|scope| {
            let call = std::thread::Builder::new()
                .name("think".into())
                .spawn_scoped(scope, || client.call(ask, wait));
            let Ok(call) = call else {
                return client.call(ask, wait);
            };
            let (mut words, mut next, mut whole) = (String::new(), 0, true);
            while !call.is_finished() {
                match pieces.recv_timeout(PIECE_WAIT) {
                    Ok(piece) if piece.stream != ask.stream => {}
                    Ok(piece) if whole && piece.seq == next => {
                        next += 1;
                        words.push_str(&piece.text);
                        show(&words);
                    }
                    Err(BusError::Timeout) => {}
                    // one is missing, or the bus is going
                    Ok(_) => whole = false,
                    Err(_) => {
                        whole = false;
                        std::thread::sleep(PIECE_WAIT);
                    }
                }
            }
            call.join().unwrap_or(Err(BusError::Closed))
        })
    }

    /// The model's words, or none – then why is kept for the person.
    fn heard(&self, reply: Result<Completion, BusError>) -> Option<String> {
        let trouble = match reply {
            Ok(said) if said.ok => return Some(said.text),
            Ok(said) => said.trouble,
            Err(BusError::Timeout) => Trouble::Slow,
            // the service that has the model is not on the bus (it ended, it is starting)
            Err(BusError::Remote(ErrorCode::UnknownService)) => Trouble::Gone,
            Err(_) => Trouble::Other,
        };
        self.trouble.set(trouble);
        None
    }

    fn ask(&self, system: &str, prompt: &str, max_tokens: u32) -> Option<String> {
        let (system, prompt) = (system.to_owned(), prompt.to_owned());
        let wait = wait(&self.brain, max_tokens);
        match &self.brain {
            Brain::Minimal => None,
            Brain::Local => {
                let ask = Complete {
                    system,
                    prompt,
                    max_tokens,
                };
                self.heard(self.client.call(&ask, wait))
            }
            Brain::Cloud => {
                let ask = CloudComplete {
                    system,
                    prompt,
                    max_tokens,
                };
                self.heard(self.client.call(&ask, wait))
            }
            Brain::Mesh(device) => {
                let ask = Think {
                    device: Some(device.clone()),
                    system,
                    prompt,
                    max_tokens,
                };
                let reply = self.client.call(&ask, wait).ok()?;
                reply.ok.then_some(reply.text)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whoever passes a question on waits longer than the one it asks: helper, mesh here, mesh
    /// there, model service – and the time a model needs to load counts for none of them.
    #[test]
    fn a_model_that_has_to_load_first_is_waited_for() {
        for tokens in [MAX_TOKENS, WORKSHOP_TOKENS] {
            let there = llm::think_time(tokens) + llm::LOAD_TIME;
            assert!(wait(&Brain::Local, tokens) > there);
            assert!(mesh_model::answer_time(tokens) > llm::answer_time(tokens));
            let lent = wait(&Brain::Mesh("desk".into()), tokens);
            assert!(lent > mesh_model::answer_time(tokens));
        }
        assert!(wait(&Brain::Local, WORKSHOP_TOKENS) > wait(&Brain::Local, MAX_TOKENS));
        assert!(
            wait(&Brain::Cloud, MAX_TOKENS) < llm::LOAD_TIME,
            "nothing loads there"
        );
    }
}
