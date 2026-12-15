//! Fetching a page in pure Rust: HTTP and HTTPS with `ureq` (redirects followed, size and
//! time bounded), TLS by rustls with the Graviola provider where the CPU and the kernel offer
//! its instructions, else the RustCrypto provider; Mozilla's roots compiled in. Text is
//! decoded with the charset the server or the page names (UTF-8, Windows-1256, …). Pictures
//! and media files are fetched the same way, as bytes.

use crate::privacy::guard::{self, Blocked};
use crate::privacy::persona::Persona;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Largest page read.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// Largest sound or video file fetched for playing.
pub const MAX_MEDIA: u64 = 300 * 1024 * 1024;

/// Largest sound or video file fetched on a device with `memory_mb` of memory (0: unknown).
/// The file stays in memory while it plays, so a small device (a TV box with 1 GB) gives it
/// a sixth of its memory at most.
pub fn media_limit(memory_mb: u32) -> u64 {
    match memory_mb {
        0 => MAX_MEDIA,
        mb => MAX_MEDIA.min(u64::from(mb) * 1024 * 1024 / 6),
    }
}

/// [`media_limit`] of this device.
pub fn max_media() -> u64 {
    media_limit(ultar_hal_system::current_profile().capabilities.memory_mb)
}
/// Time for each step (name lookup, connect, answer, every read).
const TIMEOUT: Duration = Duration::from_secs(20);

/// What came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    /// The address after redirects.
    pub url: String,
    /// The media type, lower case, without parameters (`text/html`).
    pub mime: String,
    /// The body as text.
    pub text: String,
}

/// Why a page did not come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// Name lookup, connection or TLS failed.
    Unreachable(String),
    /// The server answered with this status.
    Status(u16),
    /// Not text (a picture, a program …).
    NotText(String),
    /// Larger than [`MAX_BYTES`].
    TooLarge,
    /// The address is refused: this device, the local network or not http(s).
    Blocked(Blocked),
}
/// The TLS crypto of rustls: Graviola where the CPU has its instructions, else RustCrypto (the
/// only one on CPUs Graviola has no code for, such as the ARMv7 of TV boxes).
fn crypto_provider() -> rustls::crypto::CryptoProvider {
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    if graviola_usable() {
        return rustls_graviola::default_provider();
    }
    rustls_rustcrypto::provider()
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
fn graviola_usable() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("aes")
            && std::arch::is_x86_feature_detected!("pclmulqdq")
            && std::arch::is_x86_feature_detected!("bmi1")
            && std::arch::is_x86_feature_detected!("adx")
            && std::arch::is_x86_feature_detected!("avx")
            && std::arch::is_x86_feature_detected!("avx2")
    }
    #[cfg(target_arch = "aarch64")]
    {
        std::arch::is_aarch64_feature_detected!("neon")
            && std::arch::is_aarch64_feature_detected!("aes")
            && std::arch::is_aarch64_feature_detected!("pmull")
            && std::arch::is_aarch64_feature_detected!("sha2")
    }
}

/// How the client reaches the internet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    /// Through Tor: the proxy address of the browser's Tor client
    /// (`socks5h://secret@127.0.0.1:port`, names resolved by Tor).
    Tor(String),
    /// Straight to the internet, names resolved by the system and only public addresses kept
    /// (the TV box, `ultar-web --direct`; and the tests on this machine).
    Direct,
}

/// Most redirects followed (each one is checked like the first address).
const MAX_REDIRECTS: usize = 10;

/// The HTTP client of the reader: every request carries only the persona's headers, every
/// address (and every redirect) passes the guard, everything goes through Tor (on the TV box
/// straight, [`Route::Direct`]).
#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
    /// The same without the post-quantum key exchange (a ClientHello of one segment): asked
    /// once more when a handshake breaks off, as some networks drop the larger hello
    classic: ureq::Agent,
    persona: Arc<Persona>,
    /// Tests on this machine reach their local server (never in the browser).
    #[cfg(test)]
    pub(crate) allow_local: bool,
}

impl Client {
    /// A client for `persona` along `route`.
    pub fn new(persona: Persona, route: &Route) -> Client {
        let agent = Self::agent(&persona, route, false);
        let classic = Self::agent(&persona, route, true);
        Client {
            agent,
            classic,
            persona: Arc::new(persona),
            #[cfg(test)]
            allow_local: false,
        }
    }

