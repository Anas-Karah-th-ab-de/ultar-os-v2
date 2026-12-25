//! The bus side: `llm.state` (retained, looked up regularly), `llm.complete` and
//! `llm.complete_stream` (the answer piece by piece on `llm.piece`); and the
//! model service runs exactly while the person has the assistant switched on
//! (`assistant.enabled` → `init.switch`). The model size the person chose
//! (`assistant.model`) decides which installed model answers and what the state reports.

use crate::backend::{Asked, Backend, Until};
use crate::choice::{self, MODEL_KEY};
use crate::place::{self, PLACE_KEY};
use crate::seen::Known;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::init::{Switch, ERROR_UNKNOWN_SERVICE};
use ultar_bus::messages::llm::{
    think_time, AnswersCancelled, CancelAnswers, Complete, CompleteStream, Completion, LlmState,
    ModelClass, Piece, See, Trouble, MAX_PIECE, MAX_PROMPT, PIECE_EVERY_MS, SERVICE,
};
use ultar_bus::messages::settings::{Changed, Get, SettingValue};
use ultar_bus::Topic;
use ultar_bus::{Call, Client, ErrorCode, IncomingRequest};
use ultar_svckit::{Bus, Service};

/// How often the model service is asked what it can do.
pub const TICK: Duration = Duration::from_secs(10);
/// How long after switching the model service on its first answer is waited for.
const UP_TIME: Duration = Duration::from_secs(10);
/// How soon after a question, and how often while a model loads, it is looked at again: whoever
/// shows where the helper thinks says "the model is loading", and no longer than it does.
const SOON: Duration = Duration::from_secs(1);

/// The setting the model service follows: the person switched the assistant on.
pub const ENABLED_KEY: &str = "assistant.enabled";
/// The model service's name in the service manager.
pub const MODEL_SERVICE: &str = "llm";
const CALL_TIME: Duration = Duration::from_secs(5);

/// The language model on the bus.
pub struct LlmBus {
    backend: Backend,
    last: Option<LlmState>,
    /// What the model service was at the last looks.
    known: Known,
    /// It is looked at again in a moment.
    soon: bool,
    next: u64,
    waiting: Vec<Waiting>,
    /// What the service manager was last told (`None`: nothing yet).
    switched: Option<bool>,
    /// The model size the person chose (`assistant.model`, default small).
    choice: ModelClass,
    /// The model size was read from the settings service.
    choice_read: bool,
    /// Where the model place is passed to the model service (`None`: not passed on).
    place_file: Option<PathBuf>,
    /// The model place was read from the settings service.
    place_read: bool,
}

impl LlmBus {
    /// The bus face of the model service behind `backend`.
    pub fn new(backend: Backend) -> Self {
        Self {
            backend,
            last: None,
            known: Known::default(),
            soon: false,
            next: 0,
            waiting: Vec::new(),
            switched: None,
            choice: ModelClass::default(),
            choice_read: false,
            place_file: None,
            place_read: false,
        }
    }

    /// Also passes the person's model place (`assistant.model_place`) on in `file`.
    pub fn with_place_file(mut self, file: PathBuf) -> Self {
        self.place_file = Some(file);
        self
    }

    /// Writes the place for the model service; a wrong type changes nothing.
    fn set_place(&mut self, value: &SettingValue) {
        let (Some(file), Some(text)) = (&self.place_file, place::of(value)) else {
            return;
        };
        // not written: the model service keeps the last place; tried again with the next change
        let _ = place::publish(file, &text);
    }

