//! The bought helper key ("Ultar Helfer-Schlüssel", `docs/archiv/PORTAL-KONTO.md` §Käufe): the helper of
//! a device whose account holds the function `helper` thinks with a large model in the internet –
//! without a key of the person's own.
//!
//! The key of the model provider **never leaves this server**: the device gets a short-lived
//! ticket for exactly this one use (`POST /v1/helper/ticket`, with the account's token) and sends
//! each request with it (`POST /v1/helper/complete`); the server checks the ticket, that the
//! function still runs, a budget per account and the number of requests in flight, and asks the
//! provider. A ticket is no account token: it can do nothing else, and it ends after an hour or
//! with the function, whichever is first.
//!
//! Configuration (environment of the server; without `ULTRAOS_HELPER_KEY_FILE` the function is
//! off and both endpoints answer `helper_not_configured`):
//!
//! | Variable | Meaning |
//! |---|---|
//! | `ULTRAOS_HELPER_KEY_FILE` | file with the provider's key (readable only by the server) |
//! | `ULTRAOS_HELPER_API` | `anthropic` (default, Messages interface) or `openai` (chat completions) |
//! | `ULTRAOS_HELPER_URL` | address of the provider, `https://` only (default `https://api.anthropic.com`) |
//! | `ULTRAOS_HELPER_MODEL` | model id (default [`DEFAULT_MODEL`]) |
//! | `ULTRAOS_HELPER_PER_HOUR` | requests per account and hour (default [`DEFAULT_PER_HOUR`]) |
//! | `ULTRAOS_HELPER_PARALLEL` | requests in flight on the whole server (default [`DEFAULT_PARALLEL`]) |

use crate::accounts::ApiJson;
use crate::device_api::Shared;
use crate::entitlements::{bearer, require_account};
use crate::error::ApiError;
use crate::features;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use subtle::ConstantTimeEq;

/// The model asked when none is configured.
pub const DEFAULT_MODEL: &str = "claude-opus-5-5";
/// Requests per account and hour when none is configured.
pub const DEFAULT_PER_HOUR: u32 = 120;
/// Requests in flight on the whole server when none is configured.
pub const DEFAULT_PARALLEL: usize = 8;
/// Lifetime of a ticket (seconds); never beyond the end of the function.
pub const TICKET_TTL: i64 = 3600;
/// Longest rules of one request (bytes).
pub const MAX_SYSTEM: usize = 32 * 1024;
/// Longest request (bytes).
pub const MAX_PROMPT: usize = 64 * 1024;
/// Most tokens of one answer.
pub const MAX_TOKENS: u32 = 8192;
/// Longest wait for the provider.
const UPSTREAM_WAIT: Duration = Duration::from_secs(100);
/// The API version sent to the Messages interface.
const ANTHROPIC_VERSION: &str = "2026-10-21";
/// Label of the ticket signature (domain separation from every other use of the server key).
const TICKET_LABEL: &[u8] = b"ultar-helper-ticket-v1";

/// Why the provider gave no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpstreamError {
    /// Not reachable, timed out, refused the key, or answered with no text.
    Failed,
}

/// A provider of the large model.
pub trait Upstream: Send + Sync {
    /// One answer to `prompt` under the rules `system`.
    fn complete(
        &self,
        system: &str,
        prompt: &str,
        max_tokens: u32,
    ) -> Result<String, UpstreamError>;
}

/// The interface the provider speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    /// The Messages interface of Claude.
    Anthropic,
    /// The widely used chat-completions interface.
    OpenAi,
}

/// A provider over HTTPS.
pub struct HttpUpstream {
    api: Api,
    url: String,
    model: String,
    key: String,
    agent: ureq::Agent,
}

impl HttpUpstream {
    /// `url` must be `https://…` (no user part, no spaces); `None` otherwise.
    pub fn new(api: Api, url: &str, model: &str, key: &str) -> Option<Self> {
        let url = url.trim().trim_end_matches('/');
        let host = url.strip_prefix("https://")?;
        let plain = |c: char| c.is_ascii_graphic() && c != '@' && c != '\\';
        if host.is_empty()
            || !host.chars().all(plain)
            || key.trim().is_empty()
            || model.trim().is_empty()
        {
            return None;
        }
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout(UPSTREAM_WAIT)
            .redirects(0)
            .build();
        Some(Self {
            api,
            url: url.to_owned(),
            model: model.trim().to_owned(),
            key: key.trim().to_owned(),
            agent,
        })
    }
}

