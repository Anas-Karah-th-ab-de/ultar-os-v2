//! Contract of the language-model service (`llm`): what the local model can do and one
//! call to let it think. The service loads the model on demand and unloads it under memory
//! pressure, on battery or when hot; how it computes (processor, graphics chip, neural
//! chip) is its own matter and no part of this contract.

use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Name of the service on the bus.
pub const SERVICE: &str = "llm";

/// Longest system text plus prompt of one call, in bytes.
pub const MAX_PROMPT: usize = 40 * 1024;
/// Longest answer of one call, in bytes: 4096 tokens of the helper's workshop (a whole source
/// file) fit, also in Arabic (up to 8 bytes a token).
pub const MAX_ANSWER: usize = 32 * 1024;

/// Longest time the model may take to load before it answers (a large model after the assistant
/// was switched on, or after it was unloaded): added to the time for thinking, by the model
/// service and by whoever waits for its answer (OFFEN-PLAN 11.24 a).
pub const LOAD_TIME: Duration = Duration::from_secs(300);
/// How long the model may take for one short answer, once it is loaded.
pub const THINK_TIME: Duration = Duration::from_secs(110);
/// The way to the model service and back.
const WAY_TIME: Duration = Duration::from_secs(10);

/// How long the model may take for an answer of `max_tokens`, once it is loaded:
/// [`THINK_TIME`], longer for a long answer (a source file in the workshop) at a tenth of a
/// second per token (the device makes 14–17 tokens/s with the 35B model).
pub fn think_time(max_tokens: u32) -> Duration {
    THINK_TIME.max(Duration::from_millis(u64::from(max_tokens) * 100))
}

/// How long to wait for the answer to [`Complete`]: the model service itself ends thinking
/// ([`think_time`]) and loading ([`LOAD_TIME`]) that take too long, and says why.
pub fn answer_time(max_tokens: u32) -> Duration {
    think_time(max_tokens) + LOAD_TIME + WAY_TIME
}

/// How much a model can be trusted with (ordered: a larger class thinks better).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum ModelClass {
    /// Short answers and simple commands (up to about 2 billion parameters).
    #[default]
    Small,
    /// Several steps in a row (up to about 8 billion parameters).
    Medium,
    /// Long tasks (above).
    Large,
}

/// `llm.state` – the model of this device (retained). Version 2: with `loading`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct LlmState {
    /// A model is installed and the device can run it now (also while it is loaded for that).
    pub ready: bool,
    /// Its name (data).
    pub model: String,
    /// Its class.
    pub class: ModelClass,
    /// It is being loaded right now: an answer comes when that is done ([`LOAD_TIME`]).
    pub loading: bool,
}

/// `llm.complete` – let the model answer one prompt.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Complete {
    /// What the model is and may do (the caller's rules).
    pub system: String,
    /// What it is asked.
    pub prompt: String,
    /// Longest answer in tokens.
    pub max_tokens: u32,
}

/// Why the model gave no answer, as far as the model service can tell (OFFEN-PLAN 5.1e): the
/// person reads another sentence for each.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Trouble {
    /// Not known more closely.
    #[default]
    Other,
    /// No model file is there (none installed, or it was removed).
    Missing,
    /// The model file is damaged or no model this device can compute.
    Damaged,
    /// Too little free memory for the model.
    Memory,
    /// The device spares itself: the battery is low or it is too hot.
    Resting,
    /// The request is longer than the model can take in.
    TooLong,
    /// The answer took longer than it may.
    Slow,
    /// The model service is not there, or it ended in the middle of the answer (it is started
    /// again by itself).
    Gone,
    /// The caller stopped the answer ([`CancelAnswers`]).
    Stopped,
    /// The limit for the person's own key at a provider is reached (`llmcloud.set_limits`);
    /// nothing was sent.
    Limit,
}

impl Trouble {
    /// The trouble the model service names with `word` (`error.reason` of its answer).
    pub fn of_word(word: &str) -> Self {
        match word {
            "missing" => Self::Missing,
            "damaged" => Self::Damaged,
            "memory" => Self::Memory,
            "resting" => Self::Resting,
            "too_long" => Self::TooLong,
            _ => Self::Other,
        }
    }
}

/// Answer to [`Complete`]. Version 2: with the reason when there is none.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Completion {
    /// The model answered.
    pub ok: bool,
    /// Its answer (empty when it did not).
    pub text: String,
    /// Why there is no answer (means nothing when `ok`).
    pub trouble: Trouble,
}

impl Completion {
    /// The answer, or why there is none.
    pub fn of(answer: Result<String, Trouble>) -> Self {
        match answer {
            Ok(text) => Self {
                ok: true,
                text,
                trouble: Trouble::default(),
            },
            Err(trouble) => Self {
                trouble,
                ..Self::default()
            },
        }
    }
}