    /// Reads the model place once (at start, and again until the settings service answered).
    fn read_place(&mut self, bus: &Bus<'_, Self>) {
        if self.place_read || self.place_file.is_none() {
            return;
        }
        let _ = bus.later(move |client| {
            let key = PLACE_KEY.to_owned();
            let value = client
                .call(&Get { key }, CALL_TIME)
                .ok()
                .and_then(|r| r.value);
            Box::new(move |service: &mut Self, _: &Bus<'_, Self>| {
                let Some(value) = value else { return };
                service.place_read = true;
                service.set_place(&value);
            })
        });
    }

    fn look(&mut self, bus: &Bus<'_, Self>) {
        let backend = self.backend.clone();
        let choice = self.choice;
        let _ = bus.later(move |_| {
            let seen = backend.look(Some(choice));
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                let state = service.known.after(seen);
                if state.loading {
                    service.look_soon(bus);
                }
                if service.last.as_ref() != Some(&state) {
                    bus.retain(&state);
                    service.last = Some(state);
                }
            })
        });
    }

    /// Looks again in a moment, not only with the next tick (once, however often it is asked).
    fn look_soon(&mut self, bus: &Bus<'_, Self>) {
        if self.soon {
            return;
        }
        self.soon = bus.later(move |_| {
            std::thread::sleep(SOON);
            Box::new(|service: &mut Self, bus: &Bus<'_, Self>| {
                service.soon = false;
                service.look(bus);
            })
        });
    }

    /// The model service runs exactly while the person has the assistant switched on.
    fn switch(&mut self, on: bool, bus: &Bus<'_, Self>) {
        if self.switched == Some(on) {
            return;
        }
        let switch = Switch {
            service: MODEL_SERVICE.to_owned(),
            on,
        };
        let _ = bus.later(move |client| {
            let done = settled(&client.call(&switch, CALL_TIME));
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                // not done: asked again with the next look
                service.switched = done.then_some(on);
                service.look(bus);
                if done && on {
                    Self::look_when_up(service.backend.clone(), bus);
                }
            })
        });
    }

    /// The model service was just switched on: looks again as soon as it answers, not only with
    /// the next tick – a question asked right away finds the model (OFFEN-PLAN 11.24 a).
    fn look_when_up(backend: Backend, bus: &Bus<'_, Self>) {
        let _ = bus.later(move |_| {
            let end = std::time::Instant::now() + UP_TIME;
            while !backend.answers() && std::time::Instant::now() < end {
                std::thread::sleep(Duration::from_millis(100));
            }
            Box::new(|service: &mut Self, bus: &Bus<'_, Self>| service.look(bus))
        });
    }

    /// Reads the model size once (at start, and again until the settings service answered).
    fn read_choice(&mut self, bus: &Bus<'_, Self>) {
        if self.choice_read {
            return;
        }
        let _ = bus.later(move |client| {
            let key = MODEL_KEY.to_owned();
            let value = client
                .call(&Get { key }, CALL_TIME)
                .ok()
                .and_then(|r| r.value);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                let Some(value) = value else { return };
                service.choice_read = true;
                if let Some(class) = choice::of(&value) {
                    service.choice = class;
                }
                service.look(bus);
            })
        });
    }

    /// Reads the setting once (at start, and again until the service manager did it).
    fn follow_setting(&mut self, bus: &Bus<'_, Self>) {
        if self.switched.is_some() {
            return;
        }
        let _ = bus.later(move |client| {
            let key = ENABLED_KEY.to_owned();
            let value = client
                .call(&Get { key }, CALL_TIME)
                .ok()
                .and_then(|r| r.value);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                if let Some(SettingValue::Flag(on)) = value {
                    service.switch(on, bus);
                }
            })
        });
    }

    /// The answer to request `id`, or why there is none.
    fn answer(&mut self, id: u64, answer: Result<String, Trouble>, bus: &Bus<'_, Self>) {
        if let Some(at) = self.waiting.iter().position(|w| w.id == id) {
            let waiting = self.waiting.remove(at);
            let trouble = answer.as_ref().err().copied();
            let _ = waiting.request.reply(&Completion::of(answer));
            // a model that is gone: the state on the bus says so at once, not with the next look
            if trouble.is_some_and(|t| t != Trouble::Stopped) {
                self.look(bus);
            }
        }
    }

    /// Lets `work` answer `request` beside the service; the caller may stop it
    /// ([`CancelAnswers`]).
    fn begin(
        &mut self,
        request: IncomingRequest,
        max_tokens: u32,
        bus: &Bus<'_, Self>,
        work: impl FnOnce(&Client, Backend, Until) -> Result<String, Trouble> + Send + 'static,
    ) {
        self.next += 1;
        let id = self.next;
        let stop = Arc::default();
        let until = Until::new(think_time(max_tokens), &stop);
        let backend = self.backend.clone();
        let started = bus.later(move |client| {
            let answer = work(client, backend, until);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.answer(id, answer, bus);
            })
        });
        if started {
            self.waiting.push(Waiting { id, request, stop });
            // a model that is not in memory is loaded for it
            self.look_soon(bus);
        } else {
            let _ = request.fail(ErrorCode::ServiceBusy);
        }
    }

    fn complete(&mut self, request: IncomingRequest, ask: Complete, bus: &Bus<'_, Self>) {
        let choice = self.choice;
        self.begin(request, ask.max_tokens, bus, move |_, backend, until| {
            let asked = Asked {
                system: &ask.system,
                prompt: &ask.prompt,
                max_tokens: ask.max_tokens,
            };
            backend.complete(Some(choice), &asked, until, &mut |_| {})
        });
    }

    /// `llm.cancel`: every answer `caller` waits for ends now; the connection to the model
    /// service is closed with it, so the model stops computing it.
    fn cancel(&mut self, caller: &str) -> AnswersCancelled {
        let own = self.waiting.iter().filter(|w| w.request.caller() == caller);
        let mut stopped = 0;
        for waiting in own {
            waiting.stop.store(true, Ordering::SeqCst);
            stopped += 1;
        }
        AnswersCancelled { stopped }
    }
}