/// The text of a Messages answer (`None` for a refusal or an answer without text).
pub fn anthropic_text(v: &Value) -> Option<String> {
    if v["stop_reason"] == "refusal" {
        return None;
    }
    let text: String = v["content"]
        .as_array()?
        .iter()
        .filter(|b| b["type"] == "text")
        .filter_map(|b| b["text"].as_str())
        .collect();
    (!text.trim().is_empty()).then_some(text)
}

/// The text of a chat-completions answer.
pub fn openai_text(v: &Value) -> Option<String> {
    let text = v["choices"][0]["message"]["content"].as_str()?;
    (!text.trim().is_empty()).then(|| text.to_owned())
}

impl Upstream for HttpUpstream {
    fn complete(
        &self,
        system: &str,
        prompt: &str,
        max_tokens: u32,
    ) -> Result<String, UpstreamError> {
        let (path, body) = match self.api {
            Api::Anthropic => (
                "/v1/messages",
                json!({
                    "model": self.model,
                    "max_tokens": max_tokens,
                    "system": system,
                    "messages": [{"role": "user", "content": prompt}],
                    // a request the model declines is answered by the provider's fallback model
                    "fallbacks": "default",
                }),
            ),
            Api::OpenAi => (
                "/v1/chat/completions",
                json!({
                    "model": self.model,
                    "max_tokens": max_tokens,
                    "messages": [
                        {"role": "system", "content": system},
                        {"role": "user", "content": prompt},
                    ],
                }),
            ),
        };
        let mut req = self
            .agent
            .post(&format!("{}{path}", self.url))
            .set("content-type", "application/json");
        req = match self.api {
            Api::Anthropic => req
                .set("x-api-key", &self.key)
                .set("anthropic-version", ANTHROPIC_VERSION)
                .set("anthropic-beta", "server-side-fallback-2026-07-01"),
            Api::OpenAi => req.set("authorization", &format!("Bearer {}", self.key)),
        };
        let reply = req.send_string(&body.to_string()).map_err(|e| {
            // the status only, never the provider's body (it may echo the request)
            let status = match &e {
                ureq::Error::Status(code, _) => *code,
                ureq::Error::Transport(_) => 0,
            };
            tracing::warn!(event = "helper_upstream_failed", status);
            UpstreamError::Failed
        })?;
        let text = reply.into_string().map_err(|_| UpstreamError::Failed)?;
        let v: Value = serde_json::from_str(&text).map_err(|_| UpstreamError::Failed)?;
        match self.api {
            Api::Anthropic => anthropic_text(&v),
            Api::OpenAi => openai_text(&v),
        }
        .ok_or(UpstreamError::Failed)
    }
}

/// The helper key as configured.
#[derive(Clone, Default)]
pub struct HelperConfig {
    /// The provider; `None`: the function is off.
    pub upstream: Option<Arc<dyn Upstream>>,
    /// Requests per account and hour.
    pub per_hour: u32,
    /// Requests in flight on the whole server.
    pub parallel: usize,
}

impl std::fmt::Debug for HelperConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // never the key
        f.debug_struct("HelperConfig")
            .field("configured", &self.upstream.is_some())
            .field("per_hour", &self.per_hour)
            .field("parallel", &self.parallel)
            .finish()
    }
}

/// The running helper key: provider, ticket key, budgets.
pub struct Helper {
    upstream: Option<Arc<dyn Upstream>>,
    ticket_key: [u8; 32],
    per_hour: u32,
    used: Mutex<HashMap<i64, (i64, u32)>>,
    slots: Arc<tokio::sync::Semaphore>,
}

type HmacSha256 = Hmac<Sha256>;

fn hmac(key: &[u8], data: &[u8]) -> Option<[u8; 32]> {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(key).ok()?;
    mac.update(data);
    Some(mac.finalize().into_bytes().into())
}