/// `llm.cancel` – ends every answer the caller is waiting for ([`Complete`],
/// [`CompleteStream`], [`See`]): each comes back at once with [`Trouble::Stopped`], and the
/// model stops computing it. Answers of other callers go on.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CancelAnswers {}

/// Reply to [`CancelAnswers`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AnswersCancelled {
    /// How many answers were stopped.
    pub stopped: u32,
}

/// `llm.complete_stream` – like [`Complete`], but while the model writes, its words arrive as
/// [`Piece`]s on `llm.piece` under the caller's `stream` number (OFFEN-PLAN 5.1b). The reply
/// is the whole answer, as for [`Complete`]; the pieces only show it earlier. A caller that
/// does not follow `llm.piece` loses nothing.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct CompleteStream {
    /// What the model is and may do (the caller's rules).
    pub system: String,
    /// What it is asked.
    pub prompt: String,
    /// Longest answer in tokens.
    pub max_tokens: u32,
    /// The caller's number for this answer (its pieces carry it).
    pub stream: u64,
}

/// Longest text of one [`Piece`], in bytes: pieces are gathered up to this size or
/// [`PIECE_EVERY_MS`], whichever comes first.
pub const MAX_PIECE: usize = 512;
/// Longest time words are gathered before they go out as a piece, in milliseconds.
pub const PIECE_EVERY_MS: u64 = 150;

/// `llm.piece` – the next words of an answer being written (not retained). Only the helper
/// follows the topic (bus policy): the words are those of the person's request.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Piece {
    /// The caller's number ([`CompleteStream::stream`]).
    pub stream: u64,
    /// Order of the piece within the answer, from 0.
    pub seq: u32,
    /// The words (whole characters, at most [`MAX_PIECE`] bytes).
    pub text: String,
}

/// `llm.see` – let a model that sees pictures answer about one picture (a JPEG of the screen
/// that `capture.look` took for the helper). A device without such a model answers `ok:
/// false`; the caller then works with the text of the picture alone.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct See {
    /// What the model is and may do (the caller's rules).
    pub system: String,
    /// What it is asked about the picture.
    pub prompt: String,
    /// The picture: a JPEG of at most [`MAX_PICTURE`] bytes.
    pub jpeg: Vec<u8>,
    /// Longest answer in tokens.
    pub max_tokens: u32,
}

/// Largest picture of [`See`], in bytes (as `capture::MAX_LOOK`).
pub const MAX_PICTURE: usize = super::capture::MAX_LOOK;

impl See {
    /// The call is within its limits and the picture starts like a JPEG.
    pub fn fits(&self) -> bool {
        self.system.len() + self.prompt.len() <= MAX_PROMPT
            && self.jpeg.len() <= MAX_PICTURE
            && self.jpeg.starts_with(&[0xff, 0xd8, 0xff])
    }
}

impl Message for See {
    const VERSION: u16 = 1;
}

impl Call for See {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "see";
    type Reply = Completion;
}

impl Message for LlmState {
    const VERSION: u16 = 2;
}
impl Message for Complete {
    const VERSION: u16 = 1;
}
impl Message for Completion {
    const VERSION: u16 = 2;
}
impl Message for CancelAnswers {
    const VERSION: u16 = 1;
}
impl Message for AnswersCancelled {
    const VERSION: u16 = 1;
}

impl Call for CancelAnswers {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "cancel";
    type Reply = AnswersCancelled;
}

impl Message for CompleteStream {
    const VERSION: u16 = 1;
}
impl Message for Piece {
    const VERSION: u16 = 1;
}

impl Topic for Piece {
    const TOPIC: &'static str = "llm.piece";
    const RETAINED: bool = false;
}

impl Call for CompleteStream {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "complete_stream";
    type Reply = Completion;
}

impl Topic for LlmState {
    const TOPIC: &'static str = "llm.state";
    const RETAINED: bool = true;
}

impl Call for Complete {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "complete";
    type Reply = Completion;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn a_picture_call_round_trips_and_only_a_small_jpeg_fits() {
        let see = See {
            system: "rules".into(),
            prompt: "what is on the screen?".into(),
            jpeg: vec![0xff, 0xd8, 0xff, 0xe0],
            max_tokens: 200,
        };
        assert_eq!(decode::<See>(&encode(&see).unwrap()).unwrap(), see);
        assert!(see.fits());
        let png = See {
            jpeg: vec![0x89, b'P', b'N', b'G'],
            ..see.clone()
        };
        assert!(!png.fits());
        let large = See {
            jpeg: [vec![0xff, 0xd8, 0xff], vec![0; MAX_PICTURE]].concat(),
            ..see.clone()
        };
        assert!(!large.fits());
        let long = See {
            prompt: "x".repeat(MAX_PROMPT),
            ..see
        };
        assert!(!long.fits());
    }
}