    /// One HTTP client along `route`; `classic` leaves the post-quantum key exchange out.
    fn agent(persona: &Persona, route: &Route, classic: bool) -> ureq::Agent {
        let mut provider = crypto_provider();
        if classic {
            provider.kx_groups.retain(|g| {
                !format!("{:?}", g.name())
                    .to_ascii_uppercase()
                    .contains("MLKEM")
            });
        }
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(Arc::new(provider))
            .root_certs(RootCerts::WebPki)
            .disable_verification(false)
            .build();
        let proxy = match route {
            Route::Tor(url) => ureq::Proxy::new(url).ok(),
            Route::Direct => None,
        };
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .user_agent(persona.user_agent)
            // redirects are followed here, each one checked by the guard
            .max_redirects(0)
            .save_redirect_history(false)
            .http_status_as_error(false)
            .proxy(proxy)
            .timeout_resolve(Some(TIMEOUT))
            .timeout_connect(Some(TIMEOUT))
            .timeout_send_request(Some(TIMEOUT))
            .timeout_recv_response(Some(TIMEOUT))
            .timeout_per_read(Some(TIMEOUT))
            .build();
        match route {
            // Tor resolves the names (socks5h)
            Route::Tor(_) => ureq::Agent::new_with_config(config),
            Route::Direct => ureq::Agent::with_parts(
                config,
                ureq::unversioned::transport::DefaultConnector::new(),
                super::public_dns::PublicResolver::default(),
            ),
        }
    }

    /// The identity pages see.
    pub fn persona(&self) -> &Persona {
        &self.persona
    }

    fn check(&self, url: &str) -> Result<(), FetchError> {
        #[cfg(test)]
        if self.allow_local {
            return Ok(());
        }
        guard::check(url).map_err(FetchError::Blocked)
    }

    /// Asks for `url`, following redirects; gives the answer and the final address.
    fn open(&self, url: &str) -> Result<(ureq::http::Response<ureq::Body>, String), FetchError> {
        self.open_for(url, None)
    }

    /// [`Client::open`] asking for `accept` instead of a page (the other headers stay).
    fn open_for(
        &self,
        url: &str,
        accept: Option<&str>,
    ) -> Result<(ureq::http::Response<ureq::Body>, String), FetchError> {
        let mut url = url.to_owned();
        for _ in 0..=MAX_REDIRECTS {
            self.check(&url)?;
            let call = |agent: &ureq::Agent| {
                let mut request = agent.get(&url);
                for (name, value) in self.persona.headers() {
                    let value = accept.filter(|_| name == "Accept").unwrap_or(value);
                    request = request.header(name, value);
                }
                request.call()
            };
            let response = match call(&self.agent) {
                // a handshake that broke off: once more with a hello of one segment
                Err(ureq::Error::Io(_) | ureq::Error::Timeout(_)) if url.starts_with("https:") => {
                    call(&self.classic)
                }
                other => other,
            }
            .map_err(|e| FetchError::Unreachable(e.to_string()))?;
            if !response.status().is_redirection() {
                return Ok((response, url));
            }
            let to = header(&response, "location")
                .ok_or(FetchError::Status(response.status().as_u16()))?;
            url = super::html::join(&url, &to).ok_or(FetchError::Blocked(Blocked::Scheme))?;
        }
        Err(FetchError::Unreachable("too many redirects".into()))
    }

    /// Fetches `url` (http or https).
    pub fn get(&self, url: &str) -> Result<Fetched, FetchError> {
        // the address after redirects (links of the page are relative to it)
        let (response, final_url) = self.open(url)?;
        let status = response.status().as_u16();
        let content_type = header(&response, "content-type")
            .unwrap_or_else(|| "text/html".into())
            .to_ascii_lowercase();
        if !(200..300).contains(&status) {
            return Err(FetchError::Status(status));
        }
        let mime = mime_of(&content_type);
        if is_media(&mime) {
            // played by the media player, which fetches it itself (Client::get_media)
            return Ok(Fetched {
                url: final_url,
                mime,
                text: String::new(),
            });
        }
        let texty = mime.is_empty()
            || mime.starts_with("text/")
            || mime.contains("xml")
            || mime.contains("json");
        if !texty {
            return Err(FetchError::NotText(mime));
        }
        let mut bytes = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| FetchError::Unreachable(e.to_string()))?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(FetchError::TooLarge);
        }
        let charset = charset_of(&content_type).or_else(|| meta_charset(&bytes));
        Ok(Fetched {
            url: final_url,
            mime,
            text: decode(&bytes, charset.as_deref()),
        })
    }
}

/// A header of `response` as text.
fn header(response: &ureq::http::Response<ureq::Body>, name: &str) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

/// The media type of a `Content-Type` value (lower case, without parameters).
fn mime_of(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_owned()
}

/// `true` for a sound or video type.
pub fn is_media(mime: &str) -> bool {
    mime.starts_with("audio/") || mime.starts_with("video/")
}