impl Helper {
    /// The helper key with tickets signed by a key derived from the server key `secret`.
    pub fn new(config: HelperConfig, secret: &[u8; 32]) -> Self {
        let ticket_key = hmac(secret, TICKET_LABEL).unwrap_or_default();
        let per_hour = if config.per_hour == 0 {
            DEFAULT_PER_HOUR
        } else {
            config.per_hour
        };
        let parallel = if config.parallel == 0 {
            DEFAULT_PARALLEL
        } else {
            config.parallel
        };
        Self {
            upstream: config.upstream,
            ticket_key,
            per_hour,
            used: Mutex::new(HashMap::new()),
            slots: Arc::new(tokio::sync::Semaphore::new(parallel)),
        }
    }

    fn sign(&self, body: &str) -> Option<[u8; 32]> {
        hmac(&self.ticket_key, body.as_bytes())
    }

    /// A ticket for `account` until `until` (Unix seconds).
    pub fn ticket(&self, account: i64, until: i64) -> String {
        let body = format!("h1.{account}.{until}");
        // HMAC takes keys of any length: the signature is always there
        let sig = self.sign(&body).unwrap_or_default();
        format!("{body}.{}", B64.encode(sig))
    }

    /// The account of a genuine ticket that has not ended at `now`.
    pub fn verify(&self, ticket: &str, now: i64) -> Option<i64> {
        let (body, sig) = ticket.rsplit_once('.')?;
        let sig = B64.decode(sig).ok()?;
        if !bool::from(self.sign(body)?.as_slice().ct_eq(&sig)) {
            return None;
        }
        let mut parts = body.split('.');
        let (Some("h1"), Some(acc), Some(until), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let (acc, until): (i64, i64) = (acc.parse().ok()?, until.parse().ok()?);
        (until > now).then_some(acc)
    }

    /// Counts one request of `account` at `now`; `Err(seconds)` when its hour is used up.
    pub fn spend(&self, account: i64, now: i64) -> Result<(), u64> {
        let mut used = self.used.lock().unwrap_or_else(|p| p.into_inner());
        if used.len() > 100_000 {
            used.retain(|_, (start, _)| now - *start < 3600);
        }
        let entry = used.entry(account).or_insert((now, 0));
        if now - entry.0 >= 3600 {
            *entry = (now, 0);
        }
        if entry.1 >= self.per_hour {
            return Err(u64::try_from(3600 - (now - entry.0)).unwrap_or(60).max(1));
        }
        entry.1 += 1;
        Ok(())
    }
}

/// End of the account's running `helper` function, if it runs at `now`.
fn helper_until(st: &crate::AppState, account: i64, now: i64) -> Result<Option<i64>, ApiError> {
    let ends = features::list(&st.db.lock(), account)?
        .into_iter()
        .find(|(f, until)| f == "helper" && *until > now)
        .map(|(_, until)| until);
    Ok(ends)
}

/// `POST /v1/helper/ticket` — a ticket for the helper key (account token; the account must hold
/// the function `helper` now).
pub async fn ticket(State(st): State<Shared>, h: HeaderMap) -> Result<Json<Value>, ApiError> {
    let acc = require_account(&st, &h)?;
    if st.helper.upstream.is_none() {
        return Err(ApiError::HelperNotConfigured);
    }
    let now = crate::db::now();
    let ends = helper_until(&st, acc, now)?.ok_or(ApiError::NotEntitled)?;
    let until = ends.min(now + TICKET_TTL);
    Ok(Json(
        json!({ "ticket": st.helper.ticket(acc, until), "until": until }),
    ))
}

/// Body of one request.
#[derive(Deserialize)]
pub struct Ask {
    system: String,
    prompt: String,
    max_tokens: u32,
}

/// `POST /v1/helper/complete` — one answer of the large model (`Authorization: Bearer <ticket>`).
pub async fn complete(
    State(st): State<Shared>,
    h: HeaderMap,
    ApiJson(ask): ApiJson<Ask>,
) -> Result<Json<Value>, ApiError> {
    let Some(upstream) = st.helper.upstream.clone() else {
        return Err(ApiError::HelperNotConfigured);
    };
    let now = crate::db::now();
    let acc = bearer(&h)
        .and_then(|t| st.helper.verify(t, now))
        .ok_or(ApiError::AuthRequired)?;
    // the function may have ended or been taken back since the ticket was given
    helper_until(&st, acc, now)?.ok_or(ApiError::NotEntitled)?;
    if ask.system.len() > MAX_SYSTEM
        || ask.prompt.len() > MAX_PROMPT
        || ask.prompt.trim().is_empty()
        || ask.max_tokens == 0
        || ask.max_tokens > MAX_TOKENS
    {
        return Err(ApiError::InvalidRequest);
    }
    st.helper
        .spend(acc, now)
        .map_err(|retry_after_secs| ApiError::RateLimited { retry_after_secs })?;
    let Ok(_slot) = st.helper.slots.clone().try_acquire_owned() else {
        return Err(ApiError::RateLimited {
            retry_after_secs: 5,
        });
    };
    let said = tokio::task::spawn_blocking(move || {
        upstream.complete(&ask.system, &ask.prompt, ask.max_tokens)
    })
    .await
    .map_err(|_| ApiError::Internal)?;
    match said {
        Ok(text) => {
            tracing::info!(event = "helper_answered");
            Ok(Json(json!({ "text": text })))
        }
        Err(UpstreamError::Failed) => Err(ApiError::HelperUnavailable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn helper(per_hour: u32) -> Helper {
        Helper::new(
            HelperConfig {
                upstream: None,
                per_hour,
                parallel: 1,
            },
            &[7; 32],
        )
    }

    #[test]
    fn a_ticket_names_its_account_until_it_ends_and_cannot_be_forged() {
        let h = helper(10);
        let t = h.ticket(42, 1000);
        assert_eq!(h.verify(&t, 999), Some(42));
        assert_eq!(h.verify(&t, 1000), None);
        // another account or a later end breaks the signature
        let (body, sig) = t.rsplit_once('.').unwrap();
        assert_eq!(
            h.verify(&format!("{}.{sig}", body.replace(".42.", ".43.")), 0),
            None
        );
        assert_eq!(
            h.verify(&format!("{}.{sig}", body.replace("1000", "9999")), 0),
            None
        );
        // a ticket of another server key is not taken
        let other = Helper::new(HelperConfig::default(), &[8; 32]);
        assert_eq!(h.verify(&other.ticket(42, 1000), 0), None);
        for junk in ["", ".", "h1.1.2", "h1.1.2.", "h1.x.2.AAAA", "x.y.z.w.v"] {
            assert_eq!(h.verify(junk, 0), None, "{junk}");
        }
    }

    #[test]
    fn each_account_has_its_own_hourly_budget() {
        let h = helper(2);
        assert!(h.spend(1, 100).is_ok());
        assert!(h.spend(1, 101).is_ok());
        assert_eq!(h.spend(1, 102), Err(3598));
        assert!(h.spend(2, 102).is_ok());
        assert!(h.spend(1, 100 + 3600).is_ok());
    }

    #[test]
    fn answers_are_read_and_refusals_give_none() {
        let msg = json!({"stop_reason": "end_turn", "content": [
            {"type": "thinking", "thinking": ""}, {"type": "text", "text": "Hallo"}, {"type": "text", "text": " Welt"}]});
        assert_eq!(anthropic_text(&msg).as_deref(), Some("Hallo Welt"));
        let refused = json!({"stop_reason": "refusal", "content": [{"type": "text", "text": "x"}]});
        assert_eq!(anthropic_text(&refused), None);
        assert_eq!(anthropic_text(&json!({"content": []})), None);
        let chat = json!({"choices": [{"message": {"content": "ok"}}]});
        assert_eq!(openai_text(&chat).as_deref(), Some("ok"));
        assert_eq!(openai_text(&json!({"choices": []})), None);
    }

    #[test]
    fn the_provider_is_reached_over_https_only() {
        for bad in [
            "http://api.example",
            "https://",
            "https://u@h",
            "ftp://x",
            "https://a b",
        ] {
            assert!(
                HttpUpstream::new(Api::Anthropic, bad, "m", "k").is_none(),
                "{bad}"
            );
        }
        assert!(
            HttpUpstream::new(Api::Anthropic, "https://api.anthropic.com/", "m", "k").is_some()
        );
        assert!(HttpUpstream::new(Api::OpenAi, "https://api.example", "m", " ").is_none());
    }
}