/// A request whose answer the model is working on.
struct Waiting {
    id: u64,
    request: IncomingRequest,
    stop: Arc<AtomicBool>,
}

/// Gathers the words of an answer into pieces of at most [`MAX_PIECE`] bytes, sent at least
/// every [`PIECE_EVERY_MS`] (fewer events than one per token, still early enough to read along).
pub struct Pieces<'a> {
    stream: u64,
    seq: u32,
    held: String,
    since: std::time::Instant,
    send: &'a mut dyn FnMut(Piece),
}

impl<'a> Pieces<'a> {
    /// Pieces of the answer `stream`, each handed to `send`.
    pub fn new(stream: u64, send: &'a mut dyn FnMut(Piece)) -> Self {
        Self {
            stream,
            seq: 0,
            held: String::new(),
            since: std::time::Instant::now(),
            send,
        }
    }

    /// The next words.
    pub fn words(&mut self, words: &str) {
        for c in words.chars() {
            if self.held.len() + c.len_utf8() > MAX_PIECE {
                self.flush();
            }
            self.held.push(c);
        }
        if self.since.elapsed() >= Duration::from_millis(PIECE_EVERY_MS) {
            self.flush();
        }
    }

    /// Sends what is held.
    pub fn flush(&mut self) {
        self.since = std::time::Instant::now();
        if self.held.is_empty() {
            return;
        }
        let piece = Piece {
            stream: self.stream,
            seq: self.seq,
            text: std::mem::take(&mut self.held),
        };
        self.seq = self.seq.saturating_add(1);
        (self.send)(piece);
    }
}

impl LlmBus {
    /// `llm.complete_stream`: as `llm.complete`, and meanwhile the words go out as `llm.piece`.
    fn complete_stream(
        &mut self,
        request: IncomingRequest,
        ask: CompleteStream,
        bus: &Bus<'_, Self>,
    ) {
        let choice = self.choice;
        let max_tokens = ask.max_tokens;
        self.begin(request, max_tokens, bus, move |client, backend, until| {
            let mut send = |piece: Piece| {
                let _ = client.publish(&piece);
            };
            let mut pieces = Pieces::new(ask.stream, &mut send);
            let asked = Asked {
                system: &ask.system,
                prompt: &ask.prompt,
                max_tokens,
            };
            let mut words = |words: &str| pieces.words(words);
            let answer = backend.complete(Some(choice), &asked, until, &mut words);
            pieces.flush();
            answer
        });
    }

    /// `llm.see`: a model that sees pictures answers about one; without one the answer is
    /// `ok: false` at once (the model service is asked for its list, nothing is loaded).
    fn see(&mut self, request: IncomingRequest, ask: See, bus: &Bus<'_, Self>) {
        self.begin(request, ask.max_tokens, bus, move |_, backend, until| {
            backend.see(&ask.system, &ask.prompt, &ask.jpeg, ask.max_tokens, until)
        });
    }
}