impl Client {
    /// Fetches a sound or video file for playing (up to [`max_media`]): fills `progress` with
    /// per mille done (when the size is known) and stops early when `stop` is set. Gives the
    /// bytes and the media type.
    pub fn get_media(
        &self,
        url: &str,
        progress: &AtomicU32,
        stop: &AtomicBool,
    ) -> Result<(Vec<u8>, String), FetchError> {
        let (response, _) = self.open(url)?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(FetchError::Status(status));
        }
        let mime = mime_of(
            &header(&response, "content-type")
                .unwrap_or_default()
                .to_ascii_lowercase(),
        );
        let total = header(&response, "content-length").and_then(|v| v.parse::<u64>().ok());
        let max = max_media();
        if total.is_some_and(|t| t > max) {
            return Err(FetchError::TooLarge);
        }
        let bytes = body(response, max, total, Some(progress), stop)?;
        Ok((bytes, mime))
    }

    /// Fetches a picture file of at most `max` bytes; stops early when `stop` is set. What
    /// the server calls a page or a program is refused.
    pub fn get_image(&self, url: &str, max: u64, stop: &AtomicBool) -> Result<Vec<u8>, FetchError> {
        let (response, _) = self.open_for(url, Some(ACCEPT_IMAGE))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(FetchError::Status(status));
        }
        let mime = mime_of(
            &header(&response, "content-type")
                .unwrap_or_default()
                .to_ascii_lowercase(),
        );
        let picture =
            mime.is_empty() || mime.starts_with("image/") || mime == "application/octet-stream";
        if !picture {
            return Err(FetchError::NotText(mime));
        }
        let total = header(&response, "content-length").and_then(|v| v.parse::<u64>().ok());
        if total.is_some_and(|t| t > max) {
            return Err(FetchError::TooLarge);
        }
        body(response, max, total, None, stop)
    }
}

/// What a request for a picture accepts: the formats this browser shows.
const ACCEPT_IMAGE: &str = "image/webp,image/png,image/jpeg,image/gif,image/*;q=0.5";

/// Reads the body of `response`, at most `max` bytes (`total` is the length the server
/// named): fills `progress` with per mille done and stops early when `stop` is set.
fn body(
    response: ureq::http::Response<ureq::Body>,
    max: u64,
    total: Option<u64>,
    progress: Option<&AtomicU32>,
    stop: &AtomicBool,
) -> Result<Vec<u8>, FetchError> {
    let mut reader = response.into_body().into_reader();
    let mut bytes = Vec::with_capacity(total.unwrap_or(0).min(max) as usize);
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(FetchError::Unreachable("stopped".into()));
        }
        let n = reader
            .read(&mut chunk)
            .map_err(|e| FetchError::Unreachable(e.to_string()))?;
        if n == 0 {
            return Ok(bytes);
        }
        bytes.extend_from_slice(&chunk[..n]);
        if bytes.len() as u64 > max {
            return Err(FetchError::TooLarge);
        }
        if let (Some(p), Some(t)) = (progress, total.filter(|t| *t > 0)) {
            p.store(
                (bytes.len() as u64 * 1000 / t).min(1000) as u32,
                Ordering::Relaxed,
            );
        }
    }
}

fn charset_of(content_type: &str) -> Option<String> {
    content_type
        .split(';')
        .filter_map(|p| p.trim().strip_prefix("charset="))
        .map(|c| c.trim_matches('"').to_owned())
        .next()
}

/// The charset a page names in its first 2 KiB (`<meta charset=…>` or `content="…charset=…"`).
fn meta_charset(bytes: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]).to_ascii_lowercase();
    let at = head.find("charset=")?;
    let rest = head[at + 8..].trim_start_matches(['"', '\'']);
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .unwrap_or(rest.len());
    (end > 0).then(|| rest[..end].to_owned())
}

/// `bytes` as text in `charset` (UTF-8 when unknown).
pub fn decode(bytes: &[u8], charset: Option<&str>) -> String {
    let encoding = charset
        .and_then(|c| encoding_rs::Encoding::for_label(c.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    encoding.decode(bytes).0.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charsets() {
        assert_eq!(
            charset_of("text/html; charset=windows-1256").as_deref(),
            Some("windows-1256")
        );
        assert_eq!(
            meta_charset(b"<meta charset=\"UTF-8\">").as_deref(),
            Some("utf-8")
        );
        // "سلام" in Windows-1256
        assert_eq!(
            decode(&[0xD3, 0xE1, 0xC7, 0xE3], Some("windows-1256")),
            "سلام"
        );
        assert_eq!(decode("نص".as_bytes(), None), "نص");
    }

    #[test]
    fn a_small_device_fetches_smaller_media_files() {
        assert_eq!(media_limit(0), MAX_MEDIA);
        assert_eq!(media_limit(16_000), MAX_MEDIA);
        // a TV box with 1 GB: a sixth of its memory
        assert_eq!(media_limit(960), 160 * 1024 * 1024);
    }
}
