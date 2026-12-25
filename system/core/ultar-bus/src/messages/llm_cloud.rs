//! Contract of the cloud model (`llmcloud`): a language model of a provider in the
//! internet, as the helper's **last** way to think – used only when this device has no
//! model of its own and no paired device lends one, and only after the person entered a
//! key of their own. What is sent leaves the device: the request in the person's words and
//! the list of the helper's tools.
//!
//! The key is written once and never given out again: no call returns it.

use crate::message::{Call, Message, Topic};
use crate::messages::llm::Completion;
use serde::{Deserialize, Serialize};

/// Service name on the bus.
pub const SERVICE: &str = "llmcloud";
/// Longest key accepted (bytes).
pub const MAX_KEY: usize = 512;

/// Most models listed in the state.
pub const MAX_MODELS: usize = 40;
/// Longest address of a provider (bytes).
pub const MAX_ENDPOINT: usize = 200;

/// A provider this service can ask.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ProviderInfo {
    /// Stable id (`claude`, `compatible`).
    pub id: String,
    /// Its name, as the person reads it (data).
    pub name: String,
    /// The person must give its address (a server of their own choice).
    pub needs_endpoint: bool,
}

/// A model of the provider.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ModelInfo {
    /// The id asked for.
    pub id: String,
    /// Its name, as the person reads it (data; the id when the provider gives none).
    pub name: String,
}

/// Topic `llmcloud.state` (retained).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct CloudState {
    /// The person entered a key.
    pub configured: bool,
    /// The provider accepted the key when it was last asked (`false`: not asked yet, or
    /// it could not be reached).
    pub verified: bool,
    /// Id of the chosen provider.
    pub provider: String,
    /// Address of the chosen provider when the person gave one.
    pub endpoint: String,
    /// The model asked for.
    pub model: String,
    /// The providers to choose from.
    pub providers: Vec<ProviderInfo>,
    /// The models the provider offered for the key (empty until it was asked).
    pub models: Vec<ModelInfo>,
    /// End of the account's bought helper key (Unix seconds; 0: none): until then the large
    /// model answers through the account server, without a key of the person.
    #[serde(default)]
    pub helper_until: u64,
    /// What was asked today and this month.
    #[serde(default)]
    pub usage: Usage,
    /// How much the person's own key may be used.
    #[serde(default)]
    pub limits: Limits,
}

/// What the cloud model was asked (days and months in UTC). The tokens are those the provider
/// stated; one that states none leaves them at 0.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Usage {
    /// Requests with the person's key today.
    pub day_requests: u32,
    /// Requests with the person's key this month.
    pub month_requests: u32,
    /// Tokens read for them this month.
    pub month_input_tokens: u64,
    /// Tokens written for them this month.
    pub month_output_tokens: u64,
    /// Requests with the account's bought helper key this month.
    pub month_helper_requests: u32,
}

/// The most the person's own key may be used; 0 means no limit. The bought helper key is paid
/// already and has none here.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    /// Requests a day.
    pub day_requests: u32,
    /// Tokens a month (read and written).
    pub month_tokens: u64,
}

impl Default for Limits {
    /// Far above what a person asks, low enough that a program running wild ends the same day.
    fn default() -> Self {
        Self {
            day_requests: 500,
            month_tokens: 5_000_000,
        }
    }
}

/// `llmcloud.set_limits` – how much the person's own key may be used.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SetLimits {
    /// The new limits.
    pub limits: Limits,
}

/// `llmcloud.configure` – choose provider, address and model. Another provider or address
/// forgets the key: a key is never sent to a server it was not entered for.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Configure {
    /// Id of the provider.
    pub provider: String,
    /// Its address (only for a provider that needs one).
    pub endpoint: String,
    /// The model (empty: the provider's small default).
    pub model: String,
}

/// `llmcloud.set_key` – store the person's key (replaces an earlier one). The provider is
/// asked once with it: a key it refuses is not stored; when it cannot be reached the key
/// is stored unverified.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct SetKey {
    /// The key.
    pub key: String,
}

// Never printed: a key must not reach a log through a debug line.
impl std::fmt::Debug for SetKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SetKey")
    }
}

/// `llmcloud.clear_key` – forget the key.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ClearKey {}

/// Why nothing was saved.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Refusal {
    /// Saved.
    #[default]
    None,
    /// Not a key, not an address, or an unknown provider or model.
    Invalid,
    /// The provider refused the key.
    KeyRefused,
    /// The device could not store it.
    Storage,
}

/// Answer to [`SetKey`], [`ClearKey`], [`Configure`] and [`SetLimits`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Saved {
    /// Done.
    pub ok: bool,
    /// Why not.
    pub refusal: Refusal,
}

/// `llmcloud.complete` – let the cloud model answer once.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct CloudComplete {
    /// The rules for the model.
    pub system: String,
    /// The request.
    pub prompt: String,
    /// Longest answer in tokens.
    pub max_tokens: u32,
}

impl CloudState {
    /// The chosen provider.
    pub fn chosen(&self) -> Option<&ProviderInfo> {
        self.providers.iter().find(|p| p.id == self.provider)
    }

    /// The chosen provider's name, as the person reads it.
    pub fn provider_name(&self) -> &str {
        self.chosen()
            .map_or(self.provider.as_str(), |p| p.name.as_str())
    }
}

impl Saved {
    /// "Done".
    pub fn default_ok() -> Self {
        Self {
            ok: true,
            refusal: Refusal::None,
        }
    }
}

impl Message for CloudState {
    // 2: usage and limits
    const VERSION: u16 = 2;
}
impl Message for SetKey {
    const VERSION: u16 = 1;
}
impl Message for Configure {
    const VERSION: u16 = 1;
}
impl Message for SetLimits {
    const VERSION: u16 = 1;
}
impl Message for ClearKey {
    const VERSION: u16 = 1;
}
impl Message for Saved {
    const VERSION: u16 = 1;
}
impl Message for CloudComplete {
    const VERSION: u16 = 1;
}

impl Topic for CloudState {
    const TOPIC: &'static str = "llmcloud.state";
    const RETAINED: bool = true;
}

impl Call for SetKey {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "set_key";
    type Reply = Saved;
}

impl Call for ClearKey {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "clear_key";
    type Reply = Saved;
}

impl Call for Configure {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "configure";
    type Reply = Saved;
}

impl Call for SetLimits {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "set_limits";
    type Reply = Saved;
}

impl Call for CloudComplete {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "complete";
    type Reply = Completion;
}