impl Service for LlmBus {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![Changed::TOPIC]
    }

    fn tick_every(&self) -> Option<Duration> {
        Some(TICK)
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        // Until the model service answered: no model.
        bus.retain(&LlmState::default());
        self.last = Some(LlmState::default());
        self.follow_setting(bus);
        self.read_choice(bus);
        self.read_place(bus);
        self.look(bus);
    }

    fn event(&mut self, event: ultar_bus::RawEvent, bus: &Bus<'_, Self>) {
        let Ok(changed) = event.decode::<Changed>() else {
            return;
        };
        match (changed.key.as_str(), &changed.value) {
            (ENABLED_KEY, SettingValue::Flag(on)) => {
                let on = *on;
                self.switched = self.switched.filter(|was| *was == on);
                self.switch(on, bus);
            }
            (MODEL_KEY, value) => {
                if let Some(class) = choice::of(value) {
                    if self.choice != class {
                        self.choice = class;
                        self.look(bus);
                    }
                }
            }
            (PLACE_KEY, value) => self.set_place(value),
            _ => {}
        }
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.method() == CancelAnswers::METHOD {
            let reply = self.cancel(request.caller());
            let _ = request.reply(&reply);
            return;
        }
        if request.method() == See::METHOD {
            match request.decode::<See>() {
                Ok(ask) if ask.fits() => self.see(request, ask, bus),
                _ => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            }
            return;
        }
        if request.method() == CompleteStream::METHOD {
            match request.decode::<CompleteStream>() {
                Ok(ask) if ask.system.len() + ask.prompt.len() <= MAX_PROMPT => {
                    self.complete_stream(request, ask, bus);
                }
                _ => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            }
            return;
        }
        if request.method() != Complete::METHOD {
            let _ = request.fail(ErrorCode::UnknownMethod);
            return;
        }
        match request.decode::<Complete>() {
            Ok(ask) if ask.system.len() + ask.prompt.len() <= MAX_PROMPT => {
                self.complete(request, ask, bus);
            }
            _ => {
                let _ = request.fail(ErrorCode::BadPayload);
            }
        }
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        self.follow_setting(bus);
        self.read_choice(bus);
        self.read_place(bus);
        self.look(bus);
    }
}

/// Whether a switch call needs no repeat: it was done, or the image has no model service
/// (init names it unknown – asking again every few seconds changes nothing and only fills
/// the log).
fn settled<T>(answer: &Result<T, ultar_bus::BusError>) -> bool {
    match answer {
        Ok(_) => true,
        Err(ultar_bus::BusError::Remote(ErrorCode::Service(code))) => {
            *code == ERROR_UNKNOWN_SERVICE
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_gathered_into_pieces_of_whole_characters_in_order() {
        let mut sent: Vec<Piece> = Vec::new();
        let mut send = |p: Piece| sent.push(p);
        let mut pieces = Pieces::new(7, &mut send);
        // 300 Arabic letters (600 bytes) in one go: two pieces, cut between characters
        pieces.words(&"ب".repeat(300));
        pieces.words("!");
        pieces.flush();
        pieces.flush();
        // (on a slow machine the time may cut once more: never more than MAX_PIECE, never empty)
        assert_eq!(sent[0].text.len(), MAX_PIECE);
        assert!(sent
            .iter()
            .all(|p| !p.text.is_empty() && p.text.len() <= MAX_PIECE));
        assert!(sent.iter().all(|p| p.stream == 7));
        let seqs: Vec<u32> = sent.iter().map(|p| p.seq).collect();
        assert_eq!(
            seqs,
            (0..u32::try_from(sent.len()).unwrap()).collect::<Vec<_>>()
        );
        let whole: String = sent.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(whole, "ب".repeat(300) + "!");
    }
    use ultar_bus::BusError;

    #[test]
    fn a_switch_is_asked_again_only_when_it_may_still_succeed() {
        assert!(settled(&Ok::<(), BusError>(())));
        let unknown = BusError::Remote(ErrorCode::Service(ERROR_UNKNOWN_SERVICE));
        assert!(
            settled(&Err::<(), _>(unknown)),
            "no model service in this image"
        );
        assert!(!settled(&Err::<(), _>(BusError::Timeout)));
        let too_soon = BusError::Remote(ErrorCode::Service(
            ultar_bus::messages::init::ERROR_TOO_SOON,
        ));
        assert!(!settled(&Err::<(), _>(too_soon)));
    }
}
